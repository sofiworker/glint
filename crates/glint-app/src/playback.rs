//! A single lazy worker owns both decoder providers. The UI only takes due frames.

use cpui::Waker;
use glint_media::video::{self, VideoFrame};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Playback {
    worker: Option<Worker>,
    session: Option<Arc<Session>>,
}

struct Worker {
    inbox: Arc<Inbox>,
    stopped: mpsc::Receiver<()>,
}

#[derive(Default)]
struct Inbox {
    request: Mutex<Request>,
    ready: Condvar,
}

#[derive(Default)]
enum Request {
    #[default]
    Idle,
    Open(Arc<Session>),
    Stop,
}

struct Session {
    path: PathBuf,
    start: Duration,
    wake: Waker,
    clock: Mutex<Clock>,
    changed: Condvar,
}

#[derive(Default)]
struct Clock {
    origin: Option<Instant>,
    paused_at: Option<Instant>,
    paused_step: bool,
    paused_frame: bool,
    cancelled: bool,
    stats: PlaybackStats,
    delivery: Delivery,
}

/// Session-local counters for the bounded video handoff.
///
/// `dropped_frames` counts frames replaced before the UI consumed them. It
/// does not include frames discarded before the requested seek position or
/// frames rejected by a decoder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PlaybackStats {
    pub(crate) submitted_frames: u64,
    pub(crate) delivered_frames: u64,
    pub(crate) dropped_frames: u64,
}

#[derive(Default)]
pub(crate) struct Delivery {
    pub(crate) frame: Option<VideoFrame>,
    pub(crate) finished: Option<io::Result<()>>,
    pub(crate) stats: PlaybackStats,
}

impl Playback {
    pub(crate) fn open(&mut self, path: PathBuf, wake: Waker) -> io::Result<()> {
        self.open_at(path, wake, Duration::ZERO, false)
    }

    pub(crate) fn seek(&mut self, position: Duration) -> io::Result<()> {
        let session = self.session.as_ref().ok_or(io::ErrorKind::NotConnected)?;
        let path = session.path.clone();
        let wake = session.wake.clone();
        let paused = session
            .clock
            .lock()
            .expect("clock updates cannot panic")
            .paused_at
            .is_some();
        self.open_at(path, wake, position, paused)
    }

    fn open_at(
        &mut self,
        path: PathBuf,
        wake: Waker,
        start: Duration,
        paused: bool,
    ) -> io::Result<()> {
        self.cancel();
        if self.worker.is_none() {
            self.worker = Some(Worker::start()?);
        }
        let now = Instant::now();
        let origin = (!start.is_zero()).then(|| now.checked_sub(start)).flatten();
        let session = Arc::new(Session {
            path,
            start,
            wake,
            clock: Mutex::new(Clock {
                origin,
                paused_at: paused.then_some(now),
                paused_step: paused,
                ..Clock::default()
            }),
            changed: Condvar::new(),
        });
        let worker = self.worker.as_ref().expect("worker started successfully");
        worker.send(Request::Open(Arc::clone(&session)));
        self.session = Some(session);
        Ok(())
    }

    pub(crate) fn cancel(&mut self) {
        if let Some(session) = self.session.take() {
            session
                .clock
                .lock()
                .expect("clock updates cannot panic")
                .cancelled = true;
            session.changed.notify_one();
        }
    }

    pub(crate) fn set_paused(&self, paused: bool) {
        let Some(session) = &self.session else { return };
        let mut clock = session.clock.lock().expect("clock updates cannot panic");
        let now = Instant::now();
        if paused {
            clock.paused_at.get_or_insert(now);
        } else {
            clock.paused_step = false;
            if let Some(start) = clock.paused_at.take()
                && let Some(origin) = &mut clock.origin
            {
                *origin += now.duration_since(start);
            }
        }
        drop(clock);
        session.changed.notify_one();
    }

    pub(crate) fn take(&mut self) -> Option<(Delivery, &Path)> {
        let session = self.session.as_ref()?;
        let mut clock = session.clock.lock().expect("clock updates cannot panic");
        if (clock.paused_at.is_some() && !clock.paused_frame)
            || (clock.delivery.frame.is_none() && clock.delivery.finished.is_none())
        {
            return None;
        }
        clock.paused_frame = false;
        if clock.delivery.frame.is_some() {
            clock.stats.delivered_frames = clock.stats.delivered_frames.saturating_add(1);
        }
        let mut delivery = std::mem::take(&mut clock.delivery);
        delivery.stats = clock.stats;
        Some((delivery, &session.path))
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.cancel();
        if let Some(worker) = &self.worker {
            worker.send(Request::Stop);
            // Only at process exit. A blocked OS read may outlive the grace period.
            if worker.stopped.recv_timeout(Duration::from_secs(2)).is_err() {
                eprintln!("Glint video worker did not shut down cleanly");
            }
        }
    }
}

impl Worker {
    fn start() -> io::Result<Self> {
        let inbox = Arc::new(Inbox::default());
        let receiver = Arc::clone(&inbox);
        let (tx, stopped) = mpsc::channel();
        thread::Builder::new()
            .name("glint-video".into())
            .spawn(move || {
                loop {
                    let slot = receiver
                        .request
                        .lock()
                        .expect("only request swaps hold the lock");
                    let mut slot = receiver
                        .ready
                        .wait_while(slot, |r| matches!(r, Request::Idle))
                        .expect("only request swaps hold the lock");
                    let request = std::mem::take(&mut *slot);
                    drop(slot);
                    let Request::Open(session) = request else {
                        break;
                    };
                    if session.cancelled() {
                        continue;
                    }
                    let result = decode_from(
                        &session.path,
                        session.start,
                        &|| session.cancelled(),
                        &mut |frame| session.submit(frame),
                    );
                    let mut clock = session.clock.lock().expect("clock updates cannot panic");
                    if !clock.cancelled {
                        clock.delivery.finished = Some(result);
                        drop(clock);
                        session.wake.wake();
                    }
                }
                // The desktop may already have left after a shutdown timeout.
                let _ = tx.send(());
            })?;
        Ok(Self { inbox, stopped })
    }

    fn send(&self, request: Request) {
        let mut slot = self
            .inbox
            .request
            .lock()
            .expect("only request swaps hold the lock");
        let old = std::mem::replace(&mut *slot, request);
        drop(slot);
        drop(old);
        self.inbox.ready.notify_one();
    }
}

impl Session {
    fn cancelled(&self) -> bool {
        self.clock
            .lock()
            .expect("clock updates cannot panic")
            .cancelled
    }

    fn submit(&self, frame: VideoFrame) -> io::Result<()> {
        let mut clock = self.clock.lock().expect("clock updates cannot panic");
        loop {
            if clock.cancelled {
                return Err(io::ErrorKind::Interrupted.into());
            }
            if clock.paused_at.is_some() && !clock.paused_step {
                clock = self
                    .changed
                    .wait(clock)
                    .expect("clock updates cannot panic");
                continue;
            }
            if clock.paused_at.is_some() {
                clock.paused_step = false;
                clock.paused_frame = true;
            }
            let elapsed = clock.origin.get_or_insert_with(Instant::now).elapsed();
            let delay = frame.position().saturating_sub(elapsed);
            if delay.is_zero() {
                break;
            }
            clock = self
                .changed
                .wait_timeout(clock, delay)
                .expect("clock updates cannot panic")
                .0;
        }
        // Only the newest due frame is useful. One pending frame and one
        // waiting for its deadline bound the scheduler to 32 MiB of samples.
        clock.stats.submitted_frames = clock.stats.submitted_frames.saturating_add(1);
        let old = clock.delivery.frame.replace(frame);
        if old.is_some() {
            clock.stats.dropped_frames = clock.stats.dropped_frames.saturating_add(1);
        }
        drop(clock);
        if old.is_none() {
            self.wake.wake();
        }
        Ok(())
    }
}

#[cfg(test)]
fn decode(
    path: &Path,
    cancelled: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(VideoFrame) -> io::Result<()>,
) -> io::Result<()> {
    decode_from(path, Duration::ZERO, cancelled, emit)
}

fn decode_from(
    path: &Path,
    position: Duration,
    cancelled: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(VideoFrame) -> io::Result<()>,
) -> io::Result<()> {
    let mut delivered = false;
    let result = video::decode_from(path, position, cancelled, &mut |frame| {
        delivered = true;
        emit(frame)
    });
    // Never restart a partially played clip, retry bad input or bypass limits.
    if !delivered
        && !cancelled()
        && result
            .as_ref()
            .is_err_and(|e| e.kind() == io::ErrorKind::Unsupported)
    {
        return glint_platform::decode_system_video_from(path, position, cancelled, emit);
    }
    result
}

#[cfg(test)]
mod tests;
