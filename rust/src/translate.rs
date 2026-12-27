use crate::{t, Settings};
use egui::{TextEdit, ViewportBuilder, ViewportId};
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use url::Url;

fn pack() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("Offline")
}
fn direction(ru: bool) -> &'static str {
    if ru {
        "en_ru"
    } else {
        "ru_en"
    }
}
fn installed(dir: &std::path::Path, ru: bool) -> bool {
    let p = dir.join(direction(ru));
    dir.join("python.exe").is_file()
        && p.join("model/model.bin").is_file()
        && p.join("sentencepiece.model").is_file()
}
fn offline(
    dir: &std::path::Path,
    text: String,
    ru: bool,
    cancel: &AtomicBool,
) -> Result<String, ()> {
    static SLOT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _slot = SLOT.lock().map_err(|_| ())?;
    if cancel.load(Ordering::Relaxed) || !installed(dir, ru) || text.chars().count() > 16000 {
        return Err(());
    }
    let mut child = Command::new(dir.join("python.exe"))
        .args([
            "-I",
            "-B",
            "-X",
            "utf8",
            "-c",
            include_str!("../../src/Extras/translate_local.py"),
            direction(ru),
        ])
        .current_dir(dir)
        .env("OPENBLAS_NUM_THREADS", "1")
        .env("OMP_NUM_THREADS", "2")
        .env("CT2_PACKED_GEMM", "0")
        .env("OMP_WAIT_POLICY", "PASSIVE")
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(if cfg!(test) {
            Stdio::inherit()
        } else {
            Stdio::null()
        })
        .spawn()
        .map_err(|_| ())?;
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let io = std::thread::spawn(move || {
        stdin.write_all(text.as_bytes())?;
        drop(stdin);
        let mut out = String::new();
        stdout.take(1024 * 1024).read_to_string(&mut out)?;
        Ok::<_, std::io::Error>(out)
    });
    let now = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(code)) if code.success() => return io.join().map_err(|_| ())?.map_err(|_| ()),
            Ok(None)
                if !cancel.load(Ordering::Relaxed) && now.elapsed() < Duration::from_secs(120) =>
            {
                std::thread::sleep(Duration::from_millis(25))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(());
            }
        }
    }
}
fn parse(endpoint: &str) -> Option<(Url, bool)> {
    let mut u = Url::parse(endpoint.trim()).ok()?;
    if !matches!(u.scheme(), "http" | "https")
        || u.password().is_some()
        || !u.username().is_empty()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return None;
    }
    let host = u.host_str()?.trim_end_matches('.');
    if matches!(
        host,
        "translate.yandex.ru" | "translate.yandex.com" | "translate.google.com"
    ) {
        return None;
    }
    let local = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
    if host == "localhost" {
        u.set_host(Some("127.0.0.1")).ok()?
    }
    let ollama = u.path() == "/api/generate";
    if (!local && (ollama || u.scheme() != "https"))
        || (!ollama && !u.path().ends_with("/translate"))
    {
        return None;
    }
    Some((u, ollama))
}
fn request(
    url: Url,
    ollama: bool,
    text: String,
    ru: bool,
    key: String,
    model: String,
) -> Result<String, ()> {
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(45))
        .tls_connector(Arc::new(native_tls::TlsConnector::new().map_err(|_| ())?))
        .build();
    let (src, dst) = if ru { ("en", "ru") } else { ("ru", "en") };
    let mut data = if ollama {
        json!({"model":model,"stream":false,"prompt":format!("Translate from {src} to {dst}. Return only the translation.\n{text}")})
    } else {
        json!({"q":text,"source":src,"target":dst,"format":"text"})
    };
    if !key.is_empty() && !ollama {
        data["api_key"] = Value::String(key)
    }
    let res = agent.post(url.as_str()).send_json(data).map_err(|_| ())?;
    if res.status() != 200 {
        return Err(());
    }
    let v: Value = serde_json::from_reader(res.into_reader().take(1024 * 1024)).map_err(|_| ())?;
    v[if ollama { "response" } else { "translatedText" }]
        .as_str()
        .map(str::to_owned)
        .ok_or(())
}
struct Job {
    rx: mpsc::Receiver<Result<String, ()>>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
#[derive(Default)]
pub struct Translator {
    open: bool,
    ru: bool,
    input: String,
    out: String,
    service: bool,
    key: String,
    job: Option<Job>,
    error: bool,
    position: Option<egui::Pos2>,
}
impl Translator {
    pub fn has_panel(&self) -> bool {
        self.open
    }
    pub fn show(&mut self, text: String, rect: [i32; 4]) {
        let ru = text.chars().filter(char::is_ascii_alphabetic).count()
            >= text
                .chars()
                .filter(|c| matches!(c, 'А'..='я' | 'Ё' | 'ё'))
                .count();
        let position = if rect == [0; 4] {
            None
        } else {
            Some(crate::screen_position(rect, 458., 520.))
        };
        *self = Self {
            open: true,
            input: text,
            ru,
            position,
            ..Default::default()
        }
    }
    fn start(&mut self, ctx: &egui::Context, s: &Settings) {
        let service = if self.service {
            let Some((url, ollama)) = parse(&s.endpoint) else {
                return;
            };
            let msg = format!(
                "{}\n\n{}\n\n{} {}",
                t(
                    s.en,
                    "Отправить текст этому сервису один раз?",
                    "Send this text to the service once?"
                ),
                url,
                self.input.chars().count(),
                t(s.en, "симв.", "characters")
            );
            if !crate::confirm(&msg) {
                return;
            }
            Some((url, ollama, self.key.clone(), s.model.clone()))
        } else {
            None
        };
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.job = Some(Job {
            rx,
            cancel: cancel.clone(),
        });
        self.out.clear();
        self.error = false;
        let ctx = ctx.clone();
        let ru = self.ru;
        let text = self.input.clone();
        std::thread::spawn(move || {
            let result = if let Some((url, ollama, key, model)) = service {
                request(url, ollama, text, ru, key, model)
            } else {
                offline(&pack(), text, ru, &cancel)
            };
            let _ = tx.send(result);
            ctx.request_repaint_of(ViewportId::ROOT);
            crate::os::wake();
        });
    }
    pub fn ui(&mut self, ctx: &egui::Context, s: &mut Settings) {
        if !self.open {
            return;
        }
        let en = s.en;
        if let Some(job) = &self.job {
            if let Ok(res) = job.rx.try_recv() {
                self.job = None;
                self.error = res.as_ref().map_or(true, |s| s.trim().is_empty());
                self.out = res.unwrap_or_default()
            }
        }
        let mut view = ViewportBuilder::default()
            .with_title(t(en, "Перевод · Flick", "Translate · Flick"))
            .with_inner_size([458., 510.])
            .with_min_inner_size([365., 420.])
            .with_always_on_top();
        if let Some(pos) = self.position {
            view = view.with_position(pos)
        }
        ctx.show_viewport_immediate(ViewportId::from_hash_of("translation"), view, |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) {
                *self = Self::default();
                return;
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(18))
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let busy = self.job.is_some();
                        ui.add_enabled_ui(!busy, |ui| {
                            ui.horizontal(|ui| {
                                ui.selectable_value(
                                    &mut self.service,
                                    false,
                                    t(en, "На устройстве", "On device"),
                                );
                                ui.selectable_value(
                                    &mut self.service,
                                    true,
                                    t(en, "Сервис", "Service"),
                                );
                                if ui
                                    .button(if self.ru { "EN → RU" } else { "RU → EN" })
                                    .clicked()
                                {
                                    self.ru = !self.ru;
                                    self.out.clear();
                                }
                            });
                            ui.add_space(8.);
                            if ui
                                .add(
                                    TextEdit::multiline(&mut self.input)
                                        .hint_text(t(en, "Текст для перевода", "Source text"))
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(5)
                                        .char_limit(16000),
                                )
                                .changed()
                            {
                                self.out.clear();
                                self.error = false
                            }
                            let valid = if self.service {
                                ui.label(t(
                                    en,
                                    "Адрес API LibreTranslate или локальной Ollama",
                                    "LibreTranslate or local Ollama API URL",
                                ));
                                ui.add(
                                    TextEdit::singleline(&mut s.endpoint)
                                        .desired_width(f32::INFINITY),
                                );
                                match parse(&s.endpoint) {
                                    Some((_, true)) => {
                                        ui.add(TextEdit::singleline(&mut s.model).hint_text(t(
                                            en,
                                            "Модель Ollama",
                                            "Ollama model",
                                        )));
                                        !s.model.trim().is_empty()
                                    }
                                    Some(_) => {
                                        ui.add(
                                            TextEdit::singleline(&mut self.key)
                                                .password(true)
                                                .hint_text(t(
                                                    en,
                                                    "Ключ API, если нужен",
                                                    "Optional API key",
                                                )),
                                        );
                                        true
                                    }
                                    None => {
                                        ui.label(t(
                                            en,
                                            "Нужен адрес API /translate или /api/generate",
                                            "Enter an API ending in /translate or /api/generate",
                                        ));
                                        false
                                    }
                                }
                            } else {
                                let ok = installed(&pack(), self.ru);
                                ui.weak(if ok {
                                    t(
                                        en,
                                        "Без интернета · Текст остаётся на компьютере",
                                        "Offline · Text stays on this computer",
                                    )
                                } else {
                                    t(
                                        en,
                                        "Установите пакет Offline рядом с Flick.exe",
                                        "Install the Offline pack next to Flick.exe",
                                    )
                                });
                                ok
                            };
                            if ui
                                .add_enabled(
                                    valid
                                        && !self.input.trim().is_empty()
                                        && self.input.chars().count() <= 16000,
                                    egui::Button::new(t(en, "Перевести", "Translate")),
                                )
                                .clicked()
                            {
                                self.start(ctx, s)
                            }
                        });
                        if busy {
                            ui.spinner();
                        }
                        if self.error {
                            ui.colored_label(
                                ui.visuals().error_fg_color,
                                t(
                                    en,
                                    "Перевести не удалось. Проверьте модель или адрес API.",
                                    "Translation failed. Check the model or API URL.",
                                ),
                            );
                        }
                        if !self.out.is_empty() {
                            ui.add(
                                TextEdit::multiline(&mut self.out.as_str())
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(6),
                            );
                            if ui.button(t(en, "Скопировать", "Copy")).clicked() {
                                self.error = crate::capture::copy_text(&self.out).is_err();
                            }
                        }
                    });
                });
        });
    }
}
#[test]
fn endpoint_policy() {
    for s in [
        "https://translate.yandex.ru/translator",
        "http://example.org/translate",
        "https://example.org/api/generate",
        "http://localhost@evil.test/translate",
        "https://api.example.org/translate?key=x",
    ] {
        assert!(parse(s).is_none())
    }
    assert!(parse("http://localhost:11434/api/generate").unwrap().1);
    assert!(parse("https://example.org/translate").is_some());
}
#[test]
#[ignore = "requires optional Offline language pack"]
fn real_models() {
    let path = std::env::current_dir()
        .unwrap()
        .parent()
        .unwrap()
        .join("dist/Rust/Offline");
    for (ru, text) in [(true, "Hello, how are you?"), (false, "Доброе утро!")] {
        let started = Instant::now();
        let out = offline(&path, text.into(), ru, &AtomicBool::new(false)).unwrap();
        println!("{out} {:?}", started.elapsed());
        assert!(out.chars().any(|ch| if ru {
            matches!(ch, 'А'..='я')
        } else {
            ch.is_ascii_alphabetic()
        }));
    }
}
