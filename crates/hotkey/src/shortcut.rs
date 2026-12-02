//! A shortcut as the settings write it ("Ctrl+M") and which ones are allowed.

/// Why a combination cannot be the shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Not a combination of Ctrl or Alt with a letter, digit or function key.
    Form,
    /// Almost every program needs it: copy, paste, undo, save, close.
    Common,
    /// With `AltGr` this writes a character on common keyboards.
    Character,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The virtual key code of Windows.
    pub key: u16,
}

const F1: u16 = 0x70;

impl Shortcut {
    pub fn parse(text: &str) -> Result<Self, Refusal> {
        let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let name = parts
            .pop()
            .filter(|name| !name.is_empty())
            .ok_or(Refusal::Form)?;
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" if !ctrl => ctrl = true,
                "alt" if !alt => alt = true,
                "shift" if !shift => shift = true,
                _ => return Err(Refusal::Form),
            }
        }
        let upper = name.to_ascii_uppercase();
        let function = upper
            .strip_prefix('F')
            .and_then(|number| number.parse::<u16>().ok())
            .filter(|number| (1..=12).contains(number));
        let key = match (function, upper.as_bytes()) {
            (Some(number), _) => F1 + number - 1,
            (None, [letter]) if letter.is_ascii_uppercase() || letter.is_ascii_digit() => {
                u16::from(*letter)
            }
            _ => return Err(Refusal::Form),
        };
        // Without Ctrl or Alt the key would be taken away from typing.
        if !ctrl && !alt {
            return Err(Refusal::Form);
        }
        let is = |letters: &str| function.is_none() && letters.contains(&upper);
        let close = alt && !ctrl && function == Some(4);
        if (ctrl && !alt && !shift && is("ACSVXYZ")) || close {
            return Err(Refusal::Common);
        }
        // AltGr is Ctrl+Alt: @ € µ { [ ] } and friends.
        if ctrl && alt && !shift && is("QEM0123456789") {
            return Err(Refusal::Character);
        }
        Ok(Self {
            ctrl,
            alt,
            shift,
            key,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_shortcuts_are_read() {
        let m = Shortcut::parse("Ctrl+M").unwrap();
        assert_eq!((m.ctrl, m.alt, m.shift, m.key), (true, false, false, 0x4D));
        assert_eq!(Shortcut::parse("ctrl+shift+F9").unwrap().key, 0x78);
        assert_eq!(Shortcut::parse("Alt+7").unwrap().key, 0x37);
    }

    #[test]
    fn keys_needed_for_typing_and_the_clipboard_are_refused() {
        for text in [
            "",
            "M",
            "Shift+M",
            "Ctrl+",
            "Ctrl+Space",
            "Ctrl+Ctrl+M",
            "Win+M",
            "Ctrl+F13",
            "Ctrl+Ä",
        ] {
            assert_eq!(Shortcut::parse(text), Err(Refusal::Form), "{text}");
        }
        for text in [
            "Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+A", "Ctrl+Z", "Ctrl+S", "Alt+F4",
        ] {
            assert_eq!(Shortcut::parse(text), Err(Refusal::Common), "{text}");
        }
        for text in ["Ctrl+Alt+M", "Ctrl+Alt+Q", "Ctrl+Alt+E", "Ctrl+Alt+7"] {
            assert_eq!(Shortcut::parse(text), Err(Refusal::Character), "{text}");
        }
        assert!(Shortcut::parse("Ctrl+Shift+C").is_ok() && Shortcut::parse("Ctrl+Alt+K").is_ok());
    }
}
