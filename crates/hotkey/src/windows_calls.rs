//! The calls into Windows.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS,
    KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, RegisterHotKey, SendInput, UnregisterHotKey, VIRTUAL_KEY, VK_CONTROL, VK_INSERT,
    VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, MB_ICONASTERISK, MB_ICONWARNING,
    MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT,
};

use crate::Shortcut;

/// Any number: the shortcut belongs to the thread, not to a window.
const ID: i32 = 1;
/// How long the keys of the shortcut may stay pressed before the copy is given up.
const RELEASE: Duration = Duration::from_millis(1500);

/// The shortcut stays registered as long as this lives.
pub struct Registration {
    thread: u32,
    worker: Option<thread::JoinHandle<()>>,
}

impl Drop for Registration {
    fn drop(&mut self) {
        // SAFETY: posting a message to a thread id passes no pointers.
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Registers `shortcut` for the whole system. `pressed` is called on a thread of its
/// own each time. Fails when another program holds the combination.
pub fn register(
    shortcut: Shortcut,
    pressed: impl Fn() + Send + 'static,
) -> Result<Registration, String> {
    let (ready, answer) = mpsc::channel();
    let worker = thread::spawn(move || {
        let mut modifiers = MOD_NOREPEAT;
        for (wanted, flag) in [
            (shortcut.ctrl, MOD_CONTROL),
            (shortcut.alt, MOD_ALT),
            (shortcut.shift, MOD_SHIFT),
        ] {
            if wanted {
                modifiers = HOT_KEY_MODIFIERS(modifiers.0 | flag.0);
            }
        }
        let mut message = MSG::default();
        // SAFETY: `message` is a valid place for a message; the first call only makes sure
        // this thread has a queue before its id is handed out.
        let registered = unsafe {
            let _ = PeekMessageW(&raw mut message, None, 0, 0, PM_NOREMOVE);
            RegisterHotKey(None, ID, modifiers, u32::from(shortcut.key))
        };
        // SAFETY: reads the id of the running thread.
        let id = unsafe { GetCurrentThreadId() };
        let failed = registered.is_err();
        let _ = ready.send(registered.map(|()| id).map_err(|error| error.to_string()));
        if failed {
            return;
        }
        // SAFETY: `message` stays valid for every call; the loop ends with WM_QUIT (0) or an error.
        while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
            if message.message == WM_HOTKEY {
                pressed();
            }
        }
        // SAFETY: the same thread that registered the shortcut gives it back.
        let _ = unsafe { UnregisterHotKey(None, ID) };
    });
    match answer.recv() {
        Ok(Ok(thread)) => Ok(Registration {
            thread,
            worker: Some(worker),
        }),
        Ok(Err(error)) => {
            let _ = worker.join();
            Err(error)
        }
        Err(error) => Err(error.to_string()),
    }
}

fn down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: asks for the state of one key.
    unsafe { GetAsyncKeyState(i32::from(key.0)) }.cast_unsigned() & 0x8000 != 0
}

fn stroke(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Asks the program in front to copy what is marked, with Ctrl+Insert: unlike Ctrl+C
/// it never stops a program in a terminal. Waits until the keys of the shortcut are
/// released first. False when they stay pressed or Windows refuses (for example because
/// the window in front runs as administrator).
pub fn copy_selection(shortcut: Shortcut) -> bool {
    let held = [
        VK_CONTROL,
        VK_MENU,
        VK_SHIFT,
        VK_LWIN,
        VK_RWIN,
        VIRTUAL_KEY(shortcut.key),
    ];
    let start = Instant::now();
    while held.iter().any(|&key| down(key)) {
        if start.elapsed() > RELEASE {
            return false;
        }
        thread::sleep(Duration::from_millis(15));
    }
    let keys = [
        stroke(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
        stroke(VK_INSERT, KEYEVENTF_EXTENDEDKEY),
        stroke(
            VK_INSERT,
            KEYBD_EVENT_FLAGS(KEYEVENTF_EXTENDEDKEY.0 | KEYEVENTF_KEYUP.0),
        ),
        stroke(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    let size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
    // SAFETY: `keys` is a valid array and `size` is the size of one of its entries.
    let sent = unsafe { SendInput(&keys, size) };
    sent as usize == keys.len()
}

/// Whether the window in front belongs to this program.
pub fn own_window_in_front() -> bool {
    let mut process = 0_u32;
    // SAFETY: `process` receives the id; a window handle that is gone yields 0.
    unsafe {
        let window = GetForegroundWindow();
        GetWindowThreadProcessId(window, Some(&raw mut process));
        process == GetCurrentProcessId()
    }
}

/// The two answers the person hears.
#[derive(Debug, Clone, Copy)]
pub enum Sound {
    Taken,
    Nothing,
}

pub fn sound(kind: Sound) {
    let which = match kind {
        Sound::Taken => MB_ICONASTERISK,
        Sound::Nothing => MB_ICONWARNING,
    };
    // SAFETY: plays one of the sounds of Windows.
    let _ = unsafe { MessageBeep(which) };
}
