//! Reserve the profile before creating the Tauri event loop or any WebView.
//! File existence is not a lock. Windows releases the exclusive handle on exit.
use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
};
use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;

pub(super) enum Launch {
    Isolated,
    Duplicate,
    Primary { database: PathBuf, lock: File },
}

pub(super) fn claim(
    isolated: bool,
    resolve: impl FnOnce() -> Option<PathBuf>,
) -> io::Result<Launch> {
    if isolated {
        return Ok(Launch::Isolated);
    }
    let dir = resolve().ok_or_else(|| io::Error::other("profile unavailable"))?;
    crate::media::ensure_private_directory(&dir).map_err(io::Error::other)?;
    match OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(dir.join("instance.lock"))
    {
        Ok(lock) => Ok(Launch::Primary {
            database: dir.join("clipriva.sqlite3"),
            lock,
        }),
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) => Ok(Launch::Duplicate),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs, os::windows::process::CommandExt, process::Command};
    use uuid::Uuid;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    fn fixture(id: Uuid) -> PathBuf {
        env::temp_dir().join(format!("ClipRiva 隔离实例 {id}"))
    }

    #[test]
    fn exclusive_across_processes_and_reusable_after_exit() {
        // Run only this test in the child. No app, database, UI or native port.
        const CHILD: &str = "CLIPRIVA_TEST_INSTANCE_UUID";
        if let Ok(value) = env::var(CHILD) {
            let id = Uuid::parse_str(&value).unwrap();
            match claim(false, || Some(fixture(id))).unwrap() {
                Launch::Duplicate => return,
                // Exit without running destructors to exercise OS handle cleanup.
                Launch::Primary { lock: _held, .. } => std::process::exit(23),
                Launch::Isolated => unreachable!(),
            }
        }
        let id = Uuid::new_v4();
        let dir = fixture(id);
        let child = || {
            Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    "windows::instance::tests::exclusive_across_processes_and_reusable_after_exit",
                ])
                .env(CHILD, id.to_string())
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .unwrap()
                .status
                .code()
        };
        let primary = claim(false, || Some(dir.clone())).unwrap();
        assert!(matches!(primary, Launch::Primary { .. }));
        assert_eq!(child(), Some(0));
        assert_eq!(child(), Some(0));
        assert!(!dir.join("clipriva.sqlite3").exists());
        drop(primary);
        assert_eq!(child(), Some(23));
        assert!(matches!(
            claim(false, || Some(dir.clone())),
            Ok(Launch::Primary { .. })
        ));
        fs::remove_file(dir.join("instance.lock")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn invalid_profile_and_real_open_errors_are_not_duplicates() {
        let dir = fixture(Uuid::new_v4());
        assert!(claim(false, || None).is_err());
        fs::write(&dir, b"fixture").unwrap();
        assert!(claim(false, || Some(dir.clone())).is_err());
        fs::remove_file(&dir).unwrap();
        fs::create_dir_all(dir.join("instance.lock")).unwrap();
        let Err(error) = claim(false, || Some(dir.clone())) else {
            panic!("lock path accepted")
        };
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        fs::remove_dir(dir.join("instance.lock")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn isolated_smoke_never_resolves_a_profile() {
        assert!(matches!(
            claim(true, || panic!("profile lookup")),
            Ok(Launch::Isolated)
        ));
    }
}
