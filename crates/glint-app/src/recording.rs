//! One acknowledged recording worker, independent of playback and image jobs.

use cpui::{
    Ui, Waker, Window,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
};
use glint_core::image::DesktopRect;
use glint_platform::{RecordingCommand as Command, RecordingOutcome, RecordingState};
use glint_ui::recording::{Action, Status};
use std::{
    io,
    path::PathBuf,
    sync::mpsc::{self, Receiver, SyncSender},
    thread,
    time::Instant,
};

pub(crate) fn window() -> Window {
    Window::named("screen-recording")
}

#[derive(Clone)]
pub(crate) struct Region {
    pub(crate) sources: Vec<glint_platform::DisplaySource>,
    pub(crate) bounds: DesktopRect,
    pub(crate) area: DesktopRect,
    pub(crate) path: PathBuf,
}

enum Event {
    State(RecordingState),
    Finished(io::Result<RecordingOutcome>),
}

struct Worker {
    commands: Option<SyncSender<Command>>,
    events: Receiver<Event>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Worker {
    fn start(region: Region, wake: Waker) -> io::Result<Self> {
        // At most one unacknowledged toggle plus Stop. The return channel
        // holds one transition and completion even if the UI is shutting down.
        let (commands, rx) = mpsc::sync_channel(2);
        let (send, events) = mpsc::sync_channel(2);
        let thread = thread::Builder::new()
            .name("glint-recorder".into())
            .spawn(move || {
                // No recording objects are reused after an unwind. Only the
                // completion channel and event-loop wake handle survive.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    glint_platform::record_region(
                        &region.sources,
                        region.bounds,
                        region.area,
                        &region.path,
                        &rx,
                        |state| {
                            if send.send(Event::State(state)).is_ok() {
                                wake.wake();
                            }
                        },
                    )
                }))
                .unwrap_or_else(|_| Err(io::Error::other("recording worker stopped unexpectedly")));
                if send.send(Event::Finished(result)).is_ok() {
                    wake.wake();
                }
            })?;
        Ok(Self {
            commands: Some(commands),
            events,
            thread: Some(thread),
        })
    }

    fn send(&mut self, command: Command) {
        if let Some(tx) = &self.commands
            && tx.try_send(command).is_err()
        {
            // Disconnect also stops and finalizes. A full channel should be
            // unreachable because a pending toggle disables further toggles.
            self.commands = None;
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // An unexpected app teardown must also wait for encoder finalization.
        self.commands = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            eprintln!("Glint recording thread shutdown failed");
        }
    }
}

pub(crate) struct Session {
    region: Region,
    status: Status,
    since: Instant,
    worker: Option<Worker>,
    excluded: bool,
    dismiss: bool,
    play: bool,
}

impl Session {
    pub(crate) fn new(region: Region) -> Self {
        Self {
            region,
            status: Status::Ready,
            since: Instant::now(),
            worker: None,
            excluded: false,
            dismiss: false,
            play: false,
        }
    }

    pub(crate) fn show(&mut self, ui: &mut Ui<'_>, can_play: bool) {
        if self.status == Status::Ready && !self.excluded {
            if exclude(ui).is_err() {
                self.status = Status::ExclusionFailed;
            } else {
                self.excluded = true;
            }
        }
        let status = match self.status {
            Status::Active(base) => Status::Active(base + self.since.elapsed()),
            other => other,
        };
        let size = glint_media::video::recording_size(self.region.bounds, self.region.area)
            .expect("the selection worker accepted a single bounded recording region");
        let Some(action) = glint_ui::recording::show(ui, status, size, &self.region.path, can_play)
        else {
            return;
        };
        match action {
            Action::Start if self.status == Status::Ready => {
                match Worker::start(self.region.clone(), ui.waker()) {
                    Ok(worker) => {
                        self.worker = Some(worker);
                        self.status = Status::Starting;
                    }
                    Err(error) => self.failed(error),
                }
            }
            Action::Pause | Action::Resume => {
                if let Some(worker) = &mut self.worker {
                    if action == Action::Pause {
                        self.status = Status::Pausing;
                        worker.send(Command::Pause);
                    } else {
                        self.status = Status::Starting;
                        worker.send(Command::Resume);
                    }
                }
            }
            Action::Stop => self.stop(),
            Action::Play if can_play => {
                self.play = true;
                self.dismiss = true;
            }
            Action::Close => self.dismiss = true,
            _ => {}
        }
        ui.request_repaint();
        ui.waker().wake();
    }

    pub(crate) fn stop(&mut self) {
        if let Some(worker) = &mut self.worker
            && self.status != Status::Stopping
        {
            self.status = Status::Stopping;
            worker.send(Command::Stop);
        }
    }

    pub(crate) fn busy(&self) -> bool {
        self.worker.is_some()
    }

    fn failed(&mut self, error: io::Error) {
        eprintln!("Glint recording: {}", error.kind());
        self.status = Status::Failed;
    }

    /// Returns true when a pending quit must be cancelled to report an issue.
    pub(crate) fn update(&mut self) -> bool {
        while let Some(event) = self
            .worker
            .as_ref()
            .and_then(|worker| worker.events.try_recv().ok())
        {
            match event {
                Event::State(state) if self.status != Status::Stopping => {
                    self.since = Instant::now();
                    self.status = match state {
                        RecordingState::Recording(at) => Status::Active(at),
                        RecordingState::Paused(at) => Status::Paused(at),
                    };
                }
                Event::State(_) => {}
                Event::Finished(result) => {
                    self.worker = None;
                    match result {
                        Ok(saved) => {
                            self.region.path = saved.path;
                            self.status = if saved.publication_error.is_some() {
                                Status::Recovered
                            } else if saved.interruption.is_some() {
                                Status::Interrupted
                            } else {
                                Status::Saved
                            };
                        }
                        Err(error) => self.failed(error),
                    }
                    return self.status != Status::Saved;
                }
            }
        }
        false
    }

    pub(crate) fn dismissed(&self) -> bool {
        self.dismiss && !self.busy()
    }

    pub(crate) fn playback(&self) -> Option<PathBuf> {
        self.play.then(|| self.region.path.clone())
    }
}

fn exclude(ui: &Ui<'_>) -> io::Result<()> {
    let handle = ui.window_handle().map_err(io::Error::other)?;
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return Err(io::ErrorKind::Unsupported.into());
    };
    glint_platform::exclude_recording_controls(win.hwnd)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn closing_during_pause_waits_for_one_stop_and_keeps_recovery_errors_visible() {
        let area = DesktopRect::new(0, 0, 320, 180).unwrap();
        let mut recorder = Session::new(Region {
            sources: Vec::new(),
            bounds: area,
            area,
            path: "new.mp4".into(),
        });
        let (tx, events) = mpsc::sync_channel(2);
        let (commands, rx) = mpsc::sync_channel(2);
        recorder.worker = Some(Worker {
            events,
            commands: Some(commands),
            thread: None,
        });
        recorder.status = Status::Pausing;
        recorder.stop();
        recorder.stop();
        assert_eq!(rx.try_recv().unwrap(), Command::Stop);
        assert!(rx.try_recv().is_err());
        tx.send(Event::State(RecordingState::Paused(Duration::from_secs(1))))
            .unwrap();
        assert!(!recorder.update());
        assert_eq!(recorder.status, Status::Stopping);
        assert!(recorder.busy());
        assert!(!recorder.dismissed());
        tx.send(Event::Finished(Ok(RecordingOutcome {
            path: "recovered.mp4".into(),
            interruption: None,
            publication_error: Some(io::ErrorKind::AlreadyExists.into()),
        })))
        .unwrap();
        assert!(recorder.update());
        assert!(!recorder.busy());
        assert_eq!(recorder.status, Status::Recovered);
        assert_eq!(recorder.region.path, PathBuf::from("recovered.mp4"));
        assert!(recorder.playback().is_none());
    }
}
