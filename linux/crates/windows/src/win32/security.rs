//! The rights of a program. On Windows, one run as administrator is out of reach of LazyPoe2's keys;
//! nothing of the kind stands between two programs here, so all have the same: a normal one's.

use std::ffi::c_void;

use super::foundation::HANDLE;
use super::number;
use crate::core::{Result, done};

number!(PROCESS_ACCESS_RIGHTS(u32), TOKEN_ACCESS_MASK(u32), TOKEN_INFORMATION_CLASS(i32));
pub const PROCESS_QUERY_LIMITED_INFORMATION: PROCESS_ACCESS_RIGHTS = PROCESS_ACCESS_RIGHTS(0x1000);
pub const TOKEN_QUERY: TOKEN_ACCESS_MASK = TOKEN_ACCESS_MASK(8);
pub const TokenIntegrityLevel: TOKEN_INFORMATION_CLASS = TOKEN_INFORMATION_CLASS(25);

/// Stands for any program and its token: nothing is kept open.
const PROGRAM: HANDLE = HANDLE(-1);
/// The one part of the one SID there is: the level of a normal program.
static NORMAL: u32 = 0x2000;
static PARTS: u8 = 1;

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PSID(pub *mut c_void);

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SID_AND_ATTRIBUTES {
    pub Sid: PSID,
    pub Attributes: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TOKEN_MANDATORY_LABEL {
    pub Label: SID_AND_ATTRIBUTES,
}

pub unsafe fn OpenProcess(_: PROCESS_ACCESS_RIGHTS, _inherit: bool, process: u32) -> Result<HANDLE> {
    done(process != 0).map(|()| PROGRAM)
}

pub unsafe fn OpenProcessToken(process: HANDLE, _: TOKEN_ACCESS_MASK, token: *mut HANDLE) -> Result<()> {
    // SAFETY: the caller's pointer, valid or null.
    let (PROGRAM, Some(token)) = (process, unsafe { token.as_mut() }) else { return done(false) };
    *token = PROGRAM;
    Ok(())
}

/// Only the integrity level.
pub unsafe fn GetTokenInformation(
    token: HANDLE,
    what: TOKEN_INFORMATION_CLASS,
    to: Option<*mut c_void>,
    size: u32,
    needed: *mut u32,
) -> Result<()> {
    let label = size_of::<TOKEN_MANDATORY_LABEL>() as u32;
    // SAFETY: the caller's pointer, valid or null.
    if let Some(needed) = unsafe { needed.as_mut() } {
        *needed = label;
    }
    let to = to.filter(|to| !to.is_null() && size >= label && token == PROGRAM && what == TokenIntegrityLevel);
    let Some(to) = to else { return done(false) };
    let sid = PSID((&raw const NORMAL).cast_mut().cast());
    // SAFETY: the caller's buffer, large enough.
    unsafe {
        to.cast::<TOKEN_MANDATORY_LABEL>()
            .write_unaligned(TOKEN_MANDATORY_LABEL { Label: SID_AND_ATTRIBUTES { Sid: sid, Attributes: 0x20 } })
    };
    Ok(())
}

/// To be read only, as on Windows.
pub unsafe fn GetSidSubAuthorityCount(_: PSID) -> *mut u8 {
    (&raw const PARTS).cast_mut()
}

/// The same.
pub unsafe fn GetSidSubAuthority(sid: PSID, _part: u32) -> *mut u32 {
    sid.0.cast()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As upstream asks (win.rs, `integrity`).
    #[test]
    fn a_program_has_the_rights_of_a_normal_one() {
        let mut buffer = [0u64; 16];
        let (mut token, mut size) = (HANDLE::default(), 0);
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, std::process::id()).unwrap();
            OpenProcessToken(process, TOKEN_QUERY, &mut token).unwrap();
            let to = Some(buffer.as_mut_ptr().cast());
            assert!(GetTokenInformation(token, TokenIntegrityLevel, to, 4, &mut size).is_err());
            GetTokenInformation(token, TokenIntegrityLevel, to, size, &mut size).unwrap();
            let sid = (*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
            assert_eq!((*GetSidSubAuthorityCount(sid), *GetSidSubAuthority(sid, 0)), (1, 0x2000));
            assert!(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, 0).is_err());
        }
    }
}
