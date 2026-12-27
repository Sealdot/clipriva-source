//! Synthetic data only. These tests never instantiate a native port.
use super::*;
use std::{
    cell::{Cell, RefCell},
    path::Path,
};
use uuid::Uuid;

#[derive(Default)]
struct Fake {
    seq: Cell<u32>,
    value: RefCell<String>,
    owner: Option<String>,
    busy: bool,
    reads: Cell<u32>,
    writes: Cell<u32>,
}
impl Fake {
    fn copy(&self, text: &str) {
        self.seq.set(self.seq.get() + 1);
        self.value.replace(text.to_string());
    }
}
impl Port for Fake {
    fn sequence(&self) -> u32 {
        self.seq.get()
    }
    fn read(&self, denied: &[String]) -> Read {
        self.reads.set(self.reads.get() + 1);
        if self.busy {
            return Read::Busy;
        }
        if let Err(skip) = allowed(self.owner.as_deref(), denied) {
            return skip;
        }
        Read::Text(self.value.borrow().clone())
    }
    fn write(&self, text: &str) -> Result<u32, &'static str> {
        if self.busy {
            return Err("busy");
        }
        self.writes.set(self.writes.get() + 1);
        self.copy(text);
        Ok(self.seq.get())
    }
}

fn tick(m: &mut Monitor, db: &Database, port: &Fake) {
    if let Some(p) = m.begin(port) {
        let read = port.read(&p.exclusions);
        m.finish(db, port, p, read);
    }
}

fn enabled() -> (Database, Monitor, Fake) {
    let db = Database::open(Path::new(":memory:")).unwrap();
    let port = Fake::default();
    port.copy("before");
    let mut m = Monitor::default();
    let prefs = CapturePreferences {
        onboarding_completed: true,
        ..Default::default()
    };
    m.configure(&db.update_capture_preferences(&prefs).unwrap(), &port);
    (db, m, port)
}

#[test]
fn c01_search_restore_once_no_recapture() {
    let (db, mut m, port) = enabled();
    db.clear_unpinned().unwrap();
    for value in ["橙色纸船 07", "蓝色笔记 12"] {
        port.copy(value);
        tick(&mut m, &db, &port);
    }
    use crate::windows::quick_rows_for_test;
    let before = quick_rows_for_test(&db, "");
    assert_eq!(before.as_array().unwrap().len(), 2);
    let matching = quick_rows_for_test(&db, "纸船");
    assert_eq!(matching.as_array().unwrap().len(), 1);
    let row = &matching[0];
    assert!(row["text"] == "橙色纸船 07");
    assert!(crate::clock::parse_utc(row["time"].as_str().unwrap()).is_some());
    assert_eq!(row["uses"], 0);
    let id = row["id"].as_str().unwrap();
    m.restore(&db, &port, id).unwrap();
    assert!(*port.value.borrow() == "橙色纸船 07");
    tick(&mut m, &db, &port);
    assert_eq!((port.reads.get(), port.writes.get()), (2, 1));
    let after = quick_rows_for_test(&db, "纸船");
    assert_eq!(after.as_array().unwrap().len(), 1);
    assert!(after[0]["id"] == id);
    assert_eq!(after[0]["uses"], 1);
    assert_eq!(db.list("", false, 50, 0).unwrap().len(), 2);
}

#[test]
fn c02_consent_pause_resume_and_discard_in_flight() {
    let (db, mut m, port) = enabled();
    let mut prefs = CapturePreferences::default();
    m.configure(&prefs, &port);
    port.copy("before consent");
    tick(&mut m, &db, &port);
    prefs.onboarding_completed = true;
    m.configure(&prefs, &port);
    tick(&mut m, &db, &port);
    assert_eq!(port.reads.get(), 0);
    port.copy("pending");
    let ticket = m.begin(&port).unwrap();
    let pending = port.read(&[]);
    prefs.capture_paused = true;
    m.configure(&prefs, &port);
    m.finish(&db, &port, ticket, pending);
    port.copy("不要记录这段虚构文字 508");
    tick(&mut m, &db, &port);
    prefs.capture_paused = false;
    m.configure(&prefs, &port);
    tick(&mut m, &db, &port);
    assert!(db.list("", false, 50, 0).unwrap().is_empty());
    assert_eq!(port.reads.get(), 1);
    port.copy("after");
    tick(&mut m, &db, &port);
    assert_eq!(db.list("", false, 50, 0).unwrap().len(), 1);
}

#[test]
fn c03_sensitive_never_reaches_history_search_events_or_export() {
    let (db, mut m, port) = enabled();
    let marker = concat!("password=", "TEST_ONLY_", "123456");
    port.copy(marker);
    tick(&mut m, &db, &port);
    assert!(db.list("", false, 50, 0).unwrap().is_empty());
    assert!(db
        .quick_paste_search("TEST_ONLY", false, 20, 0)
        .unwrap()
        .is_empty());
    let events = db.recent_capture_status_events().unwrap();
    assert_eq!(events.len(), 1);
    assert!(!serde_json::to_string(&events).unwrap().contains(marker));
    assert!(
        !serde_json::to_string(&db.export_local_diagnostics().unwrap())
            .unwrap()
            .contains(marker)
    );
}

#[test]
fn c04_exclusions_fail_closed_and_do_not_store_process_names() {
    let (db, mut m, mut port) = enabled();
    let mut prefs = db.capture_preferences().unwrap();
    prefs.denied_apps.push("examplevault".into());
    m.configure(&db.update_capture_preferences(&prefs).unwrap(), &port);
    for source in [Some("ExampleVault".to_owned()), None] {
        port.owner = source;
        port.copy("不应保存的合成样本 419");
        tick(&mut m, &db, &port);
    }
    assert_eq!(m.notice, "unknown");
    assert!(db.list("", false, 50, 0).unwrap().is_empty());
    port.owner = Some("ExampleEditor".to_owned());
    port.copy("ok");
    tick(&mut m, &db, &port);
    assert!(db.list("", false, 50, 0).unwrap()[0].source_app.is_none());
}

#[test]
fn c05_contended_read_retries_and_identical_values_deduplicate() {
    let (db, mut m, mut port) = enabled();
    let sample = "冲突后再试 📎";
    port.busy = true;
    port.copy(sample);
    tick(&mut m, &db, &port);
    assert_eq!(m.notice, "busy");
    assert!(db.list("", false, 50, 0).unwrap().is_empty());
    port.busy = false;
    tick(&mut m, &db, &port);
    port.copy(sample);
    for _ in 0..4 {
        tick(&mut m, &db, &port);
    }
    assert_eq!(db.list("", false, 50, 0).unwrap().len(), 1);
    assert_eq!(port.reads.get(), 3);
}

#[test]
fn c06_restart_in_unicode_path_recycle_restore_clear_and_purge() {
    let root = std::env::temp_dir().join(format!("虚构 测试 {}", Uuid::new_v4()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("测试 数据.sqlite3");
    let port = Fake::default();
    port.copy("baseline");
    let mut m = Monitor::default();
    {
        let db = Database::open(&path).unwrap();
        let prefs = CapturePreferences {
            onboarding_completed: true,
            ..Default::default()
        };
        m.configure(&db.update_capture_preferences(&prefs).unwrap(), &port);
        for value in ["test one", "test two"] {
            port.copy(value);
            tick(&mut m, &db, &port);
        }
        db.delete(&db.list("one", false, 50, 0).unwrap()[0].id)
            .unwrap();
    }
    {
        let db = Database::open(&path).unwrap();
        m.configure(&db.capture_preferences().unwrap(), &port);
        tick(&mut m, &db, &port);
        assert_eq!(port.reads.get(), 2);
        assert!(db
            .quick_paste_search("one", false, 20, 0)
            .unwrap()
            .is_empty());
        assert_eq!(db.list("", false, 50, 0).unwrap().len(), 1);
        let id = db.recycle_bin_items(5).unwrap()[0].item.id.clone();
        assert!(m.restore(&db, &port, &id).is_err());
        db.restore_from_recycle_bin(&id).unwrap();
        db.clear_unpinned().unwrap();
        assert_eq!(db.recycle_bin_items(5).unwrap().len(), 2);
        db.permanently_delete_recycled_items(&[id]).unwrap();
        assert_eq!(db.empty_recycle_bin().unwrap(), 1);
    }
    {
        let db = Database::open(&path).unwrap();
        assert!(db
            .quick_paste_search("test", false, 20, 0)
            .unwrap()
            .is_empty());
        assert!(db.list("", false, 50, 0).unwrap().is_empty());
        assert!(db.recycle_bin_items(5).unwrap().is_empty());
    }
    std::fs::remove_dir_all(root).unwrap();
}
