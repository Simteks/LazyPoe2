//! Stand-in for Microsoft's `windows` crate on Linux: only what LazyPoe2 uses, under the same names
//! and paths, so upstream's sources compile here unchanged. Each call is done by `lazypoe2-platform`
//! (X11 or KDE Plasma Wayland); a few have no meaning on Linux and do nothing.
//!
//! When a new upstream version doesn't compile here, it uses a call that isn't in this crate yet:
//! the compiler names it. Add it with the signature of the real crate (docs.rs/windows), the
//! meaning upstream relies on, and a test if it isn't obvious.

#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals, clippy::upper_case_acronyms)]
#![allow(clippy::missing_safety_doc, clippy::too_many_arguments)]

pub mod core;
#[doc(hidden)]
pub mod future;
mod ocr;
mod win32;

pub mod Win32 {
    pub mod Foundation {
        pub use crate::win32::foundation::*;
    }
    pub mod Graphics {
        pub mod Gdi {
            pub use crate::win32::gdi::*;
        }
    }
    pub mod Security {
        pub use crate::win32::security::{
            GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, PSID, SID_AND_ATTRIBUTES,
            TOKEN_ACCESS_MASK, TOKEN_INFORMATION_CLASS, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel,
        };
        pub mod Cryptography {
            pub use crate::win32::cryptography::*;
        }
    }
    pub mod System {
        pub mod DataExchange {
            pub use crate::win32::system::GetClipboardSequenceNumber;
        }
        pub mod Diagnostics {
            pub mod ToolHelp {
                pub use crate::win32::process::*;
            }
        }
        pub mod Registry {
            pub use crate::win32::registry::*;
        }
        pub mod SystemInformation {
            pub use crate::win32::system::GetLocalTime;
        }
        pub mod Threading {
            pub use crate::win32::security::{
                OpenProcess, OpenProcessToken, PROCESS_ACCESS_RIGHTS, PROCESS_QUERY_LIMITED_INFORMATION,
            };
        }
    }
    pub mod UI {
        pub mod Input {
            pub mod KeyboardAndMouse {
                pub use crate::win32::keyboard::*;
            }
        }
        pub mod WindowsAndMessaging {
            pub use crate::win32::hooks::*;
            pub use crate::win32::windows::*;
        }
    }
}

pub mod Globalization {
    pub use crate::ocr::Language;
}
pub mod Graphics {
    pub mod Imaging {
        pub use crate::ocr::{BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapPixelFormat, SoftwareBitmap};
    }
}
pub mod Media {
    pub mod Ocr {
        pub use crate::ocr::{OcrEngine, OcrLine, OcrResult, OcrWord};
    }
}
pub mod Storage {
    pub mod Streams {
        pub use crate::ocr::{Buffer, DataReader, DataWriter, InMemoryRandomAccessStream};
    }
}
