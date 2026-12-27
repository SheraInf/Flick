//! Release checks are opt-in. Neither an untagged commit nor a draft is installable.
use crate::{os, t};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    process::Command,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
use tempfile::TempPath;
mod offline;
pub use offline::LanguagePack;
use url::Url;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/SheraInf/Flick/releases/latest";
const DOWNLOAD: &str = "https://github.com/SheraInf/Flick/releases/download";
const MSI: &str = "Flick-Rust-Setup-x64.msi";
const PORTABLE: &str = "Flick.exe";
const INTERVAL: Duration = Duration::from_secs(6 * 3600);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize, Clone)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
    state: String,
}
#[derive(Clone)]
struct Offer {
    version: Version,
    file: Asset,
}
struct Package {
    offer: Offer,
    path: TempPath,
}

#[derive(Debug, Clone, Copy)]
enum Failure {
    Network,
    Invalid,
    Disk,
    Install,
}
type Result<T> = std::result::Result<T, Failure>;
fn parse(release: Release, installed: &str, msi: bool) -> Result<Option<Offer>> {
    if release.draft || release.prerelease {
        return Err(Failure::Invalid);
    }
    let v = release.tag_name.strip_prefix('v').ok_or(Failure::Invalid)?;
    let version = Version::parse(v).map_err(|_| Failure::Invalid)?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        return Err(Failure::Invalid);
    }
    if version <= Version::parse(installed).map_err(|_| Failure::Invalid)? {
        return Ok(None);
    }
    let name = if msi { MSI } else { PORTABLE };
    let mut files = release.assets.into_iter().filter(|a| a.name == name);
    let file = files.next().ok_or(Failure::Invalid)?;
    let hash = file
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .ok_or(Failure::Invalid)?;
    if files.next().is_some()
        || file.state != "uploaded"
        || file.browser_download_url != format!("{DOWNLOAD}/v{version}/{name}")
        || !(1..=128 * 1024 * 1024).contains(&file.size)
        || hash.len() != 64
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Failure::Invalid);
    }
    Ok(Some(Offer { version, file }))
}
fn agent(seconds: u64) -> Result<ureq::Agent> {
    let tls = native_tls::TlsConnector::new().map_err(|_| Failure::Network)?;
    Ok(ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_secs(12))
        .timeout(Duration::from_secs(seconds))
        .user_agent(concat!("Flick/", env!("CARGO_PKG_VERSION")))
        .tls_connector(Arc::new(tls))
        .build())
}
fn latest(current: &str, msi: bool) -> Result<Option<Offer>> {
    let response = agent(120)?
        .get(API)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|_| Failure::Network)?;
    if response.status() != 200 {
        return Err(Failure::Network);
    }
    let release = serde_json::from_reader(response.into_reader().take(2 * 1024 * 1024))
        .map_err(|_| Failure::Invalid)?;
    parse(release, current, msi)
}
fn allowed_redirect(target: &str) -> bool {
    Url::parse(target).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none()
            && matches!(
                u.host_str(),
                Some(
                    "release-assets.githubusercontent.com"
                        | "objects.githubusercontent.com"
                        | "github-releases.githubusercontent.com"
                )
            )
    })
}
fn verify(file: &Asset, mut input: impl Read, mut output: impl Write) -> Result<()> {
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut bytes = [0; 65536];
    loop {
        let n = input.read(&mut bytes).map_err(|_| Failure::Network)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > file.size {
            return Err(Failure::Invalid);
        }
        hash.update(&bytes[..n]);
        output.write_all(&bytes[..n]).map_err(|_| Failure::Disk)?;
    }
    let digest = format!("sha256:{:x}", hash.finalize());
    if total != file.size || file.digest.as_deref() != Some(&digest) {
        return Err(Failure::Invalid);
    }
    Ok(())
}
fn get_file(url: &str, seconds: u64) -> Result<ureq::Response> {
    let client = agent(seconds)?;
    let mut response = client.get(url).call().map_err(|_| Failure::Network)?;
    if matches!(response.status(), 301 | 302 | 303 | 307 | 308) {
        let url = response
            .header("Location")
            .filter(|u| allowed_redirect(u))
            .ok_or(Failure::Invalid)?;
        response = client.get(url).call().map_err(|_| Failure::Network)?;
    }
    if response.status() != 200 {
        return Err(Failure::Network);
    }
    Ok(response)
}
fn download(offer: Offer) -> Result<Package> {
    let response = get_file(&offer.file.browser_download_url, 120)?;
    let ext = if offer.file.name == MSI {
        ".msi"
    } else {
        ".exe"
    };
    let mut dest = tempfile::Builder::new()
        .prefix("Flick-")
        .suffix(ext)
        .tempfile()
        .map_err(|_| Failure::Disk)?;
    verify(&offer.file, response.into_reader(), dest.as_file_mut())?;
    dest.as_file().sync_all().map_err(|_| Failure::Disk)?;
    Ok(Package {
        offer,
        path: dest.into_temp_path(),
    })
}
impl Package {
    fn install(self) -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        // Deny writers and removal between the final hash check and handoff.
        let guard = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&self.path)
            .map_err(|_| Failure::Disk)?;
        verify(&self.offer.file, &guard, std::io::sink())?;
        if self.offer.file.name == MSI {
            let installer =
                std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or(Failure::Install)?)
                    .join("System32/msiexec.exe");
            Command::new(installer)
                .arg("/i")
                .arg(&self.path)
                .arg("/norestart")
                .spawn()
                .map_err(|_| Failure::Install)?;
            drop(guard);
            let _ = self.path.keep();
        } else {
            let exe = std::env::current_exe().map_err(|_| Failure::Install)?;
            let folder = exe.parent().ok_or(Failure::Disk)?;
            let backup = tempfile::Builder::new()
                .prefix(".flick-backup-")
                .tempdir_in(folder)
                .map_err(|_| Failure::Disk)?;
            let old = backup.path().join("Flick.exe");
            std::fs::copy(&exe, &old).map_err(|_| Failure::Disk)?;
            if self_replace::self_replace(&self.path).is_err() {
                if !exe.exists() && std::fs::rename(&old, &exe).is_err() {
                    let _ = backup.keep();
                }
                return Err(Failure::Install);
            }
            drop(guard);
            if Command::new(&exe).arg("--after-update").spawn().is_err() {
                if std::fs::rename(&old, &exe).is_err() {
                    let _ = backup.keep();
                }
                return Err(Failure::Install);
            }
        }
        Ok(())
    }
}

enum State {
    Idle,
    Checking,
    Current,
    Offered(Offer),
    Downloading(Version),
    Ready(Package),
    Failed(Failure),
}
pub struct Updates {
    state: State,
    rx: Option<mpsc::Receiver<Result<State>>>,
    due: Instant,
}
impl Default for Updates {
    fn default() -> Self {
        Self {
            state: State::Idle,
            rx: None,
            due: Instant::now(),
        }
    }
}
impl Updates {
    fn start(&mut self, ctx: &egui::Context, offer: Option<Offer>) {
        if self.rx.is_some() {
            return;
        }
        self.state = offer
            .as_ref()
            .map_or(State::Checking, |o| State::Downloading(o.version.clone()));
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.due = Instant::now() + INTERVAL;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = match offer {
                None => latest(VERSION, os::installed())
                    .map(|o| o.map_or(State::Current, State::Offered)),
                Some(o) => download(o).map(State::Ready),
            };
            let _ = tx.send(r);
            ctx.request_repaint_of(egui::ViewportId::ROOT);
            os::wake()
        });
    }
    pub fn check(&mut self, ctx: &egui::Context) {
        self.start(ctx, None)
    }
    pub fn tick(&mut self, ctx: &egui::Context, auto: bool, hidden: bool) {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(r) => {
                    self.state = r.unwrap_or_else(State::Failed);
                    self.rx = None;
                    ctx.request_repaint()
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.state = State::Failed(Failure::Network);
                    self.rx = None
                }
                Err(_) => {}
            }
        }
        if auto && self.rx.is_none() && !matches!(self.state, State::Ready(_)) {
            let delay = self.due.saturating_duration_since(Instant::now());
            if delay.is_zero() {
                self.check(ctx)
            } else if hidden {
                os::wake_after(delay.as_millis().min(u32::MAX as u128) as u32)
            } else {
                ctx.request_repaint_after(delay)
            }
        }
    }
    pub fn available(&self) -> Option<&Version> {
        match &self.state {
            State::Offered(o) => Some(&o.version),
            State::Ready(p) => Some(&p.offer.version),
            _ => None,
        }
    }
    pub fn controls(&mut self, ui: &mut egui::Ui, en: bool) -> bool {
        ui.horizontal_wrapped(|ui| self.control_row(ui, en)).inner
    }

    fn control_row(&mut self, ui: &mut egui::Ui, en: bool) -> bool {
        let mut install = false;
        match &self.state {
            State::Checking => {
                ui.spinner();
                ui.label(t(en, "Проверяем GitHub…", "Checking GitHub…"));
            }
            State::Downloading(v) => {
                ui.spinner();
                ui.label(format!(
                    "{} {v}…",
                    t(en, "Загрузка Flick", "Downloading Flick")
                ));
            }
            State::Ready(p) => {
                let title = if p.offer.file.name == MSI {
                    t(en, "Запустить установщик", "Run installer")
                } else {
                    t(en, "Обновить и перезапустить", "Update and restart")
                };
                if ui
                    .button(format!("{title} · {}", p.offer.version))
                    .clicked()
                {
                    install=crate::confirm(t(en,"Сохраните временные фрагменты и содержимое полки. Flick закроется для обновления. Продолжить?","Save pins and shelf items first. Flick will close for the update. Continue?"));
                }
                if ui.button(t(en, "Отмена", "Cancel")).clicked() {
                    self.state = State::Idle;
                }
            }
            State::Offered(o) => {
                if ui
                    .button(format!(
                        "{} {}",
                        t(en, "Скачать обновление", "Download update"),
                        o.version
                    ))
                    .clicked()
                {
                    self.start(ui.ctx(), Some(o.clone()))
                }
            }
            _ => {
                if ui
                    .button(t(en, "Проверить на GitHub", "Check GitHub"))
                    .clicked()
                {
                    self.check(ui.ctx())
                }
                match self.state {
                    State::Current => {
                        ui.label(t(en, "Установлена последняя версия", "You’re up to date"));
                    }
                    State::Failed(f) => {
                        ui.colored_label(
                            ui.visuals().error_fg_color,
                            match f {
                                Failure::Network => t(
                                    en,
                                    "Нет ответа от GitHub. Повторите позже.",
                                    "GitHub unavailable. Try again later.",
                                ),
                                Failure::Invalid => t(
                                    en,
                                    "Проверка выпуска не пройдена",
                                    "Release verification failed",
                                ),
                                Failure::Disk => {
                                    t(en, "Не удалось сохранить файл", "Could not save the file")
                                }
                                Failure::Install => t(
                                    en,
                                    "Обновление не запущено. Проверьте права на папку.",
                                    "Could not start update. Check folder permissions.",
                                ),
                            },
                        );
                    }
                    _ => {}
                }
            }
        }
        install
    }
    pub fn install(&mut self) -> bool {
        let State::Ready(package) = std::mem::replace(&mut self.state, State::Idle) else {
            return false;
        };
        match package.install() {
            Ok(()) => true,
            Err(e) => {
                self.state = State::Failed(e);
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Release {
        Release {
            tag_name: "v0.10.0".into(),
            draft: false,
            prerelease: false,
            assets: vec![Asset {
                name: PORTABLE.into(),
                browser_download_url: format!("{DOWNLOAD}/v0.10.0/{PORTABLE}"),
                size: 3,
                digest: Some(format!("sha256:{:x}", Sha256::digest(b"abc"))),
                state: "uploaded".into(),
            }],
        }
    }
    #[test]
    fn stable_upgrade_only() {
        assert!(parse(sample(), "0.9.9", false).unwrap().is_some());
        for v in ["0.10.0", "1.0.0"] {
            assert!(parse(sample(), v, false).unwrap().is_none())
        }
        assert!(parse(sample(), "0.1.0", true).is_err());
        let mut draft = sample();
        draft.draft = true;
        assert!(parse(draft, "0.1.0", false).is_err());
        let mut preview = sample();
        preview.prerelease = true;
        assert!(parse(preview, "0.1.0", false).is_err());
    }
    #[test]
    fn rejects_untrusted_assets() {
        for bad in [
            "https://example.org/Flick.exe",
            "https://github.com/SheraInf/Flick/releases/download/v0.10.0/a.exe",
            "https://github.com/SheraInf/Flick/releases/download/v1.0.0/Flick.exe",
        ] {
            let mut release = sample();
            release.assets[0].browser_download_url = bad.into();
            assert!(parse(release, "0.1.0", false).is_err())
        }
        assert!(allowed_redirect(
            "https://release-assets.githubusercontent.com/x"
        ));
        assert!(!allowed_redirect(
            "https://release-assets.githubusercontent.com.evil.test/x"
        ));
        assert!(!allowed_redirect(
            "http://objects.githubusercontent.com/test"
        ));
        let mut missing = sample();
        missing.assets[0].digest = None;
        assert!(parse(missing, "0.1.0", false).is_err())
    }
    #[test]
    fn rejects_modified_or_incomplete_file() {
        let file = &sample().assets[0];
        assert!(verify(file, &b"abc"[..], std::io::sink()).is_ok());
        for s in ["ab", "abcd", "abd"] {
            assert!(verify(file, s.as_bytes(), std::io::sink()).is_err())
        }
    }
    #[test]
    #[ignore = "requires published GitHub release and explicit network access"]
    fn github_download() {
        for installed in [false, true] {
            let offer = latest("0.0.0", installed).unwrap().unwrap();
            println!("{} {} {}", offer.version, offer.file.name, offer.file.size);
            let p = download(offer).unwrap();
            assert!(p.path.is_file());
        }
    }
}
