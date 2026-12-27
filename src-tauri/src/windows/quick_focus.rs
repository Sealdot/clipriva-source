//! WebView2 can miss a blur entirely when Windows declines activation.
//! Keep history hidden until native ownership is confirmed and keep checking
//! for the lifetime of this opening, independent of WebView notifications.
use std::{
    sync::atomic::{AtomicU64, Ordering::SeqCst},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, Window};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, IsChild, IsIconic,
        IsWindowVisible, SetForegroundWindow, GUITHREADINFO,
    },
};

#[derive(Default)]
pub(super) struct Focus(AtomicU64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Opening,
    OpeningGrace,
    Visible,
    TransferGrace,
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Stop,
    Hide,
    Reveal,
    Watch(Phase),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Native {
    Hidden,
    Away,
    Transferring,
    HostFocused,
    Focused,
}

impl Focus {
    fn advance(&self) -> u64 {
        self.0.fetch_add(1, SeqCst).wrapping_add(1)
    }

    fn current(&self, ticket: u64) -> bool {
        self.0.load(SeqCst) == ticket
    }

    fn decide(&self, ticket: u64, phase: Phase, native: Native) -> Action {
        use Phase::*;
        if !self.current(ticket) {
            return Action::Stop;
        }
        match native {
            Native::Hidden => Action::Stop,
            Native::Away => Action::Hide,
            Native::Transferring => match phase {
                Opening => Action::Watch(OpeningGrace),
                Visible => Action::Watch(TransferGrace),
                OpeningGrace | TransferGrace => Action::Hide,
            },
            Native::HostFocused | Native::Focused => match phase {
                Opening | OpeningGrace => Action::Reveal,
                Visible | TransferGrace => Action::Watch(Visible),
            },
        }
    }
}

pub(super) fn ticket(app: &AppHandle) -> u64 {
    app.state::<Focus>().0.load(SeqCst)
}

pub(super) fn hide(window: &Window) {
    window.state::<Focus>().advance();
    if window.hide().is_err() {
        if let Some(popup) = window.get_webview_window("quick-paste") {
            let _ = popup.as_ref().hide();
        }
    }
}

pub(super) fn dismiss(popup: &WebviewWindow, opening: u64) -> super::Result<()> {
    // A delayed restore must not dismiss the next opening.
    let window = popup.as_ref().window();
    popup
        .run_on_main_thread(move || {
            if window.state::<Focus>().current(opening) {
                hide(&window);
            }
        })
        .map_err(|_| "window")
}

// One normal request for a user-invoked window. Do not use a focus fallback
// that simulates Alt, reactivates after denial or attaches input queues.
pub(crate) fn request_foreground(window: &Window) -> bool {
    let Ok(handle) = window.hwnd() else {
        return false;
    };
    let hwnd = handle.0 as HWND;
    // SAFETY: only our own visible top-level window is eligible.
    unsafe {
        IsWindowVisible(hwnd) != 0
            && IsIconic(hwnd) == 0
            && (GetForegroundWindow() == hwnd || SetForegroundWindow(hwnd) != 0)
    }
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
        if gui.hwndActive != hwnd {
            Native::Transferring
        } else if gui.hwndFocus == hwnd {
            Native::HostFocused
        } else if IsChild(hwnd, gui.hwndFocus) != 0 {
            Native::Focused
        } else {
            Native::Transferring
        }
    }
}

pub(super) fn blur(window: &Window) {
    // Dismiss immediately on a confirmed switch. A focus handoff inside
    // the popup is covered by the existing watch without starting another.
    if native(window) == Native::Away {
        hide(window);
    }
}

pub(crate) fn toggle(app: &AppHandle) {
    let Some(popup) = app.get_webview_window("quick-paste") else {
        return;
    };
    let _ = app.run_on_main_thread(move || {
        let window = popup.as_ref().window();
        if !matches!(window.is_visible(), Ok(false)) {
            hide(&window);
            return;
        }
        // The WebView may still hold the previous query. Hide the child
        // before showing its host, including on a rapid second opening.
        let opening = window.state::<Focus>().advance();
        if popup.as_ref().hide().is_err() {
            return;
        }
        crate::fit_quick_paste_to_work_area(&popup);
        if window.is_minimized().unwrap_or(false) && window.unminimize().is_err() {
            hide(&window);
            return;
        }
        if window.show().is_err() || !request_foreground(&window) {
            hide(&window);
            return;
        }
        check(popup, opening, Phase::Opening);
    });
}

fn check(popup: WebviewWindow, opening: u64, phase: Phase) {
    let window = popup.as_ref().window();
    let state = window.state::<Focus>();
    if !state.current(opening) {
        return;
    }
    let next = match state.decide(opening, phase, native(&window)) {
        Action::Stop => return,
        Action::Hide => return hide(&window),
        Action::Reveal => {
            // Only reveal the child of a still visible, active host. A timer
            // never shows or activates a top-level window.
            if popup.as_ref().show().is_err() {
                return hide(&window);
            }
            if !state.current(opening) {
                return;
            }
            // A hidden WebView may miss the host's initial WM_SETFOCUS.
            // Move focus into its child only when our host already owns it.
            if native(&window) == Native::HostFocused && popup.as_ref().set_focus().is_err() {
                return hide(&window);
            }
            if !state.current(opening) {
                return;
            }
            if matches!(native(&window), Native::Away | Native::Hidden)
                || popup.emit("quick-paste-opened", ()).is_err()
            {
                hide(&window);
                return;
            }
            Phase::Visible
        }
        Action::Watch(next) => next,
    };

    // Only one check can be pending. Never accumulate callbacks if the
    // event loop is busy. A hidden popup does not schedule another check.
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(Duration::from_millis(80));
        let _ = window.run_on_main_thread(move || check(popup, opening, next));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    use Native::*;
    use Phase::*;

    #[test]
    fn denied_open_never_reveals_without_a_blur_event() {
        let state = Focus::default();
        let id = state.advance();
        assert_eq!(state.decide(id, Opening, Away), Hide);
        assert_eq!(state.decide(id, Opening, Hidden), Stop);
        assert_eq!(state.decide(id, Opening, Transferring), Watch(OpeningGrace));
        assert_eq!(state.decide(id, OpeningGrace, Transferring), Hide);
        assert_eq!(state.decide(id, OpeningGrace, Away), Hide);
    }

    #[test]
    fn confirmed_focus_reveals_once_and_keeps_the_watch() {
        let state = Focus::default();
        let id = state.advance();
        assert_eq!(state.decide(id, Opening, Focused), Reveal);
        assert_eq!(state.decide(id, Opening, HostFocused), Reveal);
        assert_eq!(state.decide(id, OpeningGrace, Focused), Reveal);
        assert_eq!(state.decide(id, Visible, Focused), Watch(Visible));
        assert_eq!(state.decide(id, Visible, Away), Hide);
    }

    #[test]
    fn internal_focus_handoff_can_settle_without_hiding() {
        let state = Focus::default();
        let id = state.advance();
        assert_eq!(
            state.decide(id, Visible, Transferring),
            Watch(TransferGrace)
        );
        assert_eq!(state.decide(id, TransferGrace, Focused), Watch(Visible));
        assert_eq!(state.decide(id, TransferGrace, Transferring), Hide);
    }

    #[test]
    fn lost_foreground_or_unknown_desktop_dismisses_even_after_got_focus() {
        let state = Focus::default();
        let id = state.advance();
        for phase in [Opening, OpeningGrace, Visible, TransferGrace] {
            assert_eq!(state.decide(id, phase, Away), Hide);
            assert_eq!(state.decide(id, phase, Hidden), Stop);
        }
    }

    #[test]
    fn dismissal_reopen_and_later_blur_invalidate_pending_work() {
        let state = Focus::default();
        let old = state.advance();
        state.advance(); // Escape, explicit close, toggle or successful restore
        assert_eq!(state.decide(old, OpeningGrace, Focused), Stop);
        let new = state.advance();
        assert!(!state.current(old));
        assert_eq!(state.decide(old, Visible, Away), Stop);
        assert_eq!(state.decide(new, Opening, Focused), Reveal);
        assert_eq!(state.decide(new, TransferGrace, Away), Hide);
    }

    #[test]
    fn without_a_second_webview_event_native_focus_still_protects_the_popup() {
        let state = Focus::default();
        let id = state.advance();
        for _ in 0..4 {
            assert_eq!(state.decide(id, Visible, Focused), Watch(Visible));
        }
        assert_eq!(state.decide(id, Visible, Away), Hide);
    }
}
