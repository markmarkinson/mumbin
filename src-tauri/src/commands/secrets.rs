//! Wrapped secrets: sealing a few words for the middle of a page, showing them,
//! and putting them on the clipboard without the page ever seeing them.

use mumbin_core::NotebookError;
use mumbin_core::crypto::{CryptoError, Vault};
use tauri::State;

use crate::e2e;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, Operation};

/// How long a copied secret stays on the clipboard: five minutes, or until the program
/// ends. The tests do not wait that long.
fn clipboard_seconds() -> u64 {
    if e2e::enabled() { 3 } else { 5 * 60 }
}

fn open_vault(state: &Operation<'_>) -> CommandResult<std::sync::Arc<Vault>> {
    state
        .vault()
        .ok_or_else(|| CommandError::new("locked", "the vault is locked"))
}

fn core(error: CryptoError) -> CommandError {
    NotebookError::from(error).into()
}

/// Seals one line of text and returns it as it stands in a page.
#[tauri::command(async)]
pub fn secret_wrap(state: State<'_, AppState>, text: String) -> CommandResult<String> {
    let state = state.read();
    open_vault(&state)?.wrap_secret(&text).map_err(core)
}

/// The text of a wrapped secret, to show it or to put it back into the page.
#[tauri::command(async)]
pub fn secret_open(state: State<'_, AppState>, payload: String) -> CommandResult<String> {
    let state = state.read();
    let secret = open_vault(&state)?.unwrap_secret(&payload).map_err(core)?;
    Ok(secret.to_string())
}

/// Puts a wrapped secret on the clipboard, kept out of the Windows clipboard history, and
/// takes it off again after a moment. Returns the number of seconds until then.
#[tauri::command(async)]
pub fn secret_copy(state: State<'_, AppState>, payload: String) -> CommandResult<u64> {
    let state = state.read();
    let secret = open_vault(&state)?.unwrap_secret(&payload).map_err(core)?;
    let seconds = clipboard_seconds();
    state.secret_clipboard.put(&secret, seconds)?;
    Ok(seconds)
}

/// Puts a password the window made itself (for a package) on the clipboard the same way.
#[tauri::command(async)]
pub fn secret_copy_text(state: State<'_, AppState>, text: String) -> CommandResult<u64> {
    let seconds = clipboard_seconds();
    state.read().secret_clipboard.put(&text, seconds)?;
    Ok(seconds)
}
