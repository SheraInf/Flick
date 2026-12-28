//! Windows keeps a running image mapped. Rename it in place and let the
//! replacement retire that exact file only after it has initialized the UI.
use super::{verify, Asset, Failure, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    time::Duration,
};
use windows_sys::Win32::Storage::FileSystem::*;

fn fingerprint(mut file: File) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

fn previous(exe: &Path, digest: &str) -> Option<PathBuf> {
    // No deletion paths are accepted from the command line or from the network.
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(exe.with_file_name(format!(".flick-previous-{digest}.old")))
}

fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    if unsafe { MoveFileW(wide(from).as_ptr(), wide(to).as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn replace(
    exe: &Path,
    input: impl io::Read,
    asset: &Asset,
    launch: impl FnOnce(&str) -> io::Result<()>,
) -> Result<()> {
    let folder = exe.parent().ok_or(Failure::Disk)?;
    let mut staged = tempfile::Builder::new()
        .prefix(".flick-stage-")
        .tempfile_in(folder)
        .map_err(|_| Failure::Disk)?;
    verify(asset, input, staged.as_file_mut())?;
    staged.as_file().sync_all().map_err(|_| Failure::Disk)?;
    let id = File::open(exe)
        .and_then(fingerprint)
        .map_err(|_| Failure::Disk)?;
    let old = previous(exe, &id).ok_or(Failure::Invalid)?;
    let staged = staged.into_temp_path();
    move_new(exe, &old).map_err(|_| Failure::Install)?;
    if staged.persist_noclobber(exe).is_err() {
        move_new(&old, exe).map_err(|_| Failure::Disk)?;
        return Err(Failure::Install);
    }
    // Hold the installed image read-only from the last integrity check through spawn.
    let start = || {
        let guard = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(exe)
            .map_err(|_| Failure::Disk)?;
        verify(asset, &guard, io::sink())?;
        launch(&id).map_err(|_| Failure::Install)
    };
    if let Err(e) = start() {
        // Don't overwrite a different file if the destination changed during handoff.
        let digest = asset
            .digest
            .as_deref()
            .and_then(|value| value.strip_prefix("sha256:"))
            .ok_or(Failure::Invalid)?;
        if let Err(error) = retire(exe, digest) {
            if error.kind() != io::ErrorKind::NotFound {
                return Err(Failure::Disk);
            }
        }
        move_new(&old, exe).map_err(|_| Failure::Disk)?;
        return Err(e);
    }
    Ok(())
}

fn retire(path: &Path, expected: &str) -> io::Result<()> {
    // Check and delete through one handle. A replaced file or reparse point
    // must never cause us to delete a different object.
    let file = OpenOptions::new()
        .access_mode(FILE_GENERIC_READ | DELETE)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || fingerprint(file.try_clone()?)? != expected
    {
        return Ok(());
    }
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&disposition as *const FILE_DISPOSITION_INFO).cast(),
            std::mem::size_of_val(&disposition) as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn finish_update() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--after-update") {
        return;
    }
    let (Some(id), Ok(exe)) = (args.next(), std::env::current_exe()) else {
        return;
    };
    std::thread::spawn(move || cleanup(&exe, &id));
}

fn cleanup(exe: &Path, id: &str) {
    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION,
    };
    let Some(old) = previous(exe, id) else { return };
    for delay in [0, 100, 250, 500, 1000, 2000, 4000] {
        std::thread::sleep(Duration::from_millis(delay));
        match retire(&old, id) {
            Err(e)
                if matches!(
                    e.raw_os_error().map(|n| n as u32),
                    Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
                ) =>
            {
                continue
            }
            _ => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::{Command, Stdio};

    fn asset(data: &[u8]) -> Asset {
        Asset {
            name: "Flick.exe".into(),
            size: data.len() as u64,
            digest: Some(format!("sha256:{:x}", Sha256::digest(data))),
            state: "uploaded".into(),
            browser_download_url: String::new(),
        }
    }

    #[test]
    fn rollback_and_invalid_package_preserve_old_installation() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Flick.exe");
        fs::write(&exe, b"old").unwrap();
        let asset = asset(b"new");
        assert!(matches!(
            replace(&exe, &b"bad"[..], &asset, |_| panic!()),
            Err(Failure::Invalid)
        ));
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        let result = replace(&exe, &b"new"[..], &asset, |_| {
            Err(io::ErrorKind::PermissionDenied.into())
        });
        assert!(matches!(result, Err(Failure::Install)));
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn cleanup_never_touches_unknown_files() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Flick.exe");
        fs::write(&exe, b"old").unwrap();
        let id = fingerprint(File::open(&exe).unwrap()).unwrap();
        let old = previous(&exe, &id).unwrap();
        for invalid in ["", r"..\Flick.exe", "Offline", &"z".repeat(64)] {
            assert!(previous(&exe, invalid).is_none());
        }
        fs::write(&old, b"user file").unwrap();
        assert!(replace(&exe, &b"new"[..], &asset(b"new"), |_| panic!()).is_err());
        retire(&old, &id).unwrap();
        assert_eq!(fs::read(&old).unwrap(), b"user file");
        assert_eq!(fs::read(&exe).unwrap(), b"old");
    }

    #[test]
    fn cleanup_is_safe_to_retry_after_a_lock() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Flick.exe");
        fs::write(&exe, b"old").unwrap();
        let id = fingerprint(File::open(&exe).unwrap()).unwrap();
        let old = previous(&exe, &id).unwrap();
        replace(&exe, &b"new"[..], &asset(b"new"), |token| {
            assert_eq!(token, id);
            assert_eq!(fs::read(&old)?, b"old");
            Ok(())
        })
        .unwrap();
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&old)
            .unwrap();
        assert!(retire(&old, &id).is_err());
        drop(lock);
        retire(&old, &id).unwrap();
        assert!(!old.exists());
        assert_eq!(fs::read(&exe).unwrap(), b"new");
    }

    #[test]
    fn replace_running_image() {
        // In the child, keep the old image mapped until the parent closes stdin.
        const HOLD: &str = "FLICK_TEST_HOLD_IMAGE";
        const PREVIOUS: &str = "FLICK_TEST_PREVIOUS_HASH";
        if let Ok(id) = std::env::var(PREVIOUS) {
            cleanup(&std::env::current_exe().unwrap(), &id);
            return;
        }
        if std::env::var_os(HOLD).is_some() {
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).unwrap();
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Flick.exe");
        let runner = std::env::current_exe().unwrap();
        fs::copy(&runner, &exe).unwrap();
        let mut new = fs::read(&runner).unwrap();
        new.extend_from_slice(b"new build");
        let id = fingerprint(File::open(&exe).unwrap()).unwrap();
        let old = previous(&exe, &id).unwrap();
        let mut running = Command::new(&exe)
            .env(HOLD, "1")
            .args(["--exact", "updates::portable::tests::replace_running_image"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut launched = None;
        let result = replace(&exe, &new[..], &asset(&new), |digest| {
            assert!(running.try_wait()?.is_none());
            assert!(old.is_file());
            launched = Some(
                Command::new(&exe)
                    .env(PREVIOUS, digest)
                    .args(["--exact", "updates::portable::tests::replace_running_image"])
                    .stdout(Stdio::null())
                    .spawn()?,
            );
            Ok(())
        });
        assert!(running.wait().unwrap().success());
        result.unwrap();
        assert!(launched.unwrap().wait().unwrap().success());
        assert!(!old.exists());
        assert_eq!(fs::read(&exe).unwrap(), new);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
