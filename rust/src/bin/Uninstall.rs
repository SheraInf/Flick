#![cfg_attr(not(test), windows_subsystem = "windows")]
// Only the sibling Flick installation is eligible. No command-line paths,
// recursive deletes, or commands read from the registry.
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::CloseHandle,
        Storage::FileSystem::*,
        System::{
            ApplicationInstallationAndServicing::MsiEnumRelatedProductsW, Registry::*,
            Threading::OpenMutexW,
        },
        UI::WindowsAndMessaging::*,
    },
};

const FILES: &str = include_str!(concat!(env!("OUT_DIR"), "/installed-files.txt"));
const KEY: *const u16 = w!("Software\\Flick\\Rust");
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

fn dialog(text: &str, flags: u32) -> i32 {
    let wide: Vec<_> = text.encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(
            null_mut(),
            wide.as_ptr(),
            w!("Flick · Uninstall"),
            flags | MB_TOPMOST,
        )
    }
}

fn value(key: *const u16, name: *const u16) -> Option<String> {
    let mut data = [0u16; 32768];
    let mut len = (data.len() * 2) as u32;
    unsafe {
        if RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut len,
        ) != 0
        {
            return None;
        }
    }
    String::from_utf16(&data[..data.iter().position(|c| *c == 0)?]).ok()
}

fn msi_code() -> Option<String> {
    let code = value(KEY, w!("ProductCode"))?;
    for i in 0..64 {
        let mut buf = [0u16; 39];
        if unsafe {
            MsiEnumRelatedProductsW(
                w!("{B7AF8727-7987-4897-AF77-3AFC4828808F}"),
                0,
                i,
                buf.as_mut_ptr(),
            )
        } != 0
        {
            break;
        }
        let actual = String::from_utf16(&buf[..38]).ok()?;
        if actual.eq_ignore_ascii_case(&code) {
            return Some(actual);
        }
    }
    None
}

fn is_flick(path: &Path) -> bool {
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let len = GetFileVersionInfoSizeW(wide.as_ptr(), null_mut());
        if !(1..=1048576).contains(&len) {
            return false;
        }
        let mut buf = vec![0u8; len as usize];
        let mut name = null_mut();
        let mut units = 0;
        GetFileVersionInfoW(wide.as_ptr(), 0, len, buf.as_mut_ptr().cast()) != 0
            && VerQueryValueW(
                buf.as_ptr().cast(),
                w!("\\StringFileInfo\\040904b0\\ProductName"),
                &mut name,
                &mut units,
            ) != 0
            && !name.is_null()
            && units == 6
            && std::slice::from_raw_parts(name.cast::<u16>(), 6) == [70, 108, 105, 99, 107, 0]
    }
}

fn safe_file(root: &Path, rel: &str) -> Option<PathBuf> {
    if !(rel == "NOTICES.txt" || rel == "Flick.exe" || rel.starts_with("Offline/")) {
        return None;
    }
    let mut p = root.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':']) {
            return None;
        }
        p.push(part);
        if fs::symlink_metadata(&p).ok()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return None;
        }
    }
    p.is_file().then_some(p)
}
fn remove_owned(root: &Path, manifest: &str, offline: bool) -> io::Result<()> {
    let mut dirs = std::collections::BTreeSet::new();
    for line in manifest.lines() {
        let Some((hash, rel)) = line.split_once("  ") else {
            continue;
        };
        if rel == "Flick.exe" || offline != rel.starts_with("Offline/") {
            continue;
        }
        let Some(path) = safe_file(root, rel) else {
            continue;
        };
        let mut sum = Sha256::new();
        io::copy(&mut fs::File::open(&path)?, &mut sum)?;
        if !format!("{:x}", sum.finalize()).eq_ignore_ascii_case(hash) {
            continue;
        }
        fs::remove_file(&path)?;
        for dir in path
            .parent()
            .unwrap()
            .ancestors()
            .take_while(|p| *p != root)
        {
            dirs.insert(dir.to_owned());
        }
    }
    for dir in dirs.into_iter().rev() {
        let _ = fs::remove_dir(dir); // empty directories only
    }
    Ok(())
}
fn run() -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let root = exe.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let app = safe_file(root, "Flick.exe")
        .filter(|p| is_flick(p))
        .ok_or(io::ErrorKind::InvalidInput)?;
    let msi = value(KEY, w!("InstallPath")).is_some_and(|v| {
        Path::new(&v)
            .join("Flick.exe")
            .as_os_str()
            .eq_ignore_ascii_case(app.as_os_str())
    });
    let mutex = unsafe { OpenMutexW(0x00100000, 0, w!("Local\\Flick.Rust.02")) };
    if !mutex.is_null() {
        unsafe {
            CloseHandle(mutex);
        }
        dialog(
            "Сначала выберите «Выйти из Flick» в трее.\nQuit Flick from the system tray first.",
            MB_OK | MB_ICONINFORMATION,
        );
        return Ok(());
    }
    let prompt=format!("Удалить Flick из этой папки? Настройки сохранятся.\nUninstall Flick from this folder? Settings will be kept.\n\n{}",root.display());
    if dialog(&prompt, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES {
        return Ok(());
    }
    let product = if msi {
        Some(msi_code().ok_or(io::ErrorKind::InvalidInput)?)
    } else {
        None
    };
    if root.join("Offline").is_dir() && !FILES.is_empty() &&
        dialog("Удалить также неизменённые файлы пакета Offline?\nAlso remove unmodified Offline package files?",MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2)==IDYES{
        remove_owned(root, FILES, true)?;
    }
    if let Some(code) = product {
        let mut dir = [0u16; 1024];
        let n = unsafe {
            windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
                dir.as_mut_ptr(),
                dir.len() as u32,
            )
        } as usize;
        if n == 0 || n >= dir.len() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let msi = PathBuf::from(String::from_utf16_lossy(&dir[..n])).join("msiexec.exe");
        std::process::Command::new(msi)
            .args(["/x", &code, "/passive", "/norestart"])
            .spawn()?;
    } else {
        fs::remove_file(&app)?;
        remove_owned(root, FILES, false)?;
        self_replace::self_delete()?;
    }
    if value(RUN, w!("FlickRust"))
        .is_some_and(|cmd| cmd.eq_ignore_ascii_case(&format!("\"{}\" --tray", app.display())))
    {
        unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("FlickRust"));
        }
    }
    Ok(())
}
fn main() {
    if run().is_err() {
        dialog("Не удалось удалить Flick. Проверьте папку или используйте «Установленные приложения» Windows.\nCould not uninstall Flick. Check the folder or use Windows Installed apps.",MB_OK|MB_ICONERROR);
    }
}
#[test]
fn preserves_unknown_and_changed_files() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("Offline/sub")).unwrap();
    for path in [
        "Offline/sub/known",
        "Offline/user",
        "Offline/changed",
        "external",
        "Flick.exe",
    ] {
        fs::write(
            root.join(path),
            if path == "Offline/changed" {
                "edited"
            } else {
                "sample"
            },
        )
        .unwrap();
    }
    let list = [
        "Offline/sub/known",
        "Offline/changed",
        "Offline/../external",
        "Flick.exe",
        "external",
    ]
    .iter()
    .map(|p| format!("{:x}  {p}", Sha256::digest(b"sample")))
    .collect::<Vec<_>>()
    .join("\n");
    remove_owned(root, &list, true).unwrap();
    assert!(!root.join("Offline/sub").exists());
    for path in ["Offline/user", "Offline/changed", "external", "Flick.exe"] {
        assert!(root.join(path).is_file())
    }
    assert!(!is_flick(&root.join("Flick.exe")));
    assert!(is_flick(&std::env::current_exe().unwrap()));
}
