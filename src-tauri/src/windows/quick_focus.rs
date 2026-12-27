//! On Windows Tauri synthesizes window focus events from WebView2. A lost
//! WebView focus notification alone need not mean the user left the popup.
use std::{
    sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
    time::Duration,
};
use tauri::{AppHandle, Manager, Window};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, IsChild, IsIconic,
        IsWindowVisible, GUITHREADINFO,
    },
};

#[derive(Default)]
pub(super) struct Focus {
    generation: AtomicU64,
    webview_focused: AtomicBool,
}

impl Focus {
    fn invalidate(&self) -> u64 {
        self.generation.fetch_add(1, SeqCst).wrapping_add(1)
    }

    fn decide(&self, ticket: u64, native: Native, settled: bool) -> Action {
        if self.generation.load(SeqCst) != ticket || native == Native::Hidden {
            return Action::Stop;
        }
        if native == Native::Away || (settled && native != Native::Focused) {
            return Action::Hide;
        }
        if settled && self.webview_focused.load(SeqCst) {
            return Action::Stop;
        }
        // Until GotFocus arrives another LostFocus might never be delivered.
        // Keep checking ownership only during this unresolved visible blur.
        Action::Recheck
    }
}

#[derive(PartialEq, Eq, Debug)]
enum Action {
    Stop,
    Hide,
    Recheck,
}

#[derive(PartialEq, Eq, Debug)]
enum Native {
    Hidden,
    Away,
    Transferring,
    Focused,
}

pub(crate) fn invalidate(app: &AppHandle) {
    app.state::<Focus>().invalidate();
}

fn native(window: &Window) -> Native {
    let Ok(handle) = window.hwnd() else {
        return Native::Away;
    };
    let hwnd = handle.0 as HWND;
    // SAFETY: query our own live window and its GUI thread. Never inspect a
    // foreign window's title, process or input. A null foreground fails closed.
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            return Native::Hidden;
        }
        if GetForegroundWindow() != hwnd || IsIconic(hwnd) != 0 {
            return Native::Away;
        }
        let thread = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        let mut gui = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if thread == 0 || GetGUIThreadInfo(thread, &mut gui) == 0 || GetForegroundWindow() != hwnd {
            return Native::Away;
        }
        if gui.hwndActive == hwnd && (gui.hwndFocus == hwnd || IsChild(hwnd, gui.hwndFocus) != 0) {
            Native::Focused
        } else {
            Native::Transferring
        }
    }
}

pub(super) fn changed(window: &Window, focused: bool) {
    let state = window.state::<Focus>();
    state.webview_focused.store(focused, SeqCst);
    if !focused {
        check(window, state.invalidate(), false);
    }
}

// All decisions and hides run on the event loop. A delayed callback never
// shows, activates or refocuses anything. Explicit dismissals bypass the delay.
fn check(window: &Window, ticket: u64, settled: bool) {
    let state = window.state::<Focus>();
    if state.generation.load(SeqCst) != ticket {
        return;
    }
    match state.decide(ticket, native(window), settled) {
        Action::Stop => {}
        Action::Hide => {
            state.invalidate();
            let _ = window.hide();
        }
        Action::Recheck => {
            let window = window.clone();
            tauri::async_runtime::spawn_blocking(move || {
                std::thread::sleep(Duration::from_millis(80));
                let target = window.clone();
                let _ = window.run_on_main_thread(move || check(&target, ticket, true));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    use Native::*;

    #[test]
    fn internal_focus_handoff_can_settle_without_hiding() {
        let state = Focus::default();
        let ticket = state.invalidate();
        assert_eq!(state.decide(ticket, Transferring, false), Recheck);
        state.webview_focused.store(true, SeqCst);
        assert_eq!(state.decide(ticket, Focused, true), Stop);
        assert_eq!(state.decide(ticket, Transferring, true), Hide);
    }

    #[test]
    fn lost_foreground_or_unknown_desktop_dismisses_even_after_got_focus() {
        let state = Focus::default();
        let ticket = state.invalidate();
        state.webview_focused.store(true, SeqCst);
        assert_eq!(state.decide(ticket, Away, false), Hide);
        assert_eq!(state.decide(ticket, Away, true), Hide);
        assert_eq!(state.decide(ticket, Hidden, true), Stop);
    }

    #[test]
    fn dismissal_reopen_and_later_blur_invalidate_pending_work() {
        let state = Focus::default();
        let pending = state.invalidate();
        assert_eq!(state.decide(pending, Focused, false), Recheck);
        state.invalidate();
        assert_eq!(state.decide(pending, Away, true), Stop);
        let reopened = state.invalidate();
        let latest = state.invalidate();
        assert_eq!(state.decide(reopened, Transferring, true), Stop);
        assert_eq!(state.decide(latest, Away, true), Hide);
    }

    #[test]
    fn without_a_second_webview_event_native_focus_still_protects_the_popup() {
        let state = Focus::default();
        let ticket = state.invalidate();
        assert_eq!(state.decide(ticket, Focused, true), Recheck);
        assert_eq!(state.decide(ticket, Away, true), Hide);
    }
}
