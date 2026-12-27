//! Small Windows runtime. The macOS command registry is never installed here.
mod clipboard;
mod commands;
mod instance;
pub(crate) mod quick_focus;

use crate::{
    clipboard::monitor::{Monitor, Port},
    db::Database,
    reveal_main_window, toggle_quick_paste_window,
};
use clipboard::Native;
use commands::*;
use instance::Launch;
use std::{
    fs::File,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, Wry,
};
use tauri_plugin_global_shortcut::{Builder, GlobalShortcutExt, ShortcutState};

type Result<T> = std::result::Result<T, &'static str>;

// Tauri creates configured WebViews before calling setup. A page can request
// state and rows while setup still needs the main HWND and shortcut manager.
// Queue these reads asynchronously without blocking the window thread.
struct Startup(Arc<tauri::async_runtime::Mutex<()>>);

impl Startup {
    fn pending() -> (Self, impl FnOnce()) {
        let gate = Arc::new(tauri::async_runtime::Mutex::new(()));
        let guard = gate.clone().try_lock_owned().expect("fresh gate");
        (Self(gate), move || drop(guard))
    }

    async fn wait(&self) {
        drop(self.0.lock().await);
    }
}

struct Runtime {
    db: Database,
    capture: Mutex<Monitor>,
    port: Native,
    isolated: bool,
    keys: Mutex<Keys>,
    _lock: Option<File>,
}

// Exercise the production command's query and serialized row shape without
// constructing an AppHandle or accessing the native clipboard in unit tests.
#[cfg(test)]
pub(crate) fn quick_rows_for_test(db: &Database, query: &str) -> serde_json::Value {
    serde_json::to_value(search_rows(db, "quick", query, 0).unwrap()).unwrap()
}

struct PauseItem(MenuItem<Wry>);

fn refresh(app: &AppHandle) {
    let _ = app.emit("history-changed", ());
}

fn refresh_menu(app: &AppHandle) {
    if let Some(item) = app.try_state::<PauseItem>() {
        if let Ok(prefs) = app.state::<Runtime>().db.capture_preferences() {
            let _ = item.0.set_enabled(prefs.onboarding_completed);
            let _ = item.0.set_text(if prefs.capture_paused {
                "恢复采集"
            } else {
                "暂停采集"
            });
        }
    }
    refresh(app);
}

fn tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id, name| MenuItem::with_id(app, id, name, true, None::<&str>);
    let open = item("open", "打开历史")?;
    let quick = item("quick", "快速搜索")?;
    let pause = item("pause", "暂停采集")?;
    let quit = item("quit", "退出 ClipRiva")?;
    let menu = Menu::with_items(app, &[&open, &quick, &pause, &quit])?;
    let mut tray = TrayIconBuilder::with_id("clipriva")
        .tooltip("ClipRiva · 本地剪贴板")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => reveal_main_window(app),
            "quick" => toggle_quick_paste_window(app),
            "pause" => {
                let app = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if change_capture(&app.state(), "toggle").is_err() {
                        reveal_main_window(&app);
                    }
                    refresh_menu(&app);
                });
            }
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        tray = tray.icon(icon);
    }
    app.manage(tray.build(app)?);
    app.manage(PauseItem(pause));
    refresh_menu(app);
    Ok(())
}

fn poll(app: AppHandle) {
    let state = app.state::<Runtime>();
    loop {
        thread::sleep(Duration::from_millis(380));
        let Ok(mut monitor) = state.capture.lock() else {
            return;
        };
        let Some(probe) = monitor.begin(&state.port) else {
            continue;
        };
        drop(monitor);
        // Delayed clipboard rendering must never hold up pause, search or the UI.
        let read = state.port.read(&probe.exclusions);
        let Ok(mut monitor) = state.capture.lock() else {
            return;
        };
        let changed = monitor.finish(&state.db, &state.port, probe, read);
        drop(monitor);
        if changed {
            refresh(&app);
        }
    }
}

pub fn run() {
    let isolated =
        std::env::var_os("CLIPRIVA_ISOLATED_SMOKE").as_deref() == Some(std::ffi::OsStr::new("1"));
    let mut context = tauri::generate_context!();
    let (database, lock) = match instance::claim(isolated, || {
        // Match Tauri's Windows app_local_data_dir exactly. Never silently
        // open a different profile if the packaged directory policy changes.
        let config = context.config();
        if config.app.app_directories_override.is_some() {
            return None;
        }
        dirs::data_local_dir().map(|base| base.join(&config.identifier))
    }) {
        Ok(Launch::Duplicate) => return,
        Ok(Launch::Primary { database, lock }) => (database, Some(lock)),
        Ok(Launch::Isolated) => (":memory:".into(), None),
        Err(_) => std::process::exit(1),
    };
    // Tauri treats a setup-hook error as a panic. Fail quietly here without
    // exposing a profile path, and never turn a database error into success.
    let Ok(db) = Database::open(&database) else {
        std::process::exit(1)
    };
    let Ok(prefs) = db.capture_preferences() else {
        std::process::exit(1)
    };
    if isolated {
        for config in &mut context.config_mut().app.windows {
            config.create = false;
        }
    }
    let (startup, ready) = Startup::pending();
    let builder = tauri::Builder::default()
        .manage(startup)
        .manage(quick_focus::Focus::default())
        .on_window_event(move |window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                if window.label() == "quick-paste" {
                    quick_focus::hide(window);
                } else {
                    let _ = window.hide();
                }
            }
            tauri::WindowEvent::Focused(false) if !isolated && window.label() == "quick-paste" => {
                quick_focus::blur(window);
            }
            _ => {}
        })
        .setup(move |app| {
            let hwnd = if isolated {
                0
            } else {
                app.get_webview_window("main").ok_or("window")?.hwnd()?.0 as usize
            };
            let port = Native(hwnd);
            let mut capture = Monitor::default();
            let mut keys = Keys::default();
            if !isolated {
                capture.configure(&prefs, &port);
                let plugin = Builder::new()
                    .with_handler(|app, _, event| {
                        if event.state == ShortcutState::Pressed {
                            toggle_quick_paste_window(app);
                        }
                    })
                    .build();
                keys.available = app.handle().plugin(plugin).is_ok();
                let _ = keys.bind(&prefs.quick_paste_shortcut, |key| {
                    app.global_shortcut().register(key).is_ok()
                });
            }
            app.manage(Runtime {
                db,
                capture: Mutex::new(capture),
                port,
                isolated,
                keys: Mutex::new(keys),
                _lock: lock,
            });
            ready();
            if isolated {
                // Never let Tauri default to the real WebView2 profile in this mode.
                let data =
                    std::env::temp_dir().join(format!("clipriva-smoke-{}", uuid::Uuid::new_v4()));
                for config in &app.config().app.windows {
                    tauri::WebviewWindowBuilder::from_config(app, config)?
                        .data_directory(data.clone())
                        .build()?;
                }
            } else {
                tray(app.handle())?;
                let handle = app.handle().clone();
                thread::spawn(move || poll(handle));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            win_state,
            win_search,
            win_control,
            win_capture,
            win_exclude,
            win_shortcut,
            win_copy,
            win_cleanup
        ]);
    // Do not print database paths, clipboard values, queries or native errors.
    if builder.run(context).is_err() {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod startup_tests {
    use super::Startup;
    use std::{
        future::Future,
        pin::pin,
        task::{Context, Waker},
    };

    #[test]
    fn both_windows_wait_for_each_new_runtime() {
        let mut cx = Context::from_waker(Waker::noop());
        for _ in 0..2 {
            let (startup, ready) = Startup::pending();
            // State and search from each WebView before setup, then a late read.
            let mut early = std::array::from_fn::<_, 4, _>(|_| Box::pin(startup.wait()));
            for request in &mut early {
                assert!(request.as_mut().poll(&mut cx).is_pending());
            }
            ready();
            for request in &mut early {
                assert!(request.as_mut().poll(&mut cx).is_ready());
            }
            assert!(pin!(startup.wait()).poll(&mut cx).is_ready());
        }
    }
}
