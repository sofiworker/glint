//! Event-driven background work for the resident CPUI application.

#[cfg(test)]
mod tests;

use cpui::Waker;
use std::{
    io,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    runtime::{Builder, Runtime},
    sync::{Notify, oneshot},
    task::{JoinHandle, spawn_blocking},
};

/// The desktop owns one lazy runtime. Tray-only sessions start no task threads.
#[derive(Default)]
pub(crate) struct Tasks(Option<Runtime>);

impl Tasks {
    fn spawn(
        &mut self,
        future: impl Future<Output = ()> + Send + 'static,
    ) -> io::Result<JoinHandle<()>> {
        let runtime = match &mut self.0 {
            Some(runtime) => runtime,
            None => self.0.insert(
                Builder::new_multi_thread()
                    .worker_threads(1)
                    .max_blocking_threads(1)
                    .thread_name("glint-task")
                    .build()?,
            ),
        };
        Ok(runtime.spawn(future))
    }
}

impl Drop for Tasks {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            // Only at application exit. A synchronous OS read may outlive the grace period.
            runtime.shutdown_timeout(Duration::from_secs(2));
        }
    }
}

/// One acknowledged operation. The owner must consume its result before quitting.
pub(crate) struct Single<T = ()> {
    result: Option<oneshot::Receiver<io::Result<T>>>,
}

impl<T> Default for Single<T> {
    fn default() -> Self {
        Self { result: None }
    }
}

impl<T: Send + 'static> Single<T> {
    pub(crate) fn start(
        &mut self,
        tasks: &mut Tasks,
        wake: Waker,
        work: impl FnOnce() -> io::Result<T> + Send + 'static,
    ) -> io::Result<()> {
        if self.result.is_some() {
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        let (reply, result) = oneshot::channel();
        tasks.spawn(async move {
            let outcome = spawn_blocking(work)
                .await
                .map_err(io::Error::other)
                .and_then(|r| r);
            if reply.send(outcome).is_ok() {
                wake.wake();
            }
        })?;
        self.result = Some(result);
        Ok(())
    }

    pub(crate) fn take_result(&mut self) -> Option<io::Result<T>> {
        take_reply(&mut self.result)
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.result.is_some()
    }
}

struct Job<I, O> {
    input: I,
    reply: oneshot::Sender<io::Result<O>>,
    wake: Waker,
}

struct Inbox<I, O> {
    pending: Mutex<Option<Job<I, O>>>,
    changed: Notify,
}

impl<I, O> Inbox<I, O> {
    fn swap(&self, job: Option<Job<I, O>>) -> Option<Job<I, O>> {
        // Drop old image buffers and invoke callbacks only after releasing the lock.
        let mut slot = self
            .pending
            .lock()
            .expect("only a swap runs under this lock");
        std::mem::replace(&mut *slot, job)
    }
}

/// Serial work where a new request supersedes the previous one. Never use for saves.
pub(crate) struct Latest<I, O> {
    inbox: Arc<Inbox<I, O>>,
    process: fn(I, &dyn Fn() -> bool) -> io::Result<O>,
    worker: Option<JoinHandle<()>>,
    result: Option<oneshot::Receiver<io::Result<O>>>,
}

impl<I: Send + 'static, O: Send + 'static> Latest<I, O> {
    pub(crate) fn new(process: fn(I, &dyn Fn() -> bool) -> io::Result<O>) -> Self {
        Self {
            inbox: Arc::new(Inbox {
                pending: Mutex::new(None),
                changed: Notify::new(),
            }),
            process,
            worker: None,
            result: None,
        }
    }

    pub(crate) fn request(&mut self, tasks: &mut Tasks, input: I, wake: Waker) -> io::Result<()> {
        if self.worker.is_none() {
            self.worker = Some(tasks.spawn(Self::run(Arc::clone(&self.inbox), self.process))?);
        }
        let (reply, result) = oneshot::channel();
        // Dropping the previous receiver invalidates even a completed but unread result.
        self.result = Some(result);
        drop(self.inbox.swap(Some(Job { input, reply, wake })));
        self.inbox.changed.notify_one();
        Ok(())
    }

    async fn run(inbox: Arc<Inbox<I, O>>, process: fn(I, &dyn Fn() -> bool) -> io::Result<O>) {
        loop {
            inbox.changed.notified().await;
            let Some(Job { input, reply, wake }) = inbox.swap(None) else {
                continue;
            };
            let work = spawn_blocking(move || {
                if reply.is_closed() {
                    return false;
                }
                let result = process(input, &|| reply.is_closed());
                reply.send(result).is_ok()
            });
            // A failed join closes the reply. Wake CPUI to report that failure too.
            if !matches!(work.await, Ok(false)) {
                wake.wake();
            }
        }
    }

    pub(crate) fn cancel(&mut self) {
        self.result = None;
        drop(self.inbox.swap(None));
    }

    pub(crate) fn take_result(&mut self) -> Option<io::Result<O>> {
        take_reply(&mut self.result)
    }
}

fn take_reply<O>(reply: &mut Option<oneshot::Receiver<io::Result<O>>>) -> Option<io::Result<O>> {
    let result = match reply.as_mut()?.try_recv() {
        Ok(result) => result,
        Err(oneshot::error::TryRecvError::Empty) => return None,
        Err(oneshot::error::TryRecvError::Closed) => {
            Err(io::Error::other("Background task stopped"))
        }
    };
    *reply = None;
    Some(result)
}

impl<I, O> Drop for Latest<I, O> {
    fn drop(&mut self) {
        self.result = None;
        if let Some(worker) = self.worker.take() {
            worker.abort();
        }
    }
}
