//! Windows only. Never carry a clipboard value across a policy change.
use super::policy::{is_denied_source, CapturePreferences};
use crate::db::Database;

pub(crate) trait Port {
    fn sequence(&self) -> u32;
    fn read(&self, denied: &[String]) -> Read;
    fn write(&self, text: &str) -> Result<u32, &'static str>;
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
    last: u32,
    revision: u64,
    exclusions: Vec<String>,
    pub notice: &'static str,
}

pub(crate) struct Probe {
    revision: u64,
    sequence: u32,
    pub exclusions: Vec<String>,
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
    pub fn configure(&mut self, prefs: &CapturePreferences, port: &impl Port) {
        self.active = prefs.onboarding_completed && !prefs.capture_paused;
        self.revision = self.revision.wrapping_add(1);
        self.exclusions.clone_from(&prefs.denied_apps);
        // Snapshot just a sequence number, never the pre-existing value.
        self.last = if self.active { port.sequence() } else { 0 };
        self.notice = "";
    }

    pub fn begin(&mut self, port: &impl Port) -> Option<Probe> {
        if !self.active {
            return None;
        }
        let sequence = port.sequence();
        // A zero sequence means unavailable. Re-establish a baseline after it.
        if sequence == 0 || self.last == 0 || self.last == sequence {
            self.last = sequence;
            return None;
        }
        Some(Probe {
            revision: self.revision,
            sequence,
            exclusions: self.exclusions.clone(),
        })
    }

    pub fn finish(&mut self, db: &Database, port: &impl Port, probe: Probe, read: Read) -> bool {
        if self.revision != probe.revision || port.sequence() != probe.sequence {
            return false;
        }
        let previous = self.notice;
        let mut updated = false;
        if matches!(read, Read::Busy) {
            // Leave last unchanged. Retry without sleeping on the UI thread.
            self.notice = "busy";
        } else {
            self.last = probe.sequence;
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
        self.last = port.write(&item.content)?;
        self.revision = self.revision.wrapping_add(1);
        self.notice = "";
        // The write already succeeded even if recording usage fails.
        let _ = db.record_copy(id);
        Ok(())
    }
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
