use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

#[derive(Debug, Clone)]
pub struct SpareCores {
    permits: Arc<Semaphore>,
    limit: usize,
}

impl SpareCores {
    pub(crate) fn new(permits: Arc<Semaphore>, limit: usize) -> Self {
        Self { permits, limit }
    }

    pub fn take(&self) -> Option<OwnedSemaphorePermit> {
        Arc::clone(&self.permits).try_acquire_owned().ok()
    }

    pub(crate) fn can_help(&self) -> bool {
        self.limit > 1
    }

    #[cfg(test)]
    pub(crate) fn of(count: usize) -> Self {
        Self::new(Arc::new(Semaphore::new(count)), count + 1)
    }
}
