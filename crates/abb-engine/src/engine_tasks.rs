use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::{AppError, Result};
use tokio::sync::Notify;
use tokio_util::task::TaskTracker;

#[derive(Clone, Default)]
pub(crate) struct EngineTasks {
    tracker: TaskTracker,
    admission: Arc<Mutex<()>>,
    closing: tokio_util::sync::CancellationToken,
    in_flight: Arc<AtomicUsize>,
    idle: Arc<Notify>,
}

struct InFlightGuard {
    in_flight: Arc<AtomicUsize>,
    idle: Arc<Notify>,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        if self.in_flight.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.idle.notify_waiters();
        }
    }
}

impl EngineTasks {
    fn track_in_flight(&self) -> InFlightGuard {
        self.in_flight.fetch_add(1, Ordering::AcqRel);
        InFlightGuard {
            in_flight: Arc::clone(&self.in_flight),
            idle: Arc::clone(&self.idle),
        }
    }

    pub(crate) fn admit<T>(&self, register: impl FnOnce() -> T) -> Result<T> {
        let _turn = self
            .admission
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.is_closed() {
            return Err(AppError::Closing);
        }
        Ok(register())
    }

    pub(crate) fn close(&self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a check that always passes cannot refuse the close"
        )]
        let _ = self.close_if(|| Ok::<(), ()>(()));
    }

    pub(crate) fn close_if<E>(
        &self,
        check: impl FnOnce() -> std::result::Result<(), E>,
    ) -> std::result::Result<(), E> {
        let _turn = self
            .admission
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        check()?;
        self.tracker.close();
        self.closing.cancel();
        Ok(())
    }

    pub(crate) async fn until_closing<T>(
        &self,
        work: impl Future<Output = Result<T>>,
    ) -> Result<T> {
        tokio::select! {
            result = work => result,
            () = self.closing.cancelled() => Err(AppError::Closing),
        }
    }

    fn is_closed(&self) -> bool {
        self.tracker.is_closed()
    }

    pub(crate) fn spawn<F>(&self, work: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        let guard = self.track_in_flight();
        self.tracker.spawn(async move {
            let _guard = guard;
            work.await
        })
    }

    pub(crate) fn spawn_blocking<F, R>(&self, work: F) -> tokio::task::JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        let guard = self.track_in_flight();
        self.tracker.spawn_blocking(move || {
            let _guard = guard;
            work()
        })
    }

    pub(crate) async fn wait(&self) {
        self.tracker.wait().await;
    }

    pub(crate) async fn wait_until_idle(&self) {
        loop {
            let notified = self.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.in_flight.load(Ordering::Acquire) == 0 {
                return;
            }
            notified.await;
        }
    }
}
