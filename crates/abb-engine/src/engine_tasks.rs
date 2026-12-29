use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use crate::{AppError, Result};
use tokio_util::task::TaskTracker;

#[derive(Clone, Default)]
pub(crate) struct EngineTasks {
    tracker: TaskTracker,
    admission: Arc<Mutex<()>>,
    closing: tokio_util::sync::CancellationToken,
}

impl EngineTasks {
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

    pub(crate) fn is_closed(&self) -> bool {
        self.tracker.is_closed()
    }

    pub(crate) fn spawn<F>(&self, work: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.tracker.spawn(work)
    }

    pub(crate) fn spawn_blocking<F, R>(&self, work: F) -> tokio::task::JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        self.tracker.spawn_blocking(work)
    }

    pub(crate) async fn wait(&self) {
        self.tracker.wait().await;
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(crate) async fn wait_until_idle(&self) {
        while !self.tracker.is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
    }
}
