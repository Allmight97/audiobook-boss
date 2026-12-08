use std::sync::{Arc, Mutex, MutexGuard};

#[cfg(any(target_os = "macos", target_os = "linux"))]
type NativeHold = keepawake::KeepAwake;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
struct NativeHold;

enum Hold {
    Native { _hold: NativeHold },
    Synthetic,
}

type OnHoldError = Arc<dyn Fn(Option<String>) + Send + Sync>;
type HoldAcquirer = Arc<dyn Fn() -> Result<Hold, String> + Send + Sync>;

#[derive(Clone, Default)]
pub struct PowerManager(Arc<Mutex<PowerState>>);

struct PowerState {
    enabled: bool,
    active: usize,
    hold: Option<Hold>,
    hold_error: Option<String>,
    on_hold_error: Option<OnHoldError>,
    acquirer: Option<HoldAcquirer>,
}

impl Default for PowerState {
    fn default() -> Self {
        Self {
            enabled: true,
            active: 0,
            hold: None,
            hold_error: None,
            on_hold_error: None,
            acquirer: None,
        }
    }
}

impl PowerManager {
    pub fn with_acquirer(
        acquirer: impl Fn() -> Result<(), String> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Mutex::new(PowerState {
            acquirer: Some(Arc::new(move || acquirer().map(|()| Hold::Synthetic))),
            ..PowerState::default()
        })))
    }
    pub fn begin(&self) -> ActiveWork {
        let notify = {
            let mut state = self.lock();
            state.active += 1;
            state.reconcile()
        };
        if let Some((callback, error)) = notify {
            callback(error);
        }
        ActiveWork(self.clone())
    }

    pub fn set_enabled(&self, enabled: bool) {
        let notify = {
            let mut state = self.lock();
            state.enabled = enabled;
            state.reconcile()
        };
        if let Some((callback, error)) = notify {
            callback(error);
        }
    }

    pub fn hold_error(&self) -> Option<String> {
        self.lock().hold_error.clone()
    }

    pub fn set_on_hold_error(&self, callback: OnHoldError) {
        self.lock().on_hold_error = Some(callback);
    }

    fn lock(&self) -> MutexGuard<'_, PowerState> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

pub struct ActiveWork(PowerManager);

impl Drop for ActiveWork {
    fn drop(&mut self) {
        let notify = {
            let mut state = self.0.lock();
            state.active -= 1;
            state.reconcile()
        };
        if let Some((callback, error)) = notify {
            callback(error);
        }
    }
}

impl PowerState {
    fn reconcile(&mut self) -> Option<(OnHoldError, Option<String>)> {
        let next_error = if !self.enabled || self.active == 0 {
            if self.hold.take().is_some() {
                log::info!("power idle_sleep_hold=released active_work={}", self.active);
            }
            None
        } else if self.hold.is_none() {
            let acquired = match &self.acquirer {
                Some(acquirer) => acquirer(),
                None => acquire_native_hold().map(|_hold| Hold::Native { _hold }),
            };
            match acquired {
                Ok(hold) => {
                    self.hold = Some(hold);
                    log::info!("power idle_sleep_hold=acquired display_sleep=allowed");
                    None
                }
                Err(error) => {
                    log::warn!(
                        "power idle_sleep_hold=unavailable; active work may be interrupted by idle sleep: {error}"
                    );
                    Some(format!(
                        "Could not keep this computer awake while working: {error}"
                    ))
                }
            }
        } else {
            self.hold_error.clone()
        };
        if next_error != self.hold_error {
            self.hold_error = next_error.clone();
            return self
                .on_hold_error
                .as_ref()
                .map(|callback| (Arc::clone(callback), next_error));
        }
        None
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn acquire_native_hold() -> Result<NativeHold, String> {
    keepawake::Builder::default()
        .idle(true)
        .display(false)
        .sleep(false)
        .reason("AudioBook Boss active work")
        .create()
        .map_err(|error| error.to_string())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn acquire_native_hold() -> Result<NativeHold, String> {
    Err("idle-sleep prevention is supported on macOS and Linux".into())
}

#[cfg(all(test, target_os = "macos"))]
#[path = "power_tests.rs"]
mod tests;
