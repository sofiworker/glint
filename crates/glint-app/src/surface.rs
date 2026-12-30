//! Coordinate disposable display work independently of the editable photo and export.

use crate::{
    loader::resize::{self, Filtered},
    task::{Latest, Tasks},
};
use glint_core::image::CropRect;
use glint_media::PixelFrame;
use glint_ui::{Resize, Viewer};
use std::io;

#[cfg(all(windows, feature = "sdl3"))]
use {glint_media::PixelLayout, glint_platform::SdlPresenter};

type Blit = fn(&PixelFrame, CropRect, &dyn Fn() -> bool) -> io::Result<PixelFrame>;

#[cfg(all(windows, feature = "sdl3"))]
const SOFTWARE: Option<Blit> = Some(glint_platform::blit_opaque);
#[cfg(not(all(windows, feature = "sdl3")))]
const SOFTWARE: Option<Blit> = None;

struct Prepared {
    view: Filtered,
    rejected: Option<io::Error>,
}

#[cfg(all(windows, feature = "sdl3"))]
enum Presenter {
    Pending,
    Active(SdlPresenter),
    Disabled,
}

pub(crate) struct MediaSurface {
    jobs: Latest<(Resize, Option<Blit>), Prepared>,
    #[cfg(all(windows, feature = "sdl3"))]
    video_jobs: Latest<glint_media::video::VideoFrame, PixelFrame>,
    software: Option<Blit>,
    #[cfg(all(windows, feature = "sdl3"))]
    presenter: Presenter,
    #[cfg(all(windows, feature = "sdl3"))]
    cpu_video: Option<PixelFrame>,
    #[cfg(all(windows, feature = "sdl3"))]
    last_video: Option<glint_media::video::VideoFrame>,
    #[cfg(all(windows, feature = "sdl3"))]
    video_recovery_pending: bool,
}

impl MediaSurface {
    pub(crate) fn new() -> Self {
        Self {
            jobs: Latest::new(prepare),
            #[cfg(all(windows, feature = "sdl3"))]
            video_jobs: Latest::new(prepare_video),
            software: SOFTWARE,
            #[cfg(all(windows, feature = "sdl3"))]
            presenter: Presenter::Pending,
            #[cfg(all(windows, feature = "sdl3"))]
            cpu_video: None,
            #[cfg(all(windows, feature = "sdl3"))]
            last_video: None,
            #[cfg(all(windows, feature = "sdl3"))]
            video_recovery_pending: false,
        }
    }

    pub(crate) fn update(
        &mut self,
        viewer: &mut Viewer,
        tasks: &mut Tasks,
        wake: impl FnOnce() -> cpui::Waker,
    ) -> io::Result<()> {
        let mut wake = Some(wake);
        #[cfg(all(windows, feature = "sdl3"))]
        if let Some(result) = self.video_jobs.take_result() {
            self.video_recovery_pending = false;
            self.cpu_video = Some(result?);
        }
        #[cfg(all(windows, feature = "sdl3"))]
        if matches!(self.presenter, Presenter::Disabled)
            && self.cpu_video.is_none()
            && let Some(frame) = self.last_video.take()
        {
            self.video_recovery_pending = true;
            self.video_jobs.request(
                tasks,
                frame,
                wake.take().expect("one display request uses the UI waker")(),
            )?;
        }
        #[cfg(all(windows, feature = "sdl3"))]
        viewer.set_native_view_required(!matches!(self.presenter, Presenter::Disabled));
        if let Some(job) = viewer.take_resize() {
            // A fresh request comes directly from this viewer. No callback or
            // asynchronous work can change its source before submission.
            #[cfg(all(windows, feature = "sdl3"))]
            if job.size == job.source.size()
                && matches!(
                    job.source.layout(),
                    PixelLayout::Gray8 | PixelLayout::Rgb8 | PixelLayout::Rgba8
                )
                && let Some(view) = self.render_region(&job.source, job.region)
            {
                self.jobs.cancel();
                viewer.finish_resize(&job, view);
                return Ok(());
            }
            self.jobs.request(
                tasks,
                (job, self.software),
                wake.take().expect("one display request uses the UI waker")(),
            )?;
        }
        if let Some(prepared) = self.take_view()? {
            let (job, image) = prepared.view;
            // Validate the generation before native submission. The CPUI
            // painter also rejects stale work, but an external presenter has
            // already made a stale frame visible by that point.
            if viewer.resize_is_current(&job, &image) {
                if let Some(error) = prepared.rejected {
                    self.disable_software(error.kind());
                }
                viewer.finish_resize(&job, self.render_prepared(image));
            }
        }
        Ok(())
    }

    fn take_view(&mut self) -> io::Result<Option<Prepared>> {
        let Some(prepared) = self.jobs.take_result().transpose()? else {
            return Ok(None);
        };
        Ok(Some(prepared))
    }

    fn disable_software(&mut self, kind: io::ErrorKind) {
        // Do not retry a failing backend for every pan in the same window.
        self.software = None;
        eprintln!("Glint SDL software drawing failed ({kind:?}), using the reference raster");
    }

    pub(crate) fn detach(&mut self) {
        // Dropping the reply channel also invalidates an unread completion on reopen.
        self.jobs.cancel();
        #[cfg(all(windows, feature = "sdl3"))]
        self.video_jobs.cancel();
        self.software = SOFTWARE;
        #[cfg(all(windows, feature = "sdl3"))]
        {
            self.presenter = Presenter::Pending;
            self.cpu_video = None;
            self.last_video = None;
            self.video_recovery_pending = false;
        }
    }

    #[cfg(all(windows, feature = "sdl3"))]
    pub(crate) fn clear_video(&mut self) {
        self.video_jobs.cancel();
        self.cpu_video = None;
        self.last_video = None;
        self.video_recovery_pending = false;
    }

    #[cfg(all(windows, feature = "sdl3"))]
    pub(crate) fn present_video(
        &mut self,
        frame: glint_media::video::VideoFrame,
        tasks: &mut Tasks,
        wake: cpui::Waker,
    ) -> io::Result<()> {
        self.jobs.cancel();
        if matches!(self.presenter, Presenter::Disabled) {
            self.cpu_video = None;
            self.video_recovery_pending = true;
            self.video_jobs.request(tasks, frame, wake)?;
            return Ok(());
        }
        let result = match self.presenter(frame.size()) {
            Ok(Some(presenter)) => presenter.present_video(&frame),
            Ok(None) => Err(io::ErrorKind::Unsupported.into()),
            Err(error) => Err(error),
        };
        match result {
            Ok(()) => {
                self.cpu_video = None;
                self.last_video = Some(frame);
                Ok(())
            }
            Err(error) => {
                self.presenter = Presenter::Disabled;
                self.last_video = None;
                self.cpu_video = None;
                self.video_recovery_pending = true;
                eprintln!(
                    "Glint SDL video presenter failed ({:?}), scheduling CPU recovery",
                    error.kind()
                );
                self.video_jobs.request(tasks, frame, wake)
            }
        }
    }

    #[cfg(all(windows, feature = "sdl3"))]
    pub(crate) fn paint_video(
        &mut self,
        viewer: &Viewer,
        frame: &mut cpui::Frame<'_>,
        rect: cpui::Rect,
    ) -> io::Result<()> {
        if let Some(image) = &self.cpu_video {
            viewer.paint_video(frame, rect, image.size(), image.pixels());
            return Ok(());
        }
        if matches!(self.presenter, Presenter::Disabled) && self.video_recovery_pending {
            return Ok(());
        }
        let result = match &mut self.presenter {
            Presenter::Active(presenter) => {
                presenter.with_rgba(|size, pixels| viewer.paint_video(frame, rect, size, pixels))
            }
            _ => Err(io::ErrorKind::NotConnected.into()),
        };
        if let Err(error) = result {
            self.presenter = Presenter::Disabled;
            eprintln!(
                "Glint SDL video surface failed while painting ({:?}), scheduling CPU recovery",
                error.kind()
            );
            if self.last_video.is_some() {
                // The next update transfers the last frame to the worker. Do
                // not convert a full video frame inside CPUI's paint callback.
                return Ok(());
            }
            return Err(io::ErrorKind::NotConnected.into());
        }
        Ok(())
    }

    #[cfg(all(windows, feature = "sdl3"))]
    fn presenter(
        &mut self,
        size: glint_core::image::PixelSize,
    ) -> io::Result<Option<&mut SdlPresenter>> {
        if matches!(self.presenter, Presenter::Pending) {
            self.presenter = Presenter::Active(SdlPresenter::new(size)?);
        }
        match &mut self.presenter {
            Presenter::Active(presenter) => Ok(Some(presenter)),
            _ => Ok(None),
        }
    }

    /// Shares the presentation path between progressive previews and filtered views.
    /// Keep the prepared pixels available until the renderer succeeds.
    pub(crate) fn render_prepared(&mut self, image: PixelFrame) -> PixelFrame {
        #[cfg(all(windows, feature = "sdl3"))]
        if let Some(rendered) = self.render_region(
            &image,
            CropRect {
                x: 0,
                y: 0,
                size: image.size(),
            },
        ) {
            return rendered;
        }
        image
    }

    #[cfg(all(windows, feature = "sdl3"))]
    fn render_region(&mut self, image: &PixelFrame, region: CropRect) -> Option<PixelFrame> {
        let result = self.presenter(region.size).and_then(|presenter| {
            presenter
                .map(|p| p.render_region(image.view(), region))
                .transpose()
        });
        match result {
            Ok(rendered) => rendered,
            Err(error) if error.kind() == io::ErrorKind::Unsupported => None,
            Err(error) => {
                self.presenter = Presenter::Disabled;
                eprintln!(
                    "Glint SDL media presenter failed ({:?}), using the CPU raster",
                    error.kind()
                );
                None
            }
        }
    }
}

fn prepare(
    (job, software): (Resize, Option<Blit>),
    cancelled: &dyn Fn() -> bool,
) -> io::Result<Prepared> {
    if cancelled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let source = &job.source;
    if !job.region.fits_within(job.size) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // Only a one-to-one blit preserves the settled filter exactly. The renderer
    // never sees a full-size source texture for a downscaled preview.
    let mut rejected = None;
    if let Some(blit) = software
        && job.size == source.size()
        && (source.gray8().is_some() || source.rgb8().is_some())
    {
        match blit(source, job.region, cancelled) {
            Ok(view) if view.size() == job.region.size && view.rgba8().is_some() => {
                return Ok(Prepared {
                    view: (job, view),
                    rejected: None,
                });
            }
            Ok(_) => rejected = Some(io::ErrorKind::InvalidData.into()),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::Interrupted | io::ErrorKind::InvalidInput
                ) =>
            {
                return Err(error);
            }
            // A limit on this view says nothing about the next photo.
            Err(error) if error.kind() == io::ErrorKind::Unsupported => {}
            Err(error) => rejected = Some(error),
        }
    }
    Ok(Prepared {
        view: resize::filter(job, cancelled)?,
        rejected,
    })
}

#[cfg(all(windows, feature = "sdl3"))]
fn prepare_video(
    frame: glint_media::video::VideoFrame,
    cancelled: &dyn Fn() -> bool,
) -> io::Result<PixelFrame> {
    frame.to_rgba8_cancellable(cancelled)
}

#[cfg(test)]
mod viewer_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use glint_core::image::PixelSize;
    use glint_ui::ImageResult;
    use std::{
        path::Path,
        sync::{Arc, mpsc},
        time::Duration,
    };

    fn gray_job() -> Resize {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../glint-media/tests/fixtures/orientation-1.jpg");
        let (source, _) = glint_media::decode_with_format(&path).unwrap();
        assert!(source.gray8().is_some());
        Resize {
            size: source.size(),
            source: Arc::new(source),
            region: CropRect {
                x: 5,
                y: 2,
                size: PixelSize::new(7, 3).unwrap(),
            },
        }
    }

    fn reject(_: &PixelFrame, _: CropRect, _: &dyn Fn() -> bool) -> io::Result<PixelFrame> {
        Err(io::Error::other("injected drawing failure"))
    }

    fn finish(surface: &mut MediaSurface, tasks: &mut Tasks, job: Resize) {
        let (tx, rx) = mpsc::channel();
        let wake = cpui::Waker::new(move || tx.send(()).unwrap());
        surface
            .jobs
            .request(tasks, (job, surface.software), wake)
            .unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
    }

    #[test]
    fn failed_blit_restores_the_same_crop_and_detach_drops_unread_work() {
        let mut tasks = Tasks::default();
        let mut surface = MediaSurface::new();
        surface.software = Some(reject);
        let job = gray_job();
        let original = Arc::clone(&job.source);
        let expected = original
            .display_region(job.size, job.region, &|| false)
            .unwrap();
        finish(&mut surface, &mut tasks, job);
        let prepared = surface.take_view().unwrap().unwrap();
        let (done, view) = prepared.view;
        assert!(Arc::ptr_eq(&done.source, &original));
        assert_eq!(view.pixels(), expected.pixels());
        surface.disable_software(
            prepared
                .rejected
                .as_ref()
                .expect("the injected blit failure is recorded")
                .kind(),
        );
        assert!(surface.software.is_none());

        finish(&mut surface, &mut tasks, gray_job());
        surface.detach();
        surface.detach();
        assert!(surface.take_view().unwrap().is_none());
        assert_eq!(surface.software.is_some(), SOFTWARE.is_some());
        let reopened = gray_job();
        let current = Arc::clone(&reopened.source);
        finish(&mut surface, &mut tasks, reopened);
        let prepared = surface.take_view().unwrap().unwrap();
        let (done, _) = prepared.view;
        assert!(Arc::ptr_eq(&done.source, &current));
    }

    #[test]
    fn stale_result_does_not_disable_the_backend() {
        let mut tasks = Tasks::default();
        let mut surface = MediaSurface::new();
        surface.software = Some(reject);
        let stale = gray_job();
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../glint-media/tests/fixtures/orientation-1.jpg");
        let (current, _) = glint_media::decode_with_format(&path).unwrap();
        let mut viewer = Viewer::default();
        viewer.finish(Ok(ImageResult::Opened(None, current)));

        finish(&mut surface, &mut tasks, stale);
        surface
            .update(&mut viewer, &mut tasks, || {
                panic!("stale work must not queue a view")
            })
            .unwrap();
        assert!(surface.software.is_some());
    }

    #[test]
    fn cancelled_or_invalid_work_does_not_publish_a_replacement() {
        let stopped = prepare((gray_job(), Some(reject)), &|| true);
        assert_eq!(stopped.err().unwrap().kind(), io::ErrorKind::Interrupted);
        let mut invalid = gray_job();
        invalid.region.x = u32::MAX;
        let failed = prepare((invalid, SOFTWARE), &|| false);
        assert_eq!(failed.err().unwrap().kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn downscaling_keeps_the_reference_filter_even_with_a_blitter() {
        let mut job = gray_job();
        job.size = PixelSize::new(15, 7).unwrap();
        let expected = job
            .source
            .display_region(job.size, job.region, &|| false)
            .unwrap();
        let result = prepare((job, Some(reject)), &|| false).unwrap();
        assert!(result.rejected.is_none());
        assert_eq!(result.view.1.pixels(), expected.pixels());
    }

    #[test]
    fn unsupported_view_is_local_but_a_wrong_sized_result_rejects_the_backend() {
        let unsupported: Blit = |_, _, _| Err(io::ErrorKind::Unsupported.into());
        let wrong: Blit = |source, _, _| PixelFrame::allocate(source.size());
        for (blit, reject_backend) in [(unsupported, false), (wrong, true)] {
            let job = gray_job();
            let expected = job
                .source
                .display_region(job.size, job.region, &|| false)
                .unwrap();
            let result = prepare((job, Some(blit)), &|| false).unwrap();
            assert_eq!(result.rejected.is_some(), reject_backend);
            assert_eq!(result.view.1.pixels(), expected.pixels());
        }
    }

    #[cfg(all(windows, feature = "sdl3"))]
    #[test]
    fn disabled_video_presenter_keeps_playback_visible_with_a_cpu_raster() {
        use glint_media::video::{VideoFrame, dimensions};
        use std::time::Duration;

        let size = dimensions(2, 2).unwrap();
        let frame =
            VideoFrame::nv12(size, Duration::ZERO, &[16, 235, 16, 235, 128, 128], 2).unwrap();
        let mut surface = MediaSurface::new();
        surface.presenter = Presenter::Disabled;
        let mut tasks = Tasks::default();
        let (tx, rx) = mpsc::channel();

        surface
            .present_video(
                frame,
                &mut tasks,
                cpui::Waker::new(move || tx.send(()).unwrap()),
            )
            .unwrap();
        assert!(surface.cpu_video.is_none());
        assert!(surface.video_recovery_pending);
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        surface
            .update(&mut Viewer::default(), &mut tasks, || {
                panic!("no second recovery request expected")
            })
            .unwrap();

        let image = surface
            .cpu_video
            .as_ref()
            .expect("the CPU recovery frame is retained");
        assert_eq!(image.size(), size);
        assert_eq!(
            image.pixels(),
            [
                0, 0, 0, 255, 255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255
            ]
        );
        surface.detach();
        assert!(surface.cpu_video.is_none());
    }

    #[cfg(all(windows, feature = "sdl3"))]
    #[test]
    fn submits_a_prepared_frame_to_the_optional_presenter() {
        let size = PixelSize::new(2, 1).expect("test dimensions are nonzero");
        let image = PixelFrame::from_packed(size, glint_media::PixelLayout::Gray8, vec![1, 2])
            .expect("valid test frame");
        let mut surface = MediaSurface::new();
        let rendered = surface.render_prepared(image);
        assert!(matches!(surface.presenter, Presenter::Active(_)));
        assert_eq!(rendered.size(), size);
        assert_eq!(rendered.pixels(), &[1, 1, 1, 255, 2, 2, 2, 255]);
    }

    #[cfg(all(windows, feature = "sdl3"))]
    #[test]
    fn sdl_draws_the_requested_gray_region_without_touching_the_file_pixels() {
        let job = gray_job();
        let original = job.source.pixels().to_vec();
        let expected = job
            .source
            .display_region(job.size, job.region, &|| false)
            .unwrap();
        assert!(SOFTWARE.is_some());
        let result = prepare((job, SOFTWARE), &|| false).unwrap();
        assert!(result.rejected.is_none());
        let (job, view) = result.view;
        assert_eq!(view.pixels(), expected.pixels());
        assert_eq!(job.source.pixels(), original);
    }
}
