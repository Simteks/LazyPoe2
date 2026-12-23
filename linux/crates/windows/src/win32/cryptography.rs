//! DPAPI: a secret encrypted for this user (see `lazypoe2_platform::secret`).

use std::ffi::c_void;

use lazypoe2_platform::secret;

use crate::core::{PCWSTR, Result, done};

#[derive(Clone, Copy, Debug)]
pub struct CRYPT_INTEGER_BLOB {
    pub cbData: u32,
    pub pbData: *mut u8,
}

impl Default for CRYPT_INTEGER_BLOB {
    fn default() -> Self {
        Self { cbData: 0, pbData: std::ptr::null_mut() }
    }
}

pub const CRYPTPROTECT_UI_FORBIDDEN: u32 = 1;

/// Passes `input` through `change`, into memory the caller frees with LocalFree.
unsafe fn convert(
    input: *const CRYPT_INTEGER_BLOB,
    output: *mut CRYPT_INTEGER_BLOB,
    change: fn(&[u8]) -> Option<Vec<u8>>,
) -> Result<()> {
    // SAFETY: the caller's pointers, valid or null; the blob's own pointer is valid for its length.
    unsafe {
        let (Some(input), Some(output)) = (input.as_ref(), output.as_mut()) else { return done(false) };
        if input.pbData.is_null() {
            return done(false);
        }
        let Some(bytes) = change(std::slice::from_raw_parts(input.pbData, input.cbData as usize)) else {
            return done(false);
        };
        let memory = libc::malloc(bytes.len().max(1)) as *mut u8;
        if memory.is_null() {
            return done(false);
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), memory, bytes.len());
        *output = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: memory };
    }
    Ok(())
}

pub unsafe fn CryptProtectData(
    input: *const CRYPT_INTEGER_BLOB,
    _description: Option<PCWSTR>,
    _entropy: Option<*const CRYPT_INTEGER_BLOB>,
    _reserved: Option<*const c_void>,
    _prompt: Option<*const c_void>,
    _flags: u32,
    output: *mut CRYPT_INTEGER_BLOB,
) -> Result<()> {
    // SAFETY: as this function's own.
    unsafe { convert(input, output, secret::encrypt) }
}

pub unsafe fn CryptUnprotectData(
    input: *const CRYPT_INTEGER_BLOB,
    _description: Option<*mut PCWSTR>,
    _entropy: Option<*const CRYPT_INTEGER_BLOB>,
    _reserved: Option<*const c_void>,
    _prompt: Option<*const c_void>,
    _flags: u32,
    output: *mut CRYPT_INTEGER_BLOB,
) -> Result<()> {
    // SAFETY: as this function's own.
    unsafe { convert(input, output, secret::decrypt) }
}
