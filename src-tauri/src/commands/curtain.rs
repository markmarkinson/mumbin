//! The curtain's second half: a window that screenshots, screen sharing,
//! recordings and Windows Recall do not see.
//!
//! Windows does the work (`SetWindowDisplayAffinity`). It is switched on while
//! the window is created (see `lib.rs`): switched on later it is refused on some
//! systems (Windows 11 build 22000 answers "not enough memory" once the webview
//! is in the window), and the window library does not pass that refusal on.
//! Switching it off works at any time. It is no protection against malware, nor
//! against a camera pointed at the screen.

use tauri::WebviewWindow;

use crate::error::{CommandError, CommandResult};

/// Lets captures see the window again, at once.
#[tauri::command]
pub fn screen_protect_off(window: WebviewWindow) -> CommandResult<()> {
    window
        .set_content_protected(false)
        .map_err(|error| CommandError::new("io", error.to_string()))
}
