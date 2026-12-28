use aes::Aes128;
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{RsaKeyPair, RSA_PKCS1_SHA256};
use cbc::cipher::{block_padding::NoPadding, BlockModeDecrypt, KeyIvInit};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::PrivatePkcs1KeyDer;

use crate::blob::{bytes, bytes_mut, Blob};

pub const OK: i32 = 0;
pub const UNREADABLE: i32 = -1;
pub const KEY_TOO_SHORT: i32 = -2;

pub struct DeviceKey(RsaKeyPair);

fn device_key(pem: &[u8]) -> Result<DeviceKey, i32> {
    let der = PrivatePkcs1KeyDer::from_pem_slice(pem).map_err(|_| UNREADABLE)?;
    RsaKeyPair::from_der(der.secret_pkcs1_der())
        .map(DeviceKey)
        .map_err(|rejected| match rejected.description_() {
            "TooSmall" => KEY_TOO_SHORT,
            _ => UNREADABLE,
        })
}

/// # Safety
/// `pem` must match its length, and `status` must be writable.
#[no_mangle]
pub unsafe extern "C" fn abb_rsa_open(
    pem: *const u8,
    pem_len: usize,
    status: &mut i32,
) -> Option<Box<DeviceKey>> {
    // SAFETY: the caller promises `pem` matches its length.
    match device_key(unsafe { bytes(pem, pem_len) }) {
        Ok(key) => {
            *status = OK;
            Some(Box::new(key))
        }
        Err(code) => {
            *status = code;
            None
        }
    }
}

#[no_mangle]
pub extern "C" fn abb_rsa_bits(key: &DeviceKey) -> u64 {
    key.0.public_modulus_len() as u64 * 8
}

/// # Safety
/// `message` must match its length.
#[no_mangle]
pub unsafe extern "C" fn abb_rsa_sign_sha256(
    key: &DeviceKey,
    message: *const u8,
    message_len: usize,
) -> Option<Box<Blob>> {
    // SAFETY: the caller promises `message` matches its length.
    let message = unsafe { bytes(message, message_len) };
    let mut signature = vec![0; key.0.public_modulus_len()];
    key.0
        .sign(
            &RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            message,
            &mut signature,
        )
        .ok()?;
    Blob::boxed(signature)
}

#[no_mangle]
pub extern "C" fn abb_rsa_free(key: Box<DeviceKey>) {
    drop(key);
}

/// # Safety
/// Each pointer must match its length, and nothing else may use `data`.
#[no_mangle]
pub unsafe extern "C" fn abb_aes128_cbc_decrypt(
    key: *const u8,
    key_len: usize,
    iv: *const u8,
    iv_len: usize,
    data: *mut u8,
    data_len: usize,
) -> i32 {
    // SAFETY: the caller promises each pointer matches its length and `data` is its own.
    let (key, iv, data) = unsafe {
        (
            bytes(key, key_len),
            bytes(iv, iv_len),
            bytes_mut(data, data_len),
        )
    };
    let Ok(cipher) = cbc::Decryptor::<Aes128>::new_from_slices(key, iv) else {
        return UNREADABLE;
    };
    match cipher.decrypt_padded::<NoPadding>(data) {
        Ok(_) => OK,
        Err(_) => UNREADABLE,
    }
}

/// # Safety
/// `out` must point to `len` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn abb_random(out: *mut u8, len: usize) -> i32 {
    // SAFETY: the caller promises `len` writable bytes.
    match aws_lc_rs::rand::fill(unsafe { bytes_mut(out, len) }) {
        Ok(()) => OK,
        Err(_) => UNREADABLE,
    }
}

#[cfg(test)]
#[path = "crypto_tests.rs"]
mod tests;
