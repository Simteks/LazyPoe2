use std::ffi::c_void;

use crate::core::Result;

/// A window: one of the numbers of `lazypoe2_platform::windows`, not an address.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HWND(pub *mut c_void);

impl Default for HWND {
    fn default() -> Self {
        Self(std::ptr::null_mut())
    }
}

impl HWND {
    pub(crate) fn id(self) -> isize {
        self.0 as isize
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HANDLE(pub(crate) isize);

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WPARAM(pub usize);
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LPARAM(pub isize);
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LRESULT(pub isize);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct COLORREF(pub u32);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<lazypoe2_platform::Bounds> for RECT {
    fn from(b: lazypoe2_platform::Bounds) -> Self {
        Self { left: b.left, top: b.top, right: b.right, bottom: b.bottom }
    }
}

/// 0 is success.
#[must_use]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WIN32_ERROR(pub u32);

impl WIN32_ERROR {
    pub fn is_ok(self) -> bool {
        self.0 == 0
    }
    pub fn is_err(self) -> bool {
        self.0 != 0
    }
}

pub unsafe fn CloseHandle(handle: HANDLE) -> Result<()> {
    super::process::close(handle);
    Ok(())
}

/// Memory a call gave to the caller (here, by malloc).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HLOCAL(pub *mut c_void);

/// Nothing left to free, the one outcome here, is a null handle.
pub unsafe fn LocalFree(memory: Option<HLOCAL>) -> HLOCAL {
    if let Some(memory) = memory {
        // SAFETY: from a call of this crate that says so, freed once.
        unsafe { libc::free(memory.0) };
    }
    HLOCAL(std::ptr::null_mut())
}
