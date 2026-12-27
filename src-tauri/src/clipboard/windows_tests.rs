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
    format_present: Cell<bool>,
    format_error: bool,
    checks: Cell<u32>,
    change_on_open: Cell<Option<u32>>,
    change_after_sequence: Cell<Option<u32>>,
    opt_out: bool,
    payloads: Cell<u32>,
    reads: Cell<u32>,
    writes: Cell<u32>,
}
impl Fake {
    fn copy(&self, text: &str) {
        self.format_present.set(true);
        self.seq.set(self.seq.get() + 1);
        self.value.replace(text.to_string());
    }
}
impl Port for Fake {
    type Guard = ();

    fn sequence(&self) -> u32 {
        let n = self.seq.get();
        if let Some(next) = self.change_after_sequence.take() {
            self.seq.set(next);
        }
        n
    }
    fn try_open(&self) -> Option<()> {
        self.checks.set(self.checks.get() + 1);
        if self.busy {
            return None;
        }
        if let Some(next) = self.change_on_open.take() {
            self.seq.set(next);
        }
        Some(())
    }
    fn confirmed_empty(&self, _guard: &()) -> bool {
        !self.format_error && !self.format_present.get()
    }
    fn read(&self, probe: &Probe) -> Read {
        if !probe.current(self) {
            return Read::Skip;
        }
        self.reads.set(self.reads.get() + 1);
        if self.busy {
            return Read::Busy;
        }
        if let Err(skip) = allowed(self.owner.as_deref(), &probe.exclusions) {
            return skip;
        }
        if self.opt_out {
            return Read::Skip;
        }
        self.payloads.set(self.payloads.get() + 1);
        Read::Text(self.value.borrow().clone())
    }
    fn write(&self, text: &str) -> Result<(), &'static str> {
        if self.busy {
            return Err("busy");
        }
        self.writes.set(self.writes.get() + 1);
        self.copy(text);
        self.seq.set(self.seq.get() + 1); // final change on close
        Ok(())
    }
}

fn tick(m: &mut Monitor, db: &Database, port: &Fake) {
    if let Some(p) = m.begin(port) {
        let read = port.read(&p);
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

// A writer can advance the sequence on Empty, Set and Close. Keep the fake
// exclusively owned across a policy boundary or an observation between steps.
enum Boundary {
    Enable,
    Resume,
    Startup,
    Exclusions,
    UnknownZero,
}

fn exercise_boundary(boundary: Boundary) {
    let root = std::env::temp_dir().join(format!("边界 测试 {}", Uuid::new_v4()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("合成 数据.sqlite3");
    let db = Database::open(&path).unwrap();
    let mut prefs = CapturePreferences {
        onboarding_completed: true,
        ..Default::default()
    };
    let mut port = Fake::default();
    let mut m = Monitor::default();
    match boundary {
        Boundary::Enable => m.configure(&CapturePreferences::default(), &port),
        Boundary::Resume => {
            m.configure(&prefs, &port);
            prefs.capture_paused = true;
            m.configure(&prefs, &port);
            prefs.capture_paused = false;
        }
        Boundary::Startup => {}
        Boundary::Exclusions => {
            prefs.denied_apps.push("examplevault".into());
            m.configure(&prefs, &port);
            prefs.denied_apps.clear();
        }
        Boundary::UnknownZero => {
            port.busy = true;
            m.configure(&prefs, &port);
            port.busy = false;
            tick(&mut m, &db, &port);
        }
    }
    let prefs = db.update_capture_preferences(&prefs).unwrap();
    port.busy = true;
    port.seq.set(1); // Empty while held
    if matches!(boundary, Boundary::UnknownZero) {
        tick(&mut m, &db, &port);
        tick(&mut m, &db, &port);
    }
    port.copy("untrusted transaction"); // Set while held
    if !matches!(boundary, Boundary::UnknownZero) {
        m.configure(&prefs, &port);
    }
    tick(&mut m, &db, &port);
    port.seq.set(3); // Close alone, no new data
    port.busy = false;
    for _ in 0..6 {
        tick(&mut m, &db, &port);
    }
    let counts = || {
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap()
            .query_row(
                "SELECT (SELECT count(*) FROM clipboard_items), count(*) FROM clipboard_occurrences",
                [],
                |r| Ok((r.get::<_, u32>(0)?, r.get::<_, u32>(1)?)),
            )
            .unwrap()
    };
    let before = (counts(), port.reads.get(), port.writes.get());
    let skipped_payloads = port.payloads.get();
    port.copy("next trusted change");
    for _ in 0..6 {
        tick(&mut m, &db, &port);
    }
    let after = (counts(), port.reads.get(), port.writes.get());
    drop(db);
    let reopened = Database::open(&path).unwrap();
    let rows = reopened.list("", false, 50, 0).unwrap();
    let matches = reopened.quick_paste_search("next", false, 20, 0).unwrap();
    let leaked = !reopened
        .quick_paste_search("untrusted", false, 20, 0)
        .unwrap()
        .is_empty();
    drop(reopened);
    std::fs::remove_dir_all(root).unwrap();
    assert_eq!(before, ((0, 0), 0, 0));
    assert_eq!(after, ((1, 1), 1, 0));
    assert_eq!((skipped_payloads, port.payloads.get()), (0, 1));
    assert!(!leaked);
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(matches.len(), 1);
    assert!(matches[0].item.id == row.id);
    assert!(row.content == "next trusted change");
    assert_eq!((row.copy_count, row.occurrence_count), (0, 1));
    assert!(row.source_app.is_none() && row.occurrences[0].source_app.is_none());
}

#[test]
fn boundary_held_on_enable() {
    exercise_boundary(Boundary::Enable);
}

#[test]
fn boundary_held_on_resume() {
    exercise_boundary(Boundary::Resume);
}

#[test]
fn boundary_held_on_startup() {
    exercise_boundary(Boundary::Startup);
}

#[test]
fn boundary_held_on_exclusion_change() {
    exercise_boundary(Boundary::Exclusions);
}

#[test]
fn boundary_held_during_unknown_recovery() {
    exercise_boundary(Boundary::UnknownZero);
}

#[test]
fn unknown_uses_open_sample_not_poll_hint() {
    let (db, mut m, mut port) = enabled();
    let prefs = db.capture_preferences().unwrap();
    // A changing sample under the guard cannot establish the boundary.
    port.change_after_sequence.set(Some(2));
    m.configure(&prefs, &port);
    assert!(m.last.is_none());
    port.busy = true;
    port.copy("held");
    tick(&mut m, &db, &port);
    assert!(m.last.is_none());
    port.busy = false;
    // Writer finishes between the unlocked poll and the successful open.
    port.change_on_open.set(Some(4));
    tick(&mut m, &db, &port);
    tick(&mut m, &db, &port);
    assert_eq!(m.last, Some(4));
    assert_eq!((port.reads.get(), port.payloads.get()), (0, 0));
    port.copy("fresh");
    tick(&mut m, &db, &port);
    assert_eq!(port.payloads.get(), 1);
    assert_eq!(db.list("fresh", false, 50, 0).unwrap().len(), 1);
}

#[test]
fn known_sample_retries_a_split_write_once() {
    let (db, mut m, mut port) = enabled();
    // A previously accessible nonzero baseline remains trustworthy.
    port.busy = true;
    port.seq.set(2);
    tick(&mut m, &db, &port);
    port.copy("new transaction");
    tick(&mut m, &db, &port);
    assert_eq!((port.payloads.get(), port.checks.get()), (0, 1));
    port.seq.set(4);
    port.busy = false;
    for _ in 0..5 {
        tick(&mut m, &db, &port);
    }
    let rows = db.list("", false, 50, 0).unwrap();
    assert_eq!((rows.len(), rows[0].occurrence_count), (1, 1));
    assert_eq!((port.payloads.get(), port.checks.get()), (1, 1));
    assert_eq!(m.notice, "");
    port.opt_out = true;
    port.copy("private format");
    tick(&mut m, &db, &port);
    assert_eq!(port.payloads.get(), 1);
    assert_eq!(db.list("", false, 50, 0).unwrap().len(), 1);
}

#[test]
fn stale_probes_cannot_begin_a_payload_read() {
    let (db, mut m, port) = enabled();
    let mut prefs = db.capture_preferences().unwrap();
    port.copy("queued while enabled");
    let paused = m.begin(&port).unwrap();
    prefs.capture_paused = true;
    m.configure(&prefs, &port);
    assert!(matches!(port.read(&paused), Read::Skip));
    tick(&mut m, &db, &port);
    assert_eq!(port.checks.get(), 1);
    prefs.capture_paused = false;
    m.configure(&prefs, &port);
    assert!(matches!(port.read(&paused), Read::Skip));
    port.copy("before new exclusions");
    let excluded = m.begin(&port).unwrap();
    prefs.denied_apps.push("examplevault".into());
    m.configure(&prefs, &port);
    assert!(matches!(port.read(&excluded), Read::Skip));
    assert!(!m.finish(&db, &port, excluded, Read::Text("late result".into())));
    assert_eq!((port.reads.get(), port.payloads.get()), (0, 0));
    assert!(db.list("", false, 50, 0).unwrap().is_empty());
}

#[test]
fn restore_samples_after_close_and_cancels_reads() {
    let (db, mut m, port) = enabled();
    port.copy("restore me");
    tick(&mut m, &db, &port);
    let id = db.list("", false, 50, 0).unwrap()[0].id.clone();
    port.copy("pending change");
    let queued = m.begin(&port).unwrap();
    m.restore(&db, &port, &id).unwrap();
    assert!(matches!(port.read(&queued), Read::Skip));
    assert_eq!(m.last, Some(port.sequence()));
    for _ in 0..5 {
        tick(&mut m, &db, &port);
    }
    assert_eq!((port.payloads.get(), port.writes.get()), (1, 1));
    let item = db.get_by_id(&id).unwrap();
    assert_eq!((item.occurrence_count, item.copy_count), (1, 1));
    let mut prefs = db.capture_preferences().unwrap();
    prefs.capture_paused = true;
    m.configure(&prefs, &port);
    let checks = port.checks.get();
    m.restore(&db, &port, &id).unwrap();
    tick(&mut m, &db, &port);
    assert_eq!(port.checks.get(), checks);
    assert_eq!((port.payloads.get(), port.writes.get()), (1, 2));
}

#[test]
fn verified_empty_start_captures_first_change_once() {
    let (db, mut m, _) = enabled();
    let port = Fake::default();
    m.configure(&db.capture_preferences().unwrap(), &port);
    for _ in 0..4 {
        tick(&mut m, &db, &port);
    }
    assert_eq!(port.reads.get(), 0);
    port.copy("first new copy");
    for _ in 0..4 {
        tick(&mut m, &db, &port);
    }
    assert_eq!(db.list("", false, 50, 0).unwrap().len(), 1);
    assert_eq!((port.reads.get(), port.writes.get()), (1, 0));
    assert_eq!(port.checks.get(), 1);
}

#[test]
fn unknown_zero_skips_first_reliable_sequence() {
    let (db, mut m, _) = enabled();
    let prefs = db.capture_preferences().unwrap();
    for (busy, format_error, existing) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let mut port = Fake {
            busy,
            format_error,
            ..Default::default()
        };
        port.format_present.set(existing);
        m.configure(&prefs, &port);
        port.busy = false;
        port.format_error = false;
        tick(&mut m, &db, &port);
        port.copy("untrusted baseline");
        tick(&mut m, &db, &port);
        tick(&mut m, &db, &port);
        // One failed setup attempt and one successful nonzero rebaseline.
        assert_eq!((port.checks.get(), port.reads.get()), (2, 0));
        port.copy("after baseline");
        tick(&mut m, &db, &port);
        assert_eq!(port.reads.get(), 1);
        port.seq.set(0);
        tick(&mut m, &db, &port);
        port.copy("after access loss");
        tick(&mut m, &db, &port);
        assert_eq!(port.reads.get(), 1);
    }
    assert_eq!(db.list("", false, 50, 0).unwrap().len(), 1);
    assert!(db.list("untrusted", false, 50, 0).unwrap().is_empty());
}

#[test]
fn pause_invalidates_empty_and_old_probes() {
    let (db, mut m, _) = enabled();
    let port = Fake::default();
    let mut prefs = CapturePreferences::default();
    m.configure(&prefs, &port);
    tick(&mut m, &db, &port);
    assert_eq!(port.checks.get(), 0);
    prefs.onboarding_completed = true;
    m.configure(&prefs, &port);
    port.copy("in flight");
    let ticket = m.begin(&port).unwrap();
    let payload = port.read(&ticket);
    prefs.capture_paused = true;
    port.seq.set(0);
    m.configure(&prefs, &port);
    port.copy("while paused");
    tick(&mut m, &db, &port);
    assert_eq!(port.checks.get(), 1);
    // The old ticket has the same sequence as the paused copy.
    prefs.capture_paused = false;
    m.configure(&prefs, &port);
    assert!(!m.finish(&db, &port, ticket, payload));
    tick(&mut m, &db, &port);
    assert_eq!(port.reads.get(), 1);
    assert!(db.list("", false, 50, 0).unwrap().is_empty());
    let empty = Fake::default();
    prefs.capture_paused = true;
    m.configure(&prefs, &empty);
    prefs.capture_paused = false;
    m.configure(&prefs, &empty);
    empty.copy("after resume");
    tick(&mut m, &db, &empty);
    assert_eq!((empty.checks.get(), empty.reads.get()), (1, 1));
    assert_eq!(db.list("", false, 50, 0).unwrap().len(), 1);
}

#[test]
fn first_change_obeys_filters_and_busy_retry() {
    let (db, mut m, _) = enabled();
    let mut prefs = db.capture_preferences().unwrap();
    prefs.denied_apps.push("examplevault".into());
    for owner in [None, Some("ExampleVault"), Some("ExampleEditor")] {
        let mut port = Fake {
            owner: owner.map(str::to_owned),
            ..Default::default()
        };
        m.configure(&prefs, &port);
        port.copy(if owner == Some("ExampleEditor") {
            concat!("password=", "TEST_ONLY_", "123456")
        } else {
            "excluded first change"
        });
        port.busy = true;
        tick(&mut m, &db, &port);
        assert_eq!(m.notice, "busy");
        port.busy = false;
        tick(&mut m, &db, &port);
        tick(&mut m, &db, &port);
        assert_eq!(port.reads.get(), 2);
        assert!(db.list("", false, 50, 0).unwrap().is_empty());
    }
    assert_eq!(db.recent_capture_status_events().unwrap().len(), 1);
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
    let pending = port.read(&ticket);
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
