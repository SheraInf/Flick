use super::{get_file, verify, Asset, Failure, Result};
use crate::{t, translate};
use std::{
    fs,
    io::{Read, Write},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::Path,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

// Immutable asset. An update to either model requires reviewing a new digest.
const URL: &str =
    "https://github.com/SheraInf/Flick/releases/download/v0.3.0/Flick-Offline-EN-RU.zip";
const DIGEST: &str = "sha256:06d5fc4276e6395a2878d4b98d58b5b5fd7a65aa67b683120f0d09ad85ea462e";
const SIZE: u64 = 252305556;

fn ready(dir: &Path) -> bool {
    translate::installed(dir, true) && translate::installed(dir, false)
}
struct Progress<'a>(&'a mut fs::File, &'a AtomicU64);
impl Write for Progress<'_> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let n = self.0.write(bytes)?;
        self.1.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

fn install(folder: &Path, progress: &AtomicU64, input: impl Read) -> Result<()> {
    let base = folder.parent().ok_or(Failure::Disk)?;
    let tmp = tempfile::Builder::new()
        .prefix(".flick-lang-")
        .tempdir_in(base)
        .map_err(|_| Failure::Disk)?;
    let zip = tmp.path().join("pack.zip");
    let mut archive = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .share_mode(1)
        .open(&zip)
        .map_err(|_| Failure::Disk)?;
    let asset = Asset {
        name: "Flick-Offline-EN-RU.zip".into(),
        browser_download_url: URL.into(),
        state: "uploaded".into(),
        size: SIZE,
        digest: Some(DIGEST.into()),
    };
    verify(&asset, input, Progress(&mut archive, progress))?;
    archive.sync_all().map_err(|_| Failure::Disk)?;
    drop(archive);
    let guard = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&zip)
        .map_err(|_| Failure::Disk)?;
    verify(&asset, &guard, std::io::sink())?;
    let mut system = [0u16; 1024];
    let len = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
            system.as_mut_ptr(),
            system.len() as u32,
        )
    } as usize;
    if len == 0 || len >= system.len() {
        return Err(Failure::Disk);
    }
    let tar = std::path::PathBuf::from(String::from_utf16_lossy(&system[..len])).join("tar.exe");
    let ok = Command::new(tar)
        .current_dir(tmp.path())
        .args(["-xf", "pack.zip"])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| Failure::Disk)?
        .success();
    let extracted = tmp.path().join("Offline");
    if !ok || !ready(&extracted) {
        return Err(Failure::Disk);
    }
    // Never merge binaries into an existing or partially populated pack.
    if fs::symlink_metadata(folder).is_ok() {
        if ready(folder) {
            return Ok(());
        }
        if !fs::symlink_metadata(folder).is_ok_and(|m| {
            m.is_dir()
                && m.file_attributes()
                    & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
                    == 0
        }) {
            return Err(Failure::Install);
        }
        fs::remove_dir(folder).map_err(|_| Failure::Install)?; // empty only
    }
    fs::rename(extracted, folder).map_err(|_| Failure::Disk)
}

#[derive(Default)]
pub struct LanguagePack {
    pending: Option<mpsc::Receiver<Result<()>>>,
    bytes: Arc<AtomicU64>,
    error: Option<Failure>,
}
impl LanguagePack {
    pub fn poll(&mut self, en: bool) -> Option<&'static str> {
        let res = match self.pending.as_ref()?.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err(Failure::Disk),
        };
        self.pending = None;
        self.error = res.err();
        Some(if self.error.is_none() {
            t(en, "Офлайн-перевод готов", "Offline translation is ready")
        } else {
            t(
                en,
                "Не удалось установить переводчик",
                "Could not install the language pack",
            )
        })
    }
    pub fn controls(&mut self, ui: &mut egui::Ui, en: bool, welcome: bool) {
        if self.pending.is_some() {
            let n = self.bytes.load(Ordering::Relaxed);
            let text = if n >= SIZE {
                t(en, "Проверка и распаковка…", "Verifying and extracting…").to_owned()
            } else {
                format!(
                    "EN ↔ RU   ·   {} / 241 {}",
                    n / 1048576,
                    t(en, "МиБ", "MiB")
                )
            };
            ui.add(egui::ProgressBar::new(n as f32 / SIZE as f32).text(text));
            ui.ctx().request_repaint_after(Duration::from_millis(170));
            return;
        }
        let folder = translate::pack();
        if ready(&folder) {
            if welcome {
                ui.weak(t(
                    en,
                    "Офлайн-перевод EN ↔ RU установлен",
                    "Offline translation EN ↔ RU is installed",
                ));
            }
            return;
        }
        ui.weak(if welcome {
            t(
                en,
                "EN ↔ RU · 241 МиБ с GitHub · Можно скачать позже в настройках",
                "EN ↔ RU · 241 MiB from GitHub · Also available in Settings",
            )
        } else {
            t(
                en,
                "EN ↔ RU · 241 МиБ с GitHub",
                "EN ↔ RU · 241 MiB from GitHub",
            )
        });
        if let Some(error) = &self.error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                match error {
                    Failure::Network => t(
                        en,
                        "Проверьте подключение к GitHub.",
                        "Check the connection to GitHub.",
                    ),
                    Failure::Invalid => t(
                        en,
                        "Проверка файла не пройдена.",
                        "File verification failed.",
                    ),
                    Failure::Install => t(
                        en,
                        "Папка Offline занята. Переместите её и повторите.",
                        "Move the existing Offline folder and try again.",
                    ),
                    Failure::Disk => t(
                        en,
                        "Проверьте место на диске и права записи.",
                        "Check storage and write permissions.",
                    ),
                },
            );
        }
        if ui
            .button(t(
                en,
                "Скачать офлайн-перевод",
                "Download offline translation",
            ))
            .clicked()
        {
            if fs::read_dir(&folder).is_ok_and(|mut it| it.next().is_some()) {
                self.error = Some(Failure::Install);
                return;
            }
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            self.error = None;
            self.bytes.store(0, Ordering::Relaxed);
            let progress = self.bytes.clone();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let res =
                    get_file(URL, 1200).and_then(|r| install(&folder, &progress, r.into_reader()));
                let _ = tx.send(res);
                ctx.request_repaint_of(egui::ViewportId::ROOT);
                crate::os::wake();
            });
        }
    }
}

#[test]
fn bad_pack_never_replaces_user_files() {
    let d = tempfile::tempdir().unwrap();
    let folder = d.path().join("Offline");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("note"), b"keep").unwrap();
    assert!(install(&folder, &AtomicU64::new(0), &b"invalid"[..]).is_err());
    assert_eq!(fs::read(folder.join("note")).unwrap(), b"keep");
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
}

#[test]
#[ignore = "Downloads and verifies the public translation pack into a temporary directory"]
fn download_and_install_pack() {
    let d = tempfile::tempdir().unwrap();
    let folder = d.path().join("Offline");
    let n = AtomicU64::new(0);
    let response = get_file(URL, 1200).unwrap();
    install(&folder, &n, response.into_reader()).unwrap();
    assert_eq!(n.load(Ordering::Relaxed), SIZE);
    assert!(ready(&folder));
}
