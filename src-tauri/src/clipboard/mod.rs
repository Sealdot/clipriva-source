mod classifier;
#[cfg(not(windows))]
pub(crate) mod foreground_app;
#[cfg_attr(windows, allow(dead_code))]
pub mod image_capture;
#[cfg(target_os = "macos")]
pub(crate) mod macos_pasteboard;
#[cfg(not(windows))]
pub mod monitor;
#[cfg(windows)]
#[path = "windows_monitor.rs"]
pub mod monitor;
#[cfg_attr(windows, allow(dead_code))]
pub mod policy;

pub use classifier::{classify_text, max_bytes_for_kind, normalize_text_for_storage};
