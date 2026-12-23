//! The part of `clipboard-win` LazyPoe2 uses. Linux has no clipboard lock: the guard is only there
//! for upstream's code to hold.

#[derive(Debug)]
pub struct ErrorCode;

pub struct Clipboard(());

impl Clipboard {
    pub fn new_attempts(_attempts: usize) -> Result<Self, ErrorCode> {
        Ok(Self(()))
    }
}

pub mod raw {
    use super::ErrorCode;
    use lazypoe2_platform::clipboard;

    /// Adds the clipboard's text to `out`; its length.
    pub fn get_string(out: &mut Vec<u8>) -> Result<usize, ErrorCode> {
        let text = clipboard::text().map_err(|_| ErrorCode)?;
        out.extend_from_slice(text.as_bytes());
        Ok(text.len())
    }

    pub fn set_string(text: &str) -> Result<(), ErrorCode> {
        clipboard::set_text(text).map_err(|_| ErrorCode)
    }
}
