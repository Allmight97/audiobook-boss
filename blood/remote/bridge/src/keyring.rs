use std::sync::{Arc, OnceLock};

use keyring_core::api::CredentialStoreApi;
use keyring_core::{CredentialPersistence, Entry, Error};
use zeroize::Zeroizing;

use crate::blob::{text, Blob};

pub const DONE: i32 = 0;
pub const ABSENT: i32 = 1;
pub const UNAVAILABLE: i32 = -1;
pub const NO_ACCESS: i32 = -2;
pub const FAILED: i32 = -3;

type Failure = (i32, String);
type Store = Arc<dyn CredentialStoreApi + Send + Sync>;

fn unavailable(error: Error) -> Failure {
    (UNAVAILABLE, error.to_string())
}

fn failed(error: Error) -> Failure {
    (FAILED, error.to_string())
}

#[cfg(target_os = "macos")]
fn open_store() -> Result<Store, Failure> {
    let store = apple_native_keyring_store::keychain::Store::new().map_err(unavailable)?;
    Ok(store)
}

#[cfg(target_os = "linux")]
fn open_store() -> Result<Store, Failure> {
    if let Ok(store) = zbus_secret_service_keyring_store::Store::new() {
        return Ok(store);
    }
    let store = linux_keyutils_keyring_store::Store::new().map_err(unavailable)?;
    Ok(store)
}

fn store() -> Result<&'static Store, Failure> {
    static STORE: OnceLock<Store> = OnceLock::new();
    if let Some(store) = STORE.get() {
        return Ok(store);
    }
    let opened = open_store()?;
    Ok(STORE.get_or_init(|| opened))
}

fn entry(service: &str, key: &str) -> Result<Entry, Failure> {
    store()?
        .build(service, key, None)
        .map_err(|error| (NO_ACCESS, error.to_string()))
}

fn delete_entry(entry: &Entry) -> Result<(), Failure> {
    match entry.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(error) => Err(failed(error)),
    }
}

fn get(service: &str, key: &str) -> Result<Option<Zeroizing<String>>, Failure> {
    match entry(service, key)?.get_password() {
        Ok(value) => Ok(Some(Zeroizing::new(value))),
        Err(Error::NoEntry) => Ok(None),
        Err(Error::BadEncoding(value)) => {
            drop(Zeroizing::new(value));
            Err(failed(Error::BadEncoding(Vec::new())))
        }
        Err(error) => Err(failed(error)),
    }
}

fn set(service: &str, key: &str, value: &str) -> Result<(), Failure> {
    entry(service, key)?.set_password(value).map_err(failed)
}

fn delete(service: &str, key: &str) -> Result<(), Failure> {
    delete_entry(&entry(service, key)?)?;
    #[cfg(target_os = "linux")]
    if let Ok(left) =
        linux_keyutils_keyring_store::Store::new().and_then(|store| store.build(service, key, None))
    {
        delete_entry(&left)?;
    }
    Ok(())
}

fn refused((code, reason): Failure, status: &mut i32) -> Option<Box<Blob>> {
    *status = code;
    Blob::boxed(reason)
}

fn not_text() -> Failure {
    (NO_ACCESS, "the name is not text".to_string())
}

/// # Safety
/// Each pointer must match its length, and `status` must be writable.
#[no_mangle]
pub unsafe extern "C" fn abb_secret_get(
    service: *const u8,
    service_len: usize,
    key: *const u8,
    key_len: usize,
    status: &mut i32,
) -> Option<Box<Blob>> {
    // SAFETY: the caller promises each pointer matches its length.
    let (service, key) = unsafe { (text(service, service_len), text(key, key_len)) };
    let found = service
        .zip(key)
        .ok_or_else(not_text)
        .and_then(|(service, key)| get(service, key));
    match found {
        Ok(Some(value)) => {
            *status = DONE;
            Blob::boxed(value.as_bytes())
        }
        Ok(None) => {
            *status = ABSENT;
            None
        }
        Err(failure) => refused(failure, status),
    }
}

/// # Safety
/// Each pointer must match its length, and `status` must be writable.
#[no_mangle]
pub unsafe extern "C" fn abb_secret_set(
    service: *const u8,
    service_len: usize,
    key: *const u8,
    key_len: usize,
    value: *const u8,
    value_len: usize,
    status: &mut i32,
) -> Option<Box<Blob>> {
    // SAFETY: the caller promises each pointer matches its length.
    let (service, key, value) = unsafe {
        (
            text(service, service_len),
            text(key, key_len),
            text(value, value_len),
        )
    };
    let written = service
        .zip(key)
        .zip(value)
        .ok_or_else(not_text)
        .and_then(|((service, key), value)| set(service, key, value));
    match written {
        Ok(()) => {
            *status = DONE;
            None
        }
        Err(failure) => refused(failure, status),
    }
}

/// # Safety
/// Each pointer must match its length, and `status` must be writable.
#[no_mangle]
pub unsafe extern "C" fn abb_secret_delete(
    service: *const u8,
    service_len: usize,
    key: *const u8,
    key_len: usize,
    status: &mut i32,
) -> Option<Box<Blob>> {
    // SAFETY: the caller promises each pointer matches its length.
    let (service, key) = unsafe { (text(service, service_len), text(key, key_len)) };
    let deleted = service
        .zip(key)
        .ok_or_else(not_text)
        .and_then(|(service, key)| delete(service, key));
    match deleted {
        Ok(()) => {
            *status = DONE;
            None
        }
        Err(failure) => refused(failure, status),
    }
}

#[no_mangle]
pub extern "C" fn abb_secrets_survive_restart() -> i32 {
    store()
        .is_ok_and(|store| matches!(store.persistence(), CredentialPersistence::UntilDelete))
        .into()
}
