//! One system-wide shortcut and the copy it stands for. Windows is reached through
//! functions that Rust only allows as `unsafe`; this crate holds exactly that and
//! the rules about which shortcuts are allowed, so the rest of the program stays
//! free of it (E-049). Nothing is watched: Windows tells us when the registered
//! combination is pressed, and nothing else.

mod shortcut;
#[cfg(windows)]
mod windows_calls;

pub use shortcut::{Refusal, Shortcut};
#[cfg(windows)]
pub use windows_calls::{
    Registration, Sound, copy_selection, own_window_in_front, register, sound,
};
