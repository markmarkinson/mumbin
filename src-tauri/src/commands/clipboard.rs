//! The clipboard, for "Paste" in the context menu of the editor.

/// Text on the clipboard, `None` when there is none (or on a system without clipboard support).
#[tauri::command]
pub fn clipboard_text() -> Option<String> {
    #[cfg(windows)]
    {
        clipboard_win::get_clipboard_string().ok()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// The formatted text on the clipboard (the fragment of "HTML Format"), if there is one.
#[tauri::command]
pub fn clipboard_html() -> Option<String> {
    #[cfg(windows)]
    {
        use clipboard_win::{formats, get_clipboard};
        get_clipboard::<String, _>(formats::Html::new()?).ok()
    }
    #[cfg(not(windows))]
    {
        None
    }
}
