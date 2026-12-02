//! Collecting: the same text copied twice within a moment is meant for the notebook.
//!
//! While the person has switched this on, a thread watches the clipboard's
//! sequence number (no hook, nothing installed). Only the text of such a double
//! copy is taken; every other copy is looked at and forgotten. The same queue
//! takes what the person sends with the shortcut (`Collector::grab`). Content
//! marked as not to be monitored (password managers, private browser windows,
//! our own wrapped secrets) is left alone, with one exception for the shortcut
//! (`may_take`). Copies made in this window are never taken.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::state::locked;

/// One text on its way into the notebook, with its formatted form if the program gave one.
#[derive(Debug, Clone, Serialize)]
pub struct Collected {
    pub text: String,
    pub html: Option<String>,
}

const POLL: Duration = Duration::from_millis(60);
/// One copy can change the clipboard several times; it counts once it has been quiet this long.
const SETTLED: Duration = Duration::from_millis(90);
/// Two copies closer than this are one program writing twice, not a person.
const SOONEST: Duration = Duration::from_millis(150);
const LATEST: Duration = Duration::from_millis(1200);
/// Longer texts are not collected.
const MAX_TEXT: usize = 100_000;
/// Longer formatted text is left out; the plain text is taken.
const MAX_HTML: usize = 1_000_000;
/// How long a program may take to copy what the shortcut asked for.
const ANSWER: Duration = Duration::from_millis(900);
/// Texts waiting for the window at most.
const MAX_WAITING: usize = 50;

/// Tells two equal copies in a row from everything else.
#[derive(Default)]
struct Detector {
    first: Option<(Instant, String)>,
}

impl Detector {
    /// A copy made at `at`; the text when it is the second of two equal copies.
    fn copied(&mut self, at: Instant, text: String) -> Option<String> {
        if let Some((then, earlier)) = &self.first
            && *earlier == text
        {
            let gap = at.saturating_duration_since(*then);
            if gap < SOONEST {
                return None;
            }
            if gap <= LATEST {
                self.first = None;
                return Some(text);
            }
        }
        self.first = Some((at, text));
        None
    }
}

#[derive(Default, Clone)]
pub struct Collector {
    /// Counts the switches: a watching thread ends when it is no longer the newest.
    round: Arc<AtomicU64>,
    waiting: Arc<Mutex<Vec<Collected>>>,
    /// Until then changes of the clipboard are our own doing (the shortcut copies).
    own_until: Arc<Mutex<Option<Instant>>>,
}

#[cfg(windows)]
mod system {
    use clipboard_win::{Clipboard, raw};

    pub fn sequence() -> Option<u32> {
        raw::seq_num().map(std::num::NonZeroU32::get)
    }

    /// The formatted text on the clipboard; call only after `text` said yes.
    pub fn html() -> Option<String> {
        let format = clipboard_win::formats::Html::new()?;
        clipboard_win::get_clipboard::<String, _>(format).ok()
    }

    /// The text on the clipboard, if it may be read (see `may_take`); `asked` says
    /// that the person sent it with the shortcut.
    pub fn text(asked: bool) -> Option<String> {
        let _open = Clipboard::new_attempts(5).ok()?;
        let hidden = raw::register_format("ExcludeClipboardContentFromMonitorProcessing")?;
        let marked = raw::is_format_avail(hidden.get());
        let formatted = clipboard_win::formats::Html::new()
            .is_some_and(|html| raw::is_format_avail(html.code()));
        if !super::may_take(marked, formatted, asked) {
            return None;
        }
        let mut bytes = Vec::new();
        raw::get_string(&mut bytes).ok()?;
        String::from_utf8(bytes).ok()
    }
}

#[cfg(not(windows))]
mod system {
    pub fn sequence() -> Option<u32> {
        None
    }

    pub fn html() -> Option<String> {
        None
    }

    pub fn text(_asked: bool) -> Option<String> {
        None
    }
}

/// Whether copied content may be read. Programs mark what monitors should leave alone,
/// password managers as well as private browser windows. Marked content is read only
/// when the person sends it with the shortcut and it is formatted like a web page, as a
/// selection in a private window is; password managers copy plain text.
fn may_take(marked: bool, formatted: bool, asked: bool) -> bool {
    !marked || (asked && formatted)
}

/// What is on the clipboard now, if it is text worth taking.
fn current(asked: bool) -> Option<Collected> {
    let text =
        system::text(asked).filter(|text| !text.trim().is_empty() && text.len() <= MAX_TEXT)?;
    let html = system::html().filter(|html| html.len() <= MAX_HTML);
    Some(Collected { text, html })
}

impl Collector {
    /// Starts or ends watching. `ignore` says whether a copy is to be left alone
    /// right now (it was made in this window).
    pub fn set(&self, on: bool, ignore: impl Fn() -> bool + Send + 'static) {
        let round = self.round.fetch_add(1, Ordering::SeqCst) + 1;
        if !on {
            return;
        }
        let (newest, shared) = (Arc::clone(&self.round), self.clone());
        std::thread::spawn(move || {
            let mut detector = Detector::default();
            let mut seen = system::sequence();
            let mut changed: Option<Instant> = None;
            while newest.load(Ordering::SeqCst) == round {
                std::thread::sleep(POLL);
                let now = system::sequence();
                if now != seen {
                    seen = now;
                    changed = Some(Instant::now());
                    continue;
                }
                let Some(at) = changed.filter(|at| at.elapsed() >= SETTLED) else {
                    continue;
                };
                changed = None;
                let ours = locked(&shared.own_until).is_some_and(|until| at < until);
                if ours || ignore() {
                    continue;
                }
                let Some(item) = current(false) else {
                    continue;
                };
                if detector.copied(at, item.text.clone()).is_some() {
                    shared.add(item);
                }
            }
        });
    }

    fn add(&self, item: Collected) {
        let mut waiting = locked(&self.waiting);
        if waiting.len() < MAX_WAITING {
            waiting.push(item);
        }
    }

    /// Takes what `copy` puts on the clipboard: `copy` asks the program in front to
    /// copy and says whether it could ask. True when a text arrived.
    pub fn grab(&self, copy: impl FnOnce() -> bool) -> bool {
        // The watcher for double copies leaves this copy alone.
        *locked(&self.own_until) = Some(Instant::now() + ANSWER + Duration::from_secs(1));
        let before = system::sequence();
        if !copy() {
            return false;
        }
        let start = Instant::now();
        while system::sequence() == before {
            if start.elapsed() > ANSWER {
                return false;
            }
            std::thread::sleep(POLL);
        }
        std::thread::sleep(SETTLED);
        let Some(item) = current(true) else {
            return false;
        };
        self.add(item);
        true
    }

    /// The texts collected since the last call.
    pub fn take(&self) -> Vec<Collected> {
        std::mem::take(&mut *locked(&self.waiting))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marked_content_is_read_only_when_sent_by_the_person_and_formatted() {
        assert!(may_take(false, false, false) && may_take(false, false, true));
        assert!(
            may_take(true, true, true),
            "a selection in a private window"
        );
        assert!(!may_take(true, false, true), "a copied password stays");
        assert!(!may_take(true, true, false) && !may_take(true, false, false));
    }

    #[test]
    fn only_the_same_text_twice_within_a_moment_is_collected() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut detector = Detector::default();
        assert_eq!(detector.copied(at(0), "a".into()), None);
        assert_eq!(detector.copied(at(400), "a".into()), Some("a".into()));
        assert_eq!(
            detector.copied(at(700), "a".into()),
            None,
            "a third copy starts anew"
        );
        assert_eq!(
            detector.copied(at(750), "a".into()),
            None,
            "too soon: one program writing twice"
        );
        assert_eq!(detector.copied(at(1000), "a".into()), Some("a".into()));
        assert_eq!(detector.copied(at(2000), "b".into()), None);
        assert_eq!(detector.copied(at(2300), "c".into()), None, "another text");
        assert_eq!(detector.copied(at(4000), "c".into()), None, "too late");
        assert_eq!(detector.copied(at(4300), "c".into()), Some("c".into()));
    }
}
