use super::JobRegistry;
use crate::execution::SpareCores;
use std::sync::Arc;

impl JobRegistry {
    pub fn spare_cores(&self) -> SpareCores {
        let permits = Arc::clone(&self.admission().semaphore);
        SpareCores::new(permits, self.max_concurrent())
    }
}

pub(super) fn fast_cores() -> usize {
    performance_cores().unwrap_or_else(|| {
        std::thread::available_parallelism().map_or(1, |threads| threads.get() / 2)
    })
}

#[cfg(target_os = "macos")]
#[expect(
    unsafe_code,
    reason = "macOS reports how many cores are fast only through this C call"
)]
fn performance_cores() -> Option<usize> {
    let mut count: libc::c_int = 0;
    let mut size = std::mem::size_of_val(&count);
    // SAFETY: the name is NUL-terminated, and `size` states the room in `count`.
    let code = unsafe {
        libc::sysctlbyname(
            c"hw.perflevel0.physicalcpu".as_ptr(),
            (&raw mut count).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (code == 0)
        .then(|| usize::try_from(count).ok())
        .flatten()
        .filter(|count| *count > 0)
}

#[cfg(not(target_os = "macos"))]
fn performance_cores() -> Option<usize> {
    None
}
