//! A secret on the clipboard for a moment only. Windows is asked to keep it out
//! of the clipboard history, the cloud clipboard and clipboard monitors; it is
//! taken off again after a while and when the program ends, unless something else
//! has been copied in the meantime. Other programs can read the clipboard while
//! the secret is on it, and may ignore the request.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::error::{CommandError, CommandResult};
use crate::state::locked;

/// The sequence number of the clipboard while it holds our secret.
#[derive(Default, Clone)]
pub struct SecretClipboard {
    ours: Arc<Mutex<Option<u32>>>,
}

#[cfg(windows)]
mod system {
    use clipboard_win::{Clipboard, options, raw};

    const ATTEMPTS: usize = 10;

    /// Replaces the clipboard by `text` and returns its new sequence number.
    pub fn put(text: &str) -> Result<u32, String> {
        let open = Clipboard::new_attempts(ATTEMPTS).map_err(|error| error.to_string())?;
        raw::empty().map_err(|error| error.to_string())?;
        // The wishes first: without them the secret is not put there at all.
        for (name, value) in [
            ("ExcludeClipboardContentFromMonitorProcessing", 0_u32),
            ("CanIncludeInClipboardHistory", 0),
            ("CanUploadToCloudClipboard", 0),
        ] {
            let format = raw::register_format(name).ok_or("no clipboard format")?;
            raw::set_without_clear(format.get(), &value.to_le_bytes())
                .map_err(|error| error.to_string())?;
        }
        raw::set_string_with(text, options::NoClear).map_err(|error| error.to_string())?;
        drop(open);
        raw::seq_num()
            .map(std::num::NonZeroU32::get)
            .ok_or_else(|| "no access to the clipboard".to_owned())
    }

    pub fn clear_if(sequence: u32) {
        if raw::seq_num().map(std::num::NonZeroU32::get) != Some(sequence) {
            return;
        }
        if let Ok(_open) = Clipboard::new_attempts(ATTEMPTS) {
            let _ = raw::empty();
        }
    }
}

#[cfg(not(windows))]
mod system {
    pub fn put(_text: &str) -> Result<u32, String> {
        Err("no clipboard support".to_owned())
    }

    pub fn clear_if(_sequence: u32) {}
}

impl SecretClipboard {
    /// Copies `secret` and takes it off again after `seconds`.
    pub fn put(&self, secret: &str, seconds: u64) -> CommandResult<()> {
        let sequence =
            system::put(secret).map_err(|error| CommandError::new("clipboard", error))?;
        *locked(&self.ours) = Some(sequence);
        let ours = Arc::clone(&self.ours);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(seconds));
            // A later copy has its own timer.
            let mut held = locked(&ours);
            if *held == Some(sequence) {
                system::clear_if(sequence);
                *held = None;
            }
        });
        Ok(())
    }

    /// Takes our secret off the clipboard now, if it is still there.
    pub fn clear(&self) {
        if let Some(sequence) = locked(&self.ours).take() {
            system::clear_if(sequence);
        }
    }
}
