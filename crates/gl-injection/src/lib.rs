//! DLL injection for Bedrock's mod clients. It only exists on Windows; other
//! systems get the same functions, which find nothing and report that.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use crate::windows::*;

#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
pub use other::*;
