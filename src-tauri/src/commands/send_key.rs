//! The system-wide shortcut that sends marked text to the open notebook.

use std::sync::Mutex;

use mumbin_hotkey::{Refusal, Shortcut};
use tauri::{AppHandle, Builder, Manager, State, UserAttentionType, Wry};

use crate::e2e;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, locked};

/// The registered shortcut, if one is wanted.
#[derive(Default)]
pub struct SendKey(Mutex<Option<Registered>>);

#[cfg(windows)]
type Registered = mumbin_hotkey::Registration;
#[cfg(not(windows))]
type Registered = ();

/// The place where the program keeps the registered shortcut.
pub fn attach(builder: Builder<Wry>) -> Builder<Wry> {
    builder.manage(SendKey::default())
}

/// Registers `shortcut` (like "Ctrl+M") instead of the one before; `None` gives it up.
#[tauri::command(async)]
pub fn send_key_set(
    app: AppHandle,
    key: State<'_, SendKey>,
    shortcut: Option<String>,
) -> CommandResult<()> {
    let mut held = locked(&key.0);
    // The old one goes first: it may be the same combination.
    *held = None;
    let Some(text) = shortcut else {
        return Ok(());
    };
    let shortcut = Shortcut::parse(&text).map_err(|refusal| {
        let code = match refusal {
            Refusal::Form => "shortcut-form",
            Refusal::Common => "shortcut-common",
            Refusal::Character => "shortcut-character",
        };
        CommandError::new(code, text.clone())
    })?;
    if !e2e::without_shortcut() {
        *held = Some(register(app, shortcut)?);
    }
    Ok(())
}

#[cfg(windows)]
fn register(app: AppHandle, shortcut: Shortcut) -> CommandResult<Registered> {
    mumbin_hotkey::register(shortcut, move || pressed(&app, shortcut))
        .map_err(|error| CommandError::new("shortcut-taken", error))
}

#[cfg(not(windows))]
fn register(_app: AppHandle, _shortcut: Shortcut) -> CommandResult<Registered> {
    Err(CommandError::new("shortcut-taken", "no support"))
}

/// The shortcut was pressed: the marked text of the program in front is copied and
/// handed to the window, and the person hears whether there was any.
#[cfg(windows)]
fn pressed(app: &AppHandle, shortcut: Shortcut) {
    use mumbin_hotkey::{Sound, copy_selection, own_window_in_front, sound};

    if own_window_in_front() {
        return;
    }
    let collector = app.state::<AppState>().read().collector.clone();
    if collector.grab(|| copy_selection(shortcut)) {
        sound(Sound::Taken);
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.request_user_attention(Some(UserAttentionType::Informational));
        }
    } else {
        sound(Sound::Nothing);
    }
}
