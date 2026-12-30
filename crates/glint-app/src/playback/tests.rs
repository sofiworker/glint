use super::*;
use glint_media::video::{Planes, dimensions};
use glint_platform::SdlPresenter;
use std::cell::Cell;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../e2e/fixtures/colors.webm")
}

#[test]
fn upload_decoded_planes_and_borrow_the_flushed_sdl_pixels() {
    let mut presenter = SdlPresenter::new(dimensions(2, 2).unwrap()).unwrap();
    let mut count = 0;
    decode(&fixture(), &|| false, &mut |frame| {
        assert!(matches!(frame.planes(), Planes::I420(_)));
        presenter.present_video(&frame)?;
        presenter.with_rgba(|size, bytes| {
            assert_eq!(size, dimensions(64, 48).unwrap());
            assert_eq!(bytes.len(), 64 * 48 * 4);
            let [r, g, b, a] = bytes[..4] else { panic!() };
            assert!(g < 10 && a == 255);
            if count < 20 {
                assert!(r > 240 && b < 10);
            } else {
                assert!(r < 10 && b > 240);
            }
        })?;
        count += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(count, 30);
}

#[test]
fn pause_cancel_and_reopen_discard_even_unread_frames() {
    let mut player = Playback::default();
    let (tx, rx) = mpsc::channel();
    let waker = Waker::new(move || {
        let _ = tx.send(());
    });
    player.open(fixture(), waker.clone()).unwrap();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    player.set_paused(true);
    assert!(player.take().is_none());
    player.set_paused(false);
    let (first, _) = player.take().unwrap();
    assert!(first.frame.is_some());
    player.set_paused(true);
    player.cancel();
    assert!(player.take().is_none());
    let (tx2, rx2) = mpsc::channel();
    player
        .open(
            fixture(),
            Waker::new(move || {
                let _ = tx2.send(());
            }),
        )
        .unwrap();
    rx2.recv_timeout(Duration::from_secs(5)).unwrap();
    player.cancel();
    assert!(player.take().is_none());
    player
        .open(fixture().with_extension("missing"), waker)
        .unwrap();
    let limit = Instant::now() + Duration::from_secs(5);
    let delivery = loop {
        if let Some((delivery, _)) = player.take() {
            break delivery;
        }
        rx.recv_timeout(limit.saturating_duration_since(Instant::now()))
            .unwrap();
    };
    assert!(delivery.frame.is_none());
    assert_eq!(
        delivery.finished.unwrap().unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
}

#[test]
fn seeks_while_paused_and_presents_one_frame_at_the_new_position() {
    let mut player = Playback::default();
    let (tx, rx) = mpsc::channel();
    let waker = Waker::new(move || {
        let _ = tx.send(());
    });
    player.open(fixture(), waker).unwrap();
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    while player.take().is_some() {}
    player.set_paused(true);
    player.seek(Duration::from_secs(1)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let frame = loop {
        if let Some((delivery, _)) = player.take()
            && let Some(frame) = delivery.frame
        {
            break frame;
        }
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap();
    };
    assert!(frame.position() >= Duration::from_secs(1));
    assert!(player.take().is_none());
}

#[test]
fn coalesces_due_frames_without_repeated_wakeups() {
    let (tx, rx) = mpsc::channel();
    let session = Arc::new(Session {
        path: fixture(),
        start: Duration::ZERO,
        wake: Waker::new(move || tx.send(()).unwrap()),
        clock: Mutex::default(),
        changed: Condvar::new(),
    });
    let mut playback = Playback {
        session: Some(Arc::clone(&session)),
        worker: None,
    };
    for y in [16, 90, 235] {
        let frame =
            VideoFrame::nv12(dimensions(2, 2).unwrap(), Duration::ZERO, &[y; 6], 2).unwrap();
        session.submit(frame).unwrap();
    }
    assert_eq!(rx.try_iter().count(), 1);
    let (delivery, _) = playback.take().unwrap();
    let frame = delivery.frame.unwrap();
    let stats = delivery.stats;
    let Planes::Nv12 { y, .. } = frame.planes() else {
        panic!()
    };
    assert_eq!(y, &[235; 4]);
    assert_eq!(
        stats,
        PlaybackStats {
            submitted_frames: 3,
            delivered_frames: 1,
            dropped_frames: 2,
        }
    );
}

#[test]
#[ignore = "requires local codec samples and installed Windows Media Foundation codecs"]
fn local_format_matrix() {
    let root = PathBuf::from(std::env::var_os("GLINT_VIDEO_SAMPLES").unwrap());
    let mut presenter = SdlPresenter::new(dimensions(2, 2).unwrap()).unwrap();
    let mut failed = Vec::new();
    for name in [
        "flower.mp4",
        "flower.webm",
        "vp9.webm",
        "vp9-10.webm",
        "h264.mkv",
        "h264.mov",
        "hevc.mp4",
        "av1.mkv",
        "mpeg4.avi",
        "ffv1.mkv",
        "wmv2.wmv",
        "theora.ogv",
    ] {
        let count = Cell::new(0);
        let mut system = false;
        let mut position = Duration::ZERO;
        let result = decode(&root.join(name), &|| count.get() >= 60, &mut |frame| {
            system = matches!(frame.planes(), Planes::Nv12 { .. });
            presenter.present_video(&frame)?;
            presenter.with_rgba(|_, p| assert_eq!(p[3], 255))?;
            if count.get() > 0 {
                assert!(frame.position() > position);
            }
            position = frame.position();
            count.set(count.get() + 1);
            Ok(())
        });
        let provider = if system { "MF" } else { "OxideAV" };
        println!(
            "{name} {provider} frames={} pts={position:?} result={:?}",
            count.get(),
            result.as_ref().err().map(io::Error::kind)
        );
        if count.get() != 60 || (name == "wmv2.wmv" && !system) || (name == "flower.mp4" && system)
        {
            failed.push(name);
        }
    }
    assert!(failed.is_empty(), "failed samples: {failed:?}");
}

#[test]
#[ignore = "requires the platform synthetic_recording_demo output"]
fn play_synthetic_recording_through_the_default_provider_and_sdl() {
    let path = std::env::var_os("GLINT_SYNTHETIC_MP4").unwrap();
    let size = dimensions(640, 360).unwrap();
    let mut presenter = SdlPresenter::new(size).unwrap();
    let mut count = 0;
    let mut last = Duration::ZERO;
    decode(Path::new(&path), &|| false, &mut |frame| {
        assert_eq!(frame.size(), size);
        if count > 0 {
            assert!(frame.position() > last);
        }
        last = frame.position();
        let x = 52 + count * 6;
        presenter.present_video(&frame)?;
        presenter.with_rgba(|visible, pixels| {
            assert_eq!(visible, size);
            let center = (640 * 168 + x) * 4;
            let [r, g, b, _] = pixels[center..center + 4] else {
                panic!()
            };
            assert!(
                r > 210 && g > 130 && b < 95,
                "motion or color mismatch at frame {count}"
            );
        })?;
        count += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(count, 90);
    println!("Synthetic recording decoded frames={count} final position={last:?}");
}
