//! Deterministic delayed owner. No Win32 calls, real clipboard or desktop.
use super::{allowed, request_current, Open, Port, Probe, Read};
use crate::{
    clipboard::{monitor::Monitor, policy::CapturePreferences},
    db::Database,
};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        mpsc, Arc, Mutex,
    },
    thread,
    time::Duration,
};

// Scenarios share the adapter's process-wide gate, including under parallel cargo test.
static SCENARIO: Mutex<()> = Mutex::new(());
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct State {
    held: AtomicBool,
    opens: AtomicU32,
    closes: AtomicU32,
    requests: AtomicU32,
    available: AtomicBool,
}

struct Handle(Arc<State>);
impl Drop for Handle {
    fn drop(&mut self) {
        self.0.held.store(false, SeqCst);
        self.0.closes.fetch_add(1, SeqCst);
    }
}

struct Fake {
    state: Arc<State>,
    seq: AtomicU32,
    writes: AtomicU32,
    payloads: AtomicU32,
    entered: mpsc::Sender<()>,
    resume: Mutex<mpsc::Receiver<()>>,
}

impl Port for Fake {
    type Guard = Open<Handle>;

    fn sequence(&self) -> u32 {
        self.seq.load(SeqCst)
    }

    fn try_open(&self) -> Option<Self::Guard> {
        Open::acquire_with(|| {
            // Model the adverse case: a second open can succeed in-process,
            // but closing either handle ends the pending requester's access.
            self.state.opens.fetch_add(1, SeqCst);
            self.state.held.store(true, SeqCst);
            Some(Handle(self.state.clone()))
        })
    }

    fn confirmed_empty(&self, _: &Self::Guard) -> bool {
        self.sequence() == 0
    }

    fn read(&self, probe: &Probe) -> Read {
        if !probe.current(self) {
            return Read::Skip;
        }
        let Some(_guard) = self.try_open() else {
            return Read::Busy;
        };
        let delayed = self.sequence() == 1;
        let owner = if delayed { "pwsh" } else { "example" };
        if let Err(skip) = allowed(Some(owner), &probe.exclusions) {
            return skip;
        }
        let handle = request_current(self, probe, || {
            if !delayed {
                return true;
            }
            self.entered.send(()).unwrap();
            self.resume.lock().unwrap().recv_timeout(TIMEOUT).unwrap();
            self.render()
        });
        if handle != Some(true) {
            return Read::Skip;
        }
        self.payloads.fetch_add(1, SeqCst);
        Read::Text(if delayed { "pending" } else { "new copy" }.into())
    }

    fn write(&self, _: &str) -> Result<(), &'static str> {
        let _guard = self.try_open().ok_or("busy")?;
        self.writes.fetch_add(1, SeqCst);
        self.seq.fetch_add(1, SeqCst);
        Ok(())
    }
}

impl Fake {
    fn render(&self) -> bool {
        self.state.requests.fetch_add(1, SeqCst);
        let accepted = self.state.held.load(SeqCst);
        self.state.available.store(accepted, SeqCst);
        accepted
    }

    fn poll(&self, monitor: &mut Monitor, db: &Database) {
        if let Some(probe) = monitor.begin(self) {
            let read = self.read(&probe);
            monitor.finish(db, self, probe, read);
        }
    }
}

enum Action {
    Pause,
    Resume,
    Exclude(&'static str),
    Restore,
    ReplaceBaseline,
    BusyAtClose,
}

fn exercise(action: Action) {
    let _scenario = SCENARIO.lock().unwrap_or_else(|e| e.into_inner());
    let db = Database::open(Path::new(":memory:")).unwrap();
    let (entered, pending) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let port = Fake {
        state: Arc::default(),
        seq: 0.into(),
        writes: 0.into(),
        payloads: 0.into(),
        entered,
        resume: Mutex::new(resume),
    };
    let mut monitor = Monitor::default();
    let mut prefs = CapturePreferences {
        onboarding_completed: true,
        ..Default::default()
    };
    let configure = |m: &mut Monitor, p: &CapturePreferences| {
        let saved = db.update_capture_preferences(p).unwrap();
        m.configure(&saved, &port);
    };
    configure(&mut monitor, &prefs);
    let restore = matches!(action, Action::Restore)
        .then(|| db.capture_text("selected", None).unwrap().unwrap().id);
    port.seq.store(1, SeqCst);
    let probe = monitor.begin(&port).unwrap();
    let (read, write) = thread::scope(|scope| {
        let worker = scope.spawn(|| port.read(&probe));
        pending.recv_timeout(TIMEOUT).unwrap();
        let mut write = None;
        match action {
            Action::Pause | Action::Resume | Action::ReplaceBaseline | Action::BusyAtClose => {
                prefs.capture_paused = true;
                configure(&mut monitor, &prefs);
                if !matches!(action, Action::Pause) {
                    prefs.capture_paused = false;
                    configure(&mut monitor, &prefs);
                }
            }
            Action::Exclude(name) => {
                prefs.denied_apps.push(name.into());
                configure(&mut monitor, &prefs);
            }
            Action::Restore => {
                write = Some(monitor.restore(&db, &port, restore.as_ref().unwrap()));
            }
        }
        let saved = db.capture_preferences().unwrap();
        assert_eq!(saved.capture_paused, prefs.capture_paused);
        assert_eq!(saved.denied_apps, prefs.denied_apps);
        release.send(()).unwrap();
        (worker.join().unwrap(), write)
    });

    let state = &port.state;
    let first = state.available.load(SeqCst);
    let opens = state.opens.load(SeqCst);
    let closes = state.closes.load(SeqCst);
    assert!(!state.held.load(SeqCst));
    let consumer = port.try_open().unwrap();
    assert!(first || port.render());
    let busy = matches!(action, Action::BusyAtClose);
    let held = busy.then_some(consumer);
    assert_eq!((first, state.requests.load(SeqCst)), (true, 1));
    assert_eq!((opens, closes), (2, 2)); // initial sample and worker only

    if let Some(id) = restore {
        assert_eq!(write, Some(Err("busy")));
        assert_eq!(port.writes.load(SeqCst), 0);
        assert_eq!(db.get_by_id(&id).unwrap().copy_count, 0);
        assert!(monitor.finish(&db, &port, probe, read));
        monitor.restore(&db, &port, &id).unwrap();
        for _ in 0..4 {
            port.poll(&mut monitor, &db);
        }
        let item = db.get_by_id(&id).unwrap();
        assert_eq!((item.copy_count, item.occurrence_count), (1, 1));
        assert_eq!(
            (port.writes.load(SeqCst), port.payloads.load(SeqCst)),
            (1, 1)
        );
        return;
    }

    // Keep the sequence unchanged to exercise revision invalidation alone.
    assert!(matches!(read, Read::Skip));
    let replaced = matches!(action, Action::ReplaceBaseline);
    if replaced {
        // A settings change wins the monitor after the worker drops the open
        // but before its stale result arrives. A new copy then follows.
        port.seq.store(2, SeqCst);
        prefs.denied_apps.push("pwsh".into());
        configure(&mut monitor, &prefs);
        port.seq.store(3, SeqCst);
    }
    assert!(!monitor.finish(&db, &port, probe, read));
    if busy {
        port.poll(&mut monitor, &db);
        assert_eq!(state.opens.load(SeqCst), opens + 1);
        drop(held);
        port.poll(&mut monitor, &db);
    }
    if prefs.capture_paused {
        port.poll(&mut monitor, &db);
        assert_eq!(state.opens.load(SeqCst), opens + 1);
        prefs.capture_paused = false;
        configure(&mut monitor, &prefs);
    }
    assert_eq!(state.opens.load(SeqCst), opens + 2); // consumer, then safe baseline
    assert_eq!(port.payloads.load(SeqCst), 0);
    assert!(db.list("", false, 10, 0).unwrap().is_empty());
    if !replaced {
        // Copy before the next scheduled poll.
        port.seq.store(2, SeqCst);
    }
    for _ in 0..4 {
        port.poll(&mut monitor, &db);
    }
    let rows = db.list("", false, 10, 0).unwrap();
    assert_eq!(rows.len(), 1);
    let item = &rows[0];
    assert!(item.content == "new copy");
    assert_eq!((item.copy_count, item.occurrence_count), (0, 1));
    assert!(item.source_app.is_none() && item.occurrences[0].source_app.is_none());
    assert_eq!(
        (port.writes.load(SeqCst), port.payloads.load(SeqCst)),
        (0, 1)
    );
}

#[test]
fn pause_only() {
    exercise(Action::Pause);
}

#[test]
fn pause_and_resume() {
    exercise(Action::Resume);
}

#[test]
fn exclude_other_owner() {
    exercise(Action::Exclude("powershell"));
}

#[test]
fn exclude_delayed_owner() {
    exercise(Action::Exclude("pwsh"));
}

#[test]
fn restore_during_request() {
    exercise(Action::Restore);
}

#[test]
fn stale_result_preserves_replacement_baseline() {
    exercise(Action::ReplaceBaseline);
}

#[test]
fn busy_after_render_defers_baseline() {
    exercise(Action::BusyAtClose);
}

#[test]
fn failed_open_and_close_order() {
    let _scenario = SCENARIO.lock().unwrap_or_else(|e| e.into_inner());
    assert!(Open::<()>::acquire_with(|| None).is_none());
    struct Closing<'a>(&'a AtomicBool);
    impl Drop for Closing<'_> {
        fn drop(&mut self) {
            self.0
                .store(Open::acquire_with(|| Some(())).is_some(), SeqCst);
        }
    }
    let reentered = AtomicBool::new(true);
    drop(Open::acquire_with(|| Some(Closing(&reentered))).unwrap());
    assert!(!reentered.load(SeqCst));
    assert!(Open::acquire_with(|| Some(())).is_some());
}
