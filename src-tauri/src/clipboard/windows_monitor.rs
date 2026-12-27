//! Windows only. Never carry a clipboard value across a policy change.
use super::policy::{is_denied_source, CapturePreferences};
use crate::db::Database;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

pub(crate) trait Port {
    type Guard;
    fn sequence(&self) -> u32;
    fn try_open(&self) -> Option<Self::Guard>;
    fn confirmed_empty(&self, guard: &Self::Guard) -> bool;

    /// Try once while exclusively open. Never request a payload. Zero requires
    /// a verified empty clipboard. An open writer means no sample, even at nonzero.
    fn baseline(&self) -> Option<u32> {
        let guard = self.try_open()?;
        let sequence = self.sequence();
        if sequence == 0 && !self.confirmed_empty(&guard) {
            return None;
        }
        (self.sequence() == sequence).then_some(sequence)
    }

    fn read(&self, probe: &Probe) -> Read;
    fn write(&self, text: &str) -> Result<(), &'static str>;
}

pub(crate) enum Read {
    Busy,
    Skip,
    UnknownOwner,
    Text(String),
}

#[derive(Default)]
pub(crate) struct Monitor {
    active: bool,
    // None is unknown. Only a verified empty clipboard can establish Some(0).
    last: Option<u32>,
    revision: Arc<AtomicU64>,
    exclusions: Vec<String>,
    pub notice: &'static str,
}

pub(crate) struct Probe {
    current_revision: Arc<AtomicU64>,
    revision: u64,
    sequence: u32,
    pub exclusions: Vec<String>,
}

impl Probe {
    // The polling thread releases the monitor mutex before native access.
    // Recheck authorization before reading, then again before persisting.
    pub fn current(&self, port: &impl Port) -> bool {
        self.current_revision.load(Ordering::Acquire) == self.revision
            && port.sequence() == self.sequence
    }
}

pub(crate) fn allowed(owner: Option<&str>, denied: &[String]) -> Result<(), Read> {
    if denied.is_empty() {
        return Ok(());
    }
    let name = owner.filter(|s| !s.is_empty()).ok_or(Read::UnknownOwner)?;
    if is_denied_source(name, denied) {
        return Err(Read::Skip);
    }
    Ok(())
}

impl Monitor {
    fn reset_baseline(&mut self, port: &impl Port) {
        self.revision.fetch_add(1, Ordering::Release);
        self.last = if self.active { port.baseline() } else { None };
        self.notice = "";
    }

    pub fn configure(&mut self, prefs: &CapturePreferences, port: &impl Port) {
        self.active = prefs.onboarding_completed && !prefs.capture_paused;
        self.reset_baseline(port);
        self.exclusions.clone_from(&prefs.denied_apps);
    }

    fn recover_baseline(&mut self, port: &impl Port) {
        // A poll hint or a stale probe may describe an intermediate write.
        // Only consume a fresh, stable nonzero sample with the clipboard open.
        self.last = port.baseline().filter(|n| *n != 0);
    }

    pub fn begin(&mut self, port: &impl Port) -> Option<Probe> {
        if !self.active {
            return None;
        }
        let sequence = port.sequence();
        if self.last == Some(sequence) {
            return None;
        }
        if sequence == 0 {
            self.last = None;
            return None;
        }
        if self.last.is_none() {
            self.recover_baseline(port);
            return None;
        }
        Some(Probe {
            current_revision: self.revision.clone(),
            revision: self.revision.load(Ordering::Acquire),
            sequence,
            exclusions: self.exclusions.clone(),
        })
    }

    pub fn finish(&mut self, db: &Database, port: &impl Port, probe: Probe, read: Read) -> bool {
        if !self.active || !Arc::ptr_eq(&self.revision, &probe.current_revision) {
            return false;
        }
        if self.last.is_none() {
            // A policy change could not sample during this read. It has now
            // closed. Discard the result and try once before the next poll.
            self.recover_baseline(port);
            return false;
        }
        if !probe.current(port) {
            return false;
        }
        let previous = self.notice;
        let mut updated = false;
        if matches!(read, Read::Busy) {
            // Leave last unchanged. Retry without sleeping on the UI thread.
            self.notice = "busy";
        } else {
            self.last = Some(probe.sequence);
            self.notice = match read {
                Read::Text(text) => match db.capture_text(&text, None) {
                    Ok(item) => {
                        updated = item.is_some();
                        ""
                    }
                    Err(_) => "skipped",
                },
                Read::UnknownOwner => "unknown",
                _ => "",
            };
        }
        updated || self.notice != previous
    }

    pub fn restore(
        &mut self,
        db: &Database,
        port: &impl Port,
        id: &str,
    ) -> Result<(), &'static str> {
        let item = db.get_by_id(id).map_err(|_| "missing")?;
        if !matches!(
            item.kind.as_str(),
            "text" | "url" | "color" | "code" | "command"
        ) {
            return Err("unsupported");
        }
        port.write(&item.content)?;
        // Take the sample after closing. The write may advance the sequence on close.
        self.reset_baseline(port);
        // The write already succeeded even if recording usage fails.
        let _ = db.record_copy(id);
        Ok(())
    }
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
