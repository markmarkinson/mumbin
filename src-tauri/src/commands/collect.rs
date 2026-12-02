//! Collecting copied text for the notebook (see `crate::collect`).

use tauri::{State, WebviewWindow};

use crate::collect::Collected;
use crate::e2e;
use crate::state::AppState;

/// Switches watching for double copies on or off.
#[tauri::command]
pub fn collect_set(window: WebviewWindow, state: State<'_, AppState>, on: bool) {
    // The tests copy while their window may have the focus.
    let anywhere = e2e::enabled();
    state.read().collector.set(on, move || {
        !anywhere && window.is_focused().unwrap_or(false)
    });
}

/// The texts collected since the last call.
#[tauri::command(async)]
pub fn collect_take(state: State<'_, AppState>) -> Vec<Collected> {
    state.read().collector.take()
}
