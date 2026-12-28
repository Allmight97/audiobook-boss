use zeroize::Zeroizing;

pub struct Blob(Zeroizing<Vec<u8>>);

impl Blob {
    pub(crate) fn boxed(bytes: impl Into<Vec<u8>>) -> Option<Box<Self>> {
        Some(Box::new(Self(Zeroizing::new(bytes.into()))))
    }
}

/// # Safety
/// `data` must point to `len` readable bytes, or `len` must be 0.
pub(crate) unsafe fn bytes<'a>(data: *const u8, len: usize) -> &'a [u8] {
    if len == 0 {
        return &[];
    }
    // SAFETY: the caller promises `len` readable bytes.
    unsafe { std::slice::from_raw_parts(data, len) }
}

/// # Safety
/// `data` must point to `len` writable bytes that nothing else uses, or `len` must be 0.
pub(crate) unsafe fn bytes_mut<'a>(data: *mut u8, len: usize) -> &'a mut [u8] {
    if len == 0 {
        return &mut [];
    }
    // SAFETY: the caller promises `len` writable bytes that nothing else uses.
    unsafe { std::slice::from_raw_parts_mut(data, len) }
}

/// # Safety
/// As [`bytes`].
pub(crate) unsafe fn text<'a>(data: *const u8, len: usize) -> Option<&'a str> {
    // SAFETY: the caller's promise is the one `bytes` needs.
    std::str::from_utf8(unsafe { bytes(data, len) }).ok()
}

#[no_mangle]
pub extern "C" fn abb_blob_len(blob: &Blob) -> usize {
    blob.0.len()
}

/// # Safety
/// `out` must point to `len` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn abb_blob_copy(blob: &Blob, out: *mut u8, len: usize) {
    // SAFETY: the caller promises `len` writable bytes.
    let out = unsafe { bytes_mut(out, len) };
    let n = blob.0.len().min(len);
    out[..n].copy_from_slice(&blob.0[..n]);
}

#[no_mangle]
pub extern "C" fn abb_blob_free(blob: Box<Blob>) {
    drop(blob);
}
