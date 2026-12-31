pub mod cryptography;
pub mod foundation;
pub mod gdi;
pub mod hooks;
pub mod keyboard;
pub mod process;
pub mod registry;
pub mod security;
pub mod system;
pub mod windows;

/// A set of flags, or another number with a type of its own.
macro_rules! number {
    ($($name:ident($type:ty)),+ $(,)?) => {$(
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct $name(pub $type);
        impl std::ops::BitOr for $name {
            type Output = Self;
            fn bitor(self, other: Self) -> Self {
                Self(self.0 | other.0)
            }
        }
    )+};
}
pub(crate) use number;
