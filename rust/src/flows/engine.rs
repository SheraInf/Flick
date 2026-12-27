use super::{Block, Flow, Settings, Tx};
use crate::{actions, capture, t, Event};
use image::{ImageEncoder, RgbaImage};
use std::{
    fs::{File, OpenOptions},
    io::Write,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread::JoinHandle,
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{Storage::FileSystem::GetDriveTypeW, UI::WindowsAndMessaging::*};

pub(super) fn unique_id() -> String {
    format!(
        "{:x}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}

// Check each component before accessing its child. Reject junctions, device names,
// alternate streams, UNC paths, shell arguments and paths ambiguous in a confirmation.
fn local(path: &str, exe: bool) -> bool {
    let bytes = path.as_bytes();
    if bytes.len() < 3
        || !bytes[0].is_ascii_alphabetic()
        || &bytes[1..3] != b":\\"
        || path[3..].contains([':', '/', '"', '*', '?', '<', '>', '|'])
        || path
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    {
        return false;
    }
    if !matches!(
        unsafe { GetDriveTypeW([bytes[0] as u16, 58, 92, 0].as_ptr()) },
        2 | 3 | 6
    ) {
        return false;
    }
    let mut full = PathBuf::from(&path[..3]);
    if path.len() > 3 {
        for part in path[3..].split('\\') {
            if part.is_empty() || part.ends_with(['.', ' ']) {
                return false;
            }
            let base = part
                .split('.')
                .next()
                .unwrap_or("")
                .trim_end()
                .to_ascii_uppercase();
            if matches!(
                base.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) || ["COM", "LPT"].iter().any(|s| {
                base.strip_prefix(s)
                    .is_some_and(|tail| tail.len() == 1 && tail.as_bytes()[0].is_ascii_digit())
            }) {
                return false;
            }
            full.push(part);
            let Ok(meta) = std::fs::symlink_metadata(&full) else {
                return false;
            };
            if meta.file_attributes() & (0x400 | 0x1000) != 0 {
                return false;
            }
        }
    }
    if exe {
        full.extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("exe"))
            && full.is_file()
    } else {
        full.is_dir()
    }
}

fn number(text: &str, max: u32) -> Option<u32> {
    text.bytes()
        .all(|c| c.is_ascii_digit())
        .then(|| text.parse::<u32>().ok())
        .flatten()
        .filter(|n| *n <= max)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Empty,
    Text,
    Image,
    WebP,
}

pub(super) fn validate(blocks: &[Block], s: &Settings) -> Result<(), String> {
    let en = s.en;
    if !(1..=64).contains(&blocks.len()) {
        return Err(t(en, "Добавьте от 1 до 64 блоков", "Add 1 to 64 blocks").into());
    }
    let mut data = Kind::Empty;
    let (mut pending, mut launched) = (false, false);
    for (i, block) in blocks.iter().enumerate() {
        let a = block.arg.as_str();
        let k = block.kind.as_str();
        let error = |ru, eng| format!("{} {}. {}", t(en, "Блок", "Block"), i + 1, t(en, ru, eng));
        match k {
            "capture" | "image" | "text" => {
                if pending {
                    return Err(error(
                        "Сначала сохраните результат",
                        "Save or copy the previous result first",
                    ));
                }
                data = if k == "text" { Kind::Text } else { Kind::Image };
                pending = true;
            }
            "ocr" | "resize" | "webp" => {
                if data != Kind::Image {
                    return Err(error("Нужно изображение", "An image is required"));
                }
                if k == "resize" && number(a, 8192).unwrap_or(0) == 0 {
                    return Err(error(
                        "Ширина от 1 до 8192 пикселей",
                        "Width must be 1–8192 pixels",
                    ));
                }
                data = match k {
                    "ocr" => Kind::Text,
                    "webp" => Kind::WebP,
                    _ => Kind::Image,
                };
                pending = true;
            }
            "layout" | "plain" | "json" | "upper" | "lower" | "trim" | "lines" | "list"
            | "unique" => {
                if data != Kind::Text {
                    return Err(error("Нужен текст", "Text is required"));
                }
                pending = true;
            }
            "copy" | "save" => {
                if data == Kind::Empty {
                    return Err(error("Нет данных", "No input"));
                }
                if k == "copy" && data == Kind::WebP {
                    return Err(error("Сохраните WebP в папку", "Save WebP to a folder"));
                }
                if k == "save" && !local(a, false) {
                    return Err(error("Выберите локальную папку", "Choose a local folder"));
                }
                pending = false;
            }
            "notify" => {
                if a.chars().count() > 200 {
                    return Err(error("До 200 символов", "Use 200 characters or fewer"));
                }
            }
            "profile" => {
                if !s.profiles.iter().any(|p| p.name == a) {
                    return Err(error("Выберите профиль", "Choose an existing profile"));
                }
            }
            "launch" => {
                if !local(a, true) {
                    return Err(error(
                        "Выберите локальный файл EXE",
                        "Choose a local EXE file",
                    ));
                }
                launched = true;
            }
            "arrange" => {
                if !launched {
                    return Err(error("Сначала запустите приложение", "Launch an app first"));
                }
            }
            "volume" => {
                if number(a, 100).is_none() {
                    return Err(error("Громкость от 0 до 100", "Volume must be 0–100"));
                }
            }
            _ => return Err(error("Неизвестное действие", "Unknown action")),
        }
    }
    if pending {
        return Err(t(
            en,
            "Добавьте копирование или сохранение результата",
            "Add a copy or save block",
        )
        .into());
    }
    Ok(())
}

pub(super) fn confirm(en: bool, prompt: &str) -> bool {
    let text: Vec<_> = prompt.encode_utf16().chain([0]).collect();
    let title: Vec<_> = t(en, "Flick · Автоматизации", "Flick Flows")
        .encode_utf16()
        .chain([0])
        .collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_TOPMOST | MB_ICONQUESTION,
        ) == IDYES
    }
}

enum Output {
    Empty,
    Text(String),
    Image(RgbaImage),
    WebP(Vec<u8>),
}

fn check(w: u32, h: u32) -> bool {
    (1..=16383).contains(&w)
        && (1..=16383).contains(&h)
        && u64::from(w) * u64::from(h) <= 40_000_000
}

pub(super) fn resize(img: &RgbaImage, width: u32) -> Option<RgbaImage> {
    if !check(img.width(), img.height()) {
        return None;
    }
    let height = (img.height() * width + img.width() / 2) / img.width();
    if !check(width, height) {
        return None;
    }
    Some(image::imageops::resize(
        img,
        width,
        height,
        image::imageops::FilterType::Triangle,
    ))
}

pub(super) fn webp(img: &RgbaImage) -> Option<Vec<u8>> {
    if !check(img.width(), img.height()) {
        return None;
    }
    let mut bytes = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
        .write_image(
            img,
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .ok()?;
    Some(bytes)
}

fn save(folder: &str, output: &Output) -> Option<()> {
    if !local(folder, false) {
        return None;
    }
    let ext = match output {
        Output::Text(_) => "txt",
        Output::Image(_) => "png",
        Output::WebP(_) => "webp",
        Output::Empty => return None,
    };
    let path = Path::new(folder).join(format!("Flick-{}.{ext}", unique_id()));
    let mut file: File = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .ok()?;
    let ok = match output {
        Output::Text(s) => file.write_all(s.as_bytes()).is_ok(),
        Output::Image(img) => image::codecs::png::PngEncoder::new(&mut file)
            .write_image(
                img,
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgba8,
            )
            .is_ok(),
        Output::WebP(bytes) => file.write_all(bytes).is_ok(),
        Output::Empty => false,
    };
    (ok && file.flush().is_ok()).then_some(())
}

pub(super) struct Job {
    handle: JoinHandle<()>,
    reply: Sender<Option<RgbaImage>>,
}
impl Job {
    pub fn finished(&self) -> bool {
        self.handle.is_finished()
    }
    pub fn selected(&self, image: Option<RgbaImage>) {
        let _ = self.reply.send(image);
    }
}

struct Worker {
    ctx: egui::Context,
    tx: Tx,
    en: bool,
    lang: String,
    selection: Receiver<Option<RgbaImage>>,
}
impl Worker {
    fn send(&self, event: Event) -> bool {
        let ok = self.tx.send(event).is_ok();
        self.ctx.request_repaint_of(egui::ViewportId::ROOT);
        crate::os::wake();
        ok
    }
    fn execute(&self, flow: Flow) -> Result<(), String> {
        let en = self.en;
        let mut data = Output::Empty;
        let mut processes = Vec::new();
        for (index, block) in flow.blocks.into_iter().enumerate() {
            let error = format!(
                "{} {}",
                t(en, "Не удалось выполнить блок", "Could not run block"),
                index + 1
            );
            let a = block.arg.as_str();
            let kind = block.kind.as_str();
            let not_image = t(en, "Нужно изображение", "An image is required");
            let size_error = t(
                en,
                "Выберите меньшую область или другую ширину",
                "Choose a smaller area or a different width",
            );
            match kind {
                "capture" => {
                    if !self.send(Event::Run("flow".into(), 0)) {
                        return Ok(());
                    }
                    let Ok(Some(image)) = self.selection.recv() else {
                        return Ok(());
                    };
                    if !check(image.width(), image.height()) {
                        return Err(size_error.into());
                    }
                    data = Output::Image(image);
                }
                "text" => {
                    let text = arboard::Clipboard::new()
                        .and_then(|mut c| c.get_text())
                        .ok()
                        .filter(|v| !v.is_empty())
                        .ok_or(t(en, "В буфере нет текста", "Clipboard contains no text"))?;
                    data = Output::Text(text);
                }
                "image" => {
                    let image = arboard::Clipboard::new()
                        .and_then(|mut c| c.get_image())
                        .map_err(|_| {
                            t(
                                en,
                                "В буфере нет изображения",
                                "Clipboard contains no image",
                            )
                        })?;
                    let (w, h) = (image.width as u32, image.height as u32);
                    if !check(w, h) {
                        return Err(size_error.into());
                    }
                    data = Output::Image(
                        RgbaImage::from_raw(w, h, image.bytes.into_owned()).ok_or(not_image)?,
                    );
                }
                "ocr" | "resize" | "webp" => {
                    let Output::Image(img) = &data else {
                        return Err(not_image.into());
                    };
                    data = match kind {
                        "ocr" => {
                            let result = capture::ocr(img, &self.lang)?;
                            if result.is_empty() {
                                return Err(t(en, "Текст не найден", "No text found").into());
                            }
                            Output::Text(result)
                        }
                        "resize" => Output::Image(
                            resize(img, number(a, 8192).ok_or(error)?).ok_or(size_error)?,
                        ),
                        _ => Output::WebP(webp(img).ok_or(error)?),
                    };
                }
                "layout" | "plain" | "json" | "upper" | "lower" | "trim" | "lines" | "list"
                | "unique" => {
                    let Output::Text(text) = &data else {
                        return Err(error);
                    };
                    data =
                        Output::Text(actions::transform(kind, text).map_err(|_| {
                            t(en, "Проверьте синтаксис JSON", "Invalid JSON syntax")
                        })?);
                }
                "copy" => match &data {
                    Output::Text(s) => capture::copy_text(s)?,
                    Output::Image(img) => capture::copy_image(img)?,
                    _ => return Err(error),
                },
                "save" => save(a, &data).ok_or(error)?,
                "notify" => {
                    self.send(Event::Toast(if a.trim().is_empty() {
                        t(en, "Готово", "Done").into()
                    } else {
                        a.to_owned()
                    }));
                }
                "profile" => {
                    if !self.send(Event::Profile(a.into())) {
                        return Err(error);
                    }
                }
                "launch" => {
                    if !local(a, true) {
                        return Err(error);
                    }
                    // Pass the exact approved executable, never a shell or command line.
                    let process = std::process::Command::new(a)
                        .current_dir(Path::new(a).parent().ok_or(&error)?)
                        .spawn()
                        .map_err(|_| error)?;
                    processes.push(process);
                }
                "arrange" => {
                    actions::arrange(&processes.iter().map(|p| p.id()).collect::<Vec<_>>())
                        .map_err(|_| error)?
                }
                "volume" => actions::volume(number(a, 100).ok_or(&error)?).map_err(|_| error)?,
                _ => return Err(error),
            }
        }
        Ok(())
    }
}

pub(super) fn start(
    flow: Flow,
    s: &Settings,
    ctx: &egui::Context,
    tx: &Tx,
) -> Result<Option<Job>, String> {
    validate(&flow.blocks, s)?;
    let paths: Vec<_> = flow
        .blocks
        .iter()
        .filter(|b| b.kind == "launch")
        .map(|b| b.arg.as_str())
        .collect();
    if !paths.is_empty() {
        let prompt = t(
            s.en,
            "Открыть эти приложения?",
            "Launch these applications?",
        );
        if !confirm(s.en, &format!("{prompt}\n\n{}", paths.join("\n"))) {
            return Ok(None);
        }
    }
    let (reply, selection) = mpsc::channel();
    let worker = Worker {
        ctx: ctx.clone(),
        tx: tx.clone(),
        en: s.en,
        lang: s.ocr.clone(),
        selection,
    };
    let handle = std::thread::spawn(move || {
        if let Err(problem) = worker.execute(flow) {
            worker.send(Event::Toast(problem));
        }
    });
    Ok(Some(Job { handle, reply }))
}
