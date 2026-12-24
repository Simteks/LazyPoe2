//! Errors, booleans and strings.

use std::fmt;

/// What went wrong, in words.
#[derive(Clone, Debug)]
pub struct Error(String);

impl Error {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// The outcome of a call that says nothing of why it failed.
pub(crate) fn done(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(Error::new("not possible here")) }
}

#[must_use]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BOOL(pub i32);

impl BOOL {
    pub fn as_bool(self) -> bool {
        self.0 != 0
    }
    pub fn ok(self) -> Result<()> {
        done(self.as_bool())
    }
}

impl From<bool> for BOOL {
    fn from(value: bool) -> Self {
        Self(value as i32)
    }
}

/// A string written in the source, with `w!`.
#[derive(Clone, Copy, Debug)]
pub struct PCWSTR(pub &'static str);

#[macro_export]
macro_rules! w {
    ($text:literal) => {
        $crate::core::PCWSTR($text)
    };
}
pub use w;

#[derive(Clone, Debug, Default)]
pub struct HSTRING(String);

impl HSTRING {
    pub fn to_string_lossy(&self) -> String {
        self.0.clone()
    }
}

impl From<&str> for HSTRING {
    fn from(text: &str) -> Self {
        Self(text.into())
    }
}

impl PartialEq<str> for HSTRING {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for HSTRING {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

/// Any of the string types, as a parameter.
pub trait Text {
    fn text(&self) -> &str;
}

impl Text for PCWSTR {
    fn text(&self) -> &str {
        self.0
    }
}

impl Text for &HSTRING {
    fn text(&self) -> &str {
        &self.0
    }
}

/// A COM object seen as another of its interfaces: here, as itself.
pub trait Interface: Sized {
    fn cast<T: From<Self>>(&self) -> Result<T>
    where
        Self: Clone,
    {
        Ok(self.clone().into())
    }
}
