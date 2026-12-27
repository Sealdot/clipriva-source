use super::{refresh, refresh_menu, Result, Runtime};
use crate::{clipboard::policy::DEFAULT_QUICK_PASTE_SHORTCUT, models::ClipboardItem};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

#[derive(Default)]
pub(super) struct Keys {
    pub available: bool,
    registered: Option<String>,
}

impl Keys {
    pub fn bind(
        &mut self,
        key: &str,
        register: impl FnOnce(&str) -> bool,
    ) -> Result<Option<String>> {
        if !matches!(
            key,
            DEFAULT_QUICK_PASTE_SHORTCUT
                | "Ctrl+Shift+V"
                | "Ctrl+Shift+J"
                | "Ctrl+Alt+Q"
                | "Ctrl+Alt+Space"
        ) {
            return Err("invalid");
        }
        if self.registered.as_deref() == Some(key) {
            return Ok(None);
        }
        if !self.available || !register(key) {
            return Err("conflict");
        }
        Ok(self.registered.replace(key.to_owned()))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Status {
    enabled: bool,
    paused: bool,
    denied: Vec<String>,
    shortcut: String,
    conflict: bool,
    notice: &'static str,
}

// State<Runtime> as a command argument would reject early IPC before the
// handler could wait. Never retry a real preferences or SQLite error.
async fn runtime(app: &AppHandle) -> Result<State<'_, Runtime>> {
    if let Some(state) = app.try_state() {
        return Ok(state);
    }
    app.state::<super::Startup>().wait().await;
    app.try_state().ok_or("startup")
}

#[tauri::command]
pub(super) async fn win_state(app: AppHandle) -> Result<Status> {
    let state = runtime(&app).await?;
    let prefs = state.db.capture_preferences().map_err(|_| "database")?;
    let conflict = !state.isolated && state.keys.lock().map_err(|_| "busy")?.registered.is_none();
    let notice = state.capture.lock().map_err(|_| "busy")?.notice;
    Ok(Status {
        enabled: prefs.onboarding_completed,
        paused: prefs.capture_paused,
        denied: prefs.denied_apps,
        shortcut: prefs.quick_paste_shortcut,
        conflict,
        notice,
    })
}

#[derive(Serialize)]
pub(super) struct Row {
    id: String,
    text: String,
    time: String,
    uses: u32,
}

impl From<ClipboardItem> for Row {
    fn from(value: ClipboardItem) -> Self {
        Self {
            id: value.id,
            text: value.content.chars().take(8192).collect(),
            time: value.created_at,
            uses: value.copy_count,
        }
    }
}

#[tauri::command]
pub(super) async fn win_search(
    app: AppHandle,
    view: String,
    query: String,
    offset: u32,
) -> Result<Vec<Row>> {
    let state = runtime(&app).await?;
    search_rows(&state.db, &view, &query, offset)
}

pub(super) fn search_rows(
    db: &crate::db::Database,
    view: &str,
    query: &str,
    offset: u32,
) -> Result<Vec<Row>> {
    if query.len() > 2048 {
        return Err("invalid");
    }
    match view {
        "history" => db
            .list(query, false, 50, offset)
            .map(|v| v.into_iter().map(Row::from).collect()),
        "quick" => db
            .quick_paste_search(query, false, 20, offset)
            .map(|v| v.into_iter().map(|r| r.item.into()).collect()),
        "bin" => db
            .recycle_bin_items(500)
            .map(|v| v.into_iter().map(|r| r.item.into()).collect()),
        _ => return Err("invalid"),
    }
    .map_err(|_| "database")
}

#[tauri::command]
pub(super) fn win_control(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Runtime>,
    action: String,
) -> Result<()> {
    match action.as_str() {
        "ready" if state.isolated => {
            window
                .set_title(&format!("ClipRiva ready {}", window.label()))
                .map_err(|_| "window")?;
        }
        "ready" => {}
        "hide" if window.label() == "quick-paste" => {
            super::quick_focus::dismiss(&window, super::quick_focus::ticket(&app))?;
        }
        "hide" => window.hide().map_err(|_| "window")?,
        "quick" if !state.isolated => crate::toggle_quick_paste_window(&app),
        "main" if !state.isolated => crate::reveal_main_window(&app),
        "quit" => app.exit(0),
        _ => return Err("invalid"),
    }
    Ok(())
}

pub(super) fn change_capture(state: &Runtime, action: &str) -> Result<()> {
    if state.isolated {
        return Err("isolated");
    }
    let mut monitor = state.capture.lock().map_err(|_| "busy")?;
    let mut prefs = state.db.capture_preferences().map_err(|_| "database")?;
    match action {
        "enable" => {
            prefs.onboarding_completed = true;
            prefs.capture_paused = false;
        }
        "toggle" if prefs.onboarding_completed => prefs.capture_paused = !prefs.capture_paused,
        _ => return Err("invalid"),
    }
    prefs.pause_reason = None;
    let saved = state
        .db
        .update_capture_preferences(&prefs)
        .map_err(|_| "database")?;
    monitor.configure(&saved, &state.port);
    Ok(())
}

#[tauri::command]
pub(super) async fn win_capture(
    app: AppHandle,
    state: State<'_, Runtime>,
    action: String,
) -> Result<()> {
    change_capture(&state, &action)?;
    refresh_menu(&app);
    Ok(())
}

fn names(input: Vec<String>) -> Result<Vec<String>> {
    if input.len() > 64 {
        return Err("invalid");
    }
    let mut out = Vec::new();
    for name in input {
        let lower = name.trim().to_lowercase();
        let value = lower.strip_suffix(".exe").unwrap_or(&lower);
        if value.is_empty()
            || value.len() > 256
            || value.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
            || value.chars().any(char::is_control)
        {
            return Err("invalid");
        }
        if !out.iter().any(|v| v == value) {
            out.push(value.to_string());
        }
    }
    Ok(out)
}

#[tauri::command]
pub(super) async fn win_exclude(
    app: AppHandle,
    state: State<'_, Runtime>,
    denied: Vec<String>,
) -> Result<()> {
    if state.isolated {
        return Err("isolated");
    }
    {
        let mut monitor = state.capture.lock().map_err(|_| "busy")?;
        let mut prefs = state.db.capture_preferences().map_err(|_| "database")?;
        prefs.denied_apps = names(denied)?;
        let saved = state
            .db
            .update_capture_preferences(&prefs)
            .map_err(|_| "database")?;
        monitor.configure(&saved, &state.port);
    }
    refresh(&app);
    Ok(())
}

#[tauri::command]
pub(super) async fn win_shortcut(
    app: AppHandle,
    state: State<'_, Runtime>,
    shortcut: String,
) -> Result<()> {
    if state.isolated {
        return Err("isolated");
    }
    {
        let mut keys = state.keys.lock().map_err(|_| "busy")?;
        let previous = keys.registered.clone();
        if previous.as_ref() == Some(&shortcut) {
            return Ok(());
        }
        if !keys.available {
            return Err("conflict");
        }
        let manager = app.global_shortcut();
        keys.bind(&shortcut, |key| manager.register(key).is_ok())?;
        let saved = (|| {
            let _guard = state.capture.lock().map_err(|_| "busy")?;
            let mut prefs = state.db.capture_preferences().map_err(|_| "database")?;
            prefs.quick_paste_shortcut = shortcut.clone();
            state
                .db
                .update_capture_preferences(&prefs)
                .map_err(|_| "database")
        })();
        if let Err(err) = saved {
            let _ = manager.unregister(shortcut.as_str());
            keys.registered = previous;
            return Err(err);
        }
        if let Some(old) = previous {
            let _ = manager.unregister(old.as_str());
        }
    }
    refresh(&app);
    Ok(())
}

#[tauri::command]
pub(super) async fn win_copy(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, Runtime>,
    id: String,
) -> Result<()> {
    if state.isolated {
        return Err("isolated");
    }
    let opening = super::quick_focus::ticket(&app);
    state
        .capture
        .lock()
        .map_err(|_| "busy")?
        .restore(&state.db, &state.port, &id)?;
    if window.label() == "quick-paste" {
        let _ = super::quick_focus::dismiss(&window, opening);
    }
    refresh(&app);
    Ok(())
}

#[tauri::command]
pub(super) async fn win_cleanup(
    app: AppHandle,
    state: State<'_, Runtime>,
    action: String,
    id: String,
) -> Result<()> {
    {
        let _guard = state.capture.lock().map_err(|_| "busy")?;
        match action.as_str() {
            "trash" => state.db.delete(&id),
            "undo" => state.db.restore_from_recycle_bin(&id).map(|_| ()),
            "delete" => state
                .db
                .permanently_delete_recycled_items(&[id])
                .map(|_| ()),
            "clear" => state.db.clear_unpinned(),
            "empty" => state.db.empty_recycle_bin().map(|_| ()),
            _ => return Err("invalid"),
        }
        .map_err(|_| "database")?;
    }
    refresh(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c04_only_accept_process_names() {
        assert!(names(vec!["ExampleVault.EXE".into()]).unwrap() == ["examplevault"]);
        assert!(names(vec!["dir/app.exe".into()]).is_err());
    }

    #[test]
    fn c07_registration_conflict_is_nonfatal_and_rebind_preserves_the_old_key() {
        let mut keys = Keys {
            available: true,
            registered: None,
        };
        assert!(matches!(
            keys.bind(DEFAULT_QUICK_PASTE_SHORTCUT, |_| false),
            Err("conflict")
        ));
        assert!(keys.registered.is_none());
        assert!(keys.bind("Ctrl+Shift+J", |_| true).is_ok());
        assert!(keys.bind("Ctrl+Alt+Q", |_| false).is_err());
        assert!(keys.registered.as_deref() == Some("Ctrl+Shift+J"));
    }
}
