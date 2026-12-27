//! Small Windows runtime. The macOS command registry is never installed here.
mod clipboard;
mod commands;

use crate::{
    clipboard::monitor::{Monitor, Port},
    db::Database,
    reveal_main_window, toggle_quick_paste_window,
};
use clipboard::Native;
use commands::*;
use std::{
    fs::{File, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    sync::Mutex,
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
    if isolated {
        for config in &mut context.config_mut().app.windows {
            config.create = false;
        }
    }
    let builder = tauri::Builder::default()
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            tauri::WindowEvent::Focused(false) if window.label() == "quick-paste" => {
                let _ = window.hide();
            }
            _ => {}
        })
        .setup(move |app| {
            let (db, lock, hwnd) = if isolated {
                (Database::open(std::path::Path::new(":memory:"))?, None, 0)
            } else {
                let dir = app.path().app_local_data_dir()?;
                crate::media::ensure_private_directory(&dir)?;
                let lock = OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(false)
                    .share_mode(0)
                    .open(dir.join("instance.lock"))?;
                let hwnd = app.get_webview_window("main").ok_or("window")?.hwnd()?.0 as usize;
                (
                    Database::open(&dir.join("clipriva.sqlite3"))?,
                    Some(lock),
                    hwnd,
                )
            };
            let prefs = db.capture_preferences()?;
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
