//! An operation upstream waits for: here, already done.

use crate::core::{Interface, Result};

#[derive(Clone)]
pub struct IAsyncOperation<T>(Result<T>);

impl<T> IAsyncOperation<T> {
    pub(crate) fn done(result: Result<T>) -> Self {
        Self(result)
    }

    pub fn join(self) -> Result<T> {
        self.0
    }
}

impl<T> Interface for IAsyncOperation<T> {}
