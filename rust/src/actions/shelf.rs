use super::{
    native, symbol, toast,
    transfer::{self, Bridge, Data, LIMIT, PIXELS},
    Tx,
};
use crate::{icon, t};
use egui::{self, Button, ColorImage, TextureHandle, Ui};
use std::{
    os::windows::fs::MetadataExt,
    path::Path,
    sync::mpsc::{self, Receiver, Sender},
};

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Pinned,
    File,
    Folder,
    Text,
    Link,
    Image,
}
use Group::*;

struct Item {
    id: u64,
    data: Data,
    kind: Group,
    caption: String,
    hint: String,
    pinned: bool,
    thumbnail: Option<TextureHandle>,
}

impl Item {
    fn new(id: u64, data: Data) -> Self {
        let (kind, caption, hint) = match &data {
            Data::Path(path) => {
                let full = path.to_string_lossy();
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy())
                    .unwrap_or_else(|| full.clone());
                let kind = if native::local(&full) && path.is_dir() {
                    Folder
                } else {
                    File
                };
                (kind, name.into_owned(), full.into_owned())
            }
            Data::Text(text) => {
                let hint: String = text.chars().take(1024).collect();
                let label = hint
                    .chars()
                    .take(160)
                    .collect::<String>()
                    .replace(['\r', '\n'], " ");
                let link = text.len() <= 8192 && super::quick::allowed("url", text.trim());
                (if link { Link } else { Text }, label, hint)
            }
            Data::Image(img) => {
                let name = format!("{} × {}", img.width(), img.height());
                (Image, name.clone(), name)
            }
        };
        Self {
            id,
            data,
            kind,
            caption,
            hint,
            pinned: false,
            thumbnail: None,
        }
    }
    fn group(&self) -> Group {
        if self.pinned {
            Pinned
        } else {
            self.kind
        }
    }
}

fn thumb(img: &image::RgbaImage) -> ColorImage {
    let scale = (img.width() as f32 / 256.)
        .max(img.height() as f32 / 176.)
        .max(1.);
    let w = (img.width() as f32 / scale).round().max(1.) as u32;
    let h = (img.height() as f32 / scale).round().max(1.) as u32;
    let pixels = image::imageops::thumbnail(img, w, h);
    ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels)
}

fn file_thumb(path: &Path) -> Option<ColorImage> {
    if !native::local(path.to_str()?) {
        return None;
    }
    let metadata = std::fs::symlink_metadata(path).ok()?;
    // Skip offline content and reparse points.
    if metadata.len() > 16 * 1024 * 1024 || metadata.file_attributes() & (0x1000 | 0x400) != 0 {
        return None;
    }
    let (w, h) = image::image_dimensions(path).ok()?;
    if w == 0 || h == 0 || w as u64 * h as u64 > PIXELS {
        return None;
    }
    let mut reader = image::ImageReader::open(path).ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(PIXELS * 8);
    limits.max_image_width = Some(w);
    limits.max_image_height = Some(h);
    reader.limits(limits);
    Some(thumb(&reader.decode().ok()?.into_rgba8()))
}

struct Loader {
    request: Sender<(u64, std::path::PathBuf)>,
    ready: Receiver<(u64, ColorImage)>,
}

impl Loader {
    fn start(ctx: egui::Context) -> Self {
        let (request, rx) = mpsc::channel::<(u64, std::path::PathBuf)>();
        let (tx, ready) = mpsc::sync_channel(4);
        std::thread::spawn(move || {
            for (id, path) in rx {
                if let Some(image) = file_thumb(&path) {
                    if tx.send((id, image)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            }
        });
        Self { request, ready }
    }
}

#[derive(Default)]
pub(super) struct Shelf {
    items: Vec<Item>,
    next_id: u64,
    loader: Option<Loader>,
    bridge: Option<Bridge>,
}

impl Shelf {
    pub fn detach(&mut self) {
        self.bridge = None;
    }
    fn size(&self) -> usize {
        self.items.iter().map(|it| it.data.size()).sum()
    }
    fn clear(&mut self) {
        self.items.retain(|it| it.pinned);
    }
    fn insert(&mut self, batch: Vec<Data>, ctx: &egui::Context) -> bool {
        if batch.is_empty()
            || batch.len() + self.items.len() > 256
            || self.size() + batch.iter().map(Data::size).sum::<usize>() > LIMIT
        {
            return false;
        }
        let mut entries = Vec::new();
        for data in batch {
            self.next_id += 1;
            let mut item = Item::new(self.next_id, data);
            match &item.data {
                Data::Path(path)
                    if item.kind == File
                        && path.extension().is_some_and(|ext| {
                            matches!(
                                ext.to_string_lossy().to_ascii_lowercase().as_str(),
                                "png" | "jpg" | "jpeg" | "bmp" | "gif" | "webp"
                            )
                        }) =>
                {
                    let loader = self
                        .loader
                        .get_or_insert_with(|| Loader::start(ctx.clone()));
                    let _ = loader.request.send((item.id, path.clone()));
                }
                Data::Image(img) => {
                    item.thumbnail =
                        Some(ctx.load_texture("shelf-image", thumb(img), Default::default()))
                }
                _ => {}
            }
            entries.push(item);
        }
        self.items.splice(0..0, entries);
        true
    }
    fn add(&mut self, batch: Option<Vec<Data>>, ctx: &egui::Context, en: bool, tx: &Tx) {
        match batch {
            Some(items) => {
                if !self.insert(items, ctx) {
                    toast(
                        tx,
                        t(
                            en,
                            "Лимит полки — 256 элементов, 256 МБ и 32 Мп на изображение",
                            "Shelf limit is 256 items, 256 MB and 32 MP per image",
                        ),
                    );
                }
            }
            None => toast(
                tx,
                t(
                    en,
                    "Нужен файл, папка, изображение или текст",
                    "Use a file, folder, image or text",
                ),
            ),
        }
    }
    pub fn ui(&mut self, ui: &mut Ui, title: &str, en: bool, tx: &Tx) {
        if self.bridge.is_none() {
            self.bridge = Bridge::attach(title, ui.ctx());
        }
        if let Some(batch) = self.bridge.as_ref().and_then(Bridge::take) {
            self.add(Some(batch), ui.ctx(), en, tx);
        }
        if let Some(loader) = &self.loader {
            for (id, img) in loader.ready.try_iter() {
                if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
                    item.thumbnail =
                        Some(ui.ctx().load_texture("shelf-file", img, Default::default()));
                }
            }
        }
        let paste = ui.input(|i| {
            i.events
                .iter()
                .any(|ev| matches!(ev, egui::Event::Paste(_)))
                || (i.modifiers.ctrl && i.key_pressed(egui::Key::V))
        });
        ui.horizontal(|ui| {
            if ui.button(t(en, "Из буфера", "Paste")).clicked() || paste {
                self.add(transfer::clipboard(), ui.ctx(), en, tx);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        self.items.iter().any(|it| !it.pinned),
                        Button::new(t(en, "Очистить", "Clear")),
                    )
                    .on_hover_text(t(
                        en,
                        "Убрать незакреплённые элементы",
                        "Remove unpinned items",
                    ))
                    .clicked()
                {
                    self.clear();
                }
            });
        });
        let hover = self.bridge.as_ref().is_some_and(Bridge::hover);
        if hover {
            ui.painter().rect_stroke(
                ui.available_rect_before_wrap(),
                10.,
                (1.5, ui.visuals().selection.stroke.color),
                egui::StrokeKind::Inside,
            );
        }
        if self.bridge.is_none() {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                t(en, "Перетаскивание недоступно", "Drag and drop unavailable"),
            );
        } else if self.items.is_empty() {
            ui.add_space((ui.available_height() / 2. - 40.).max(0.));
            ui.vertical_centered(|ui| {
                icon(ui, "layers", 28., ui.visuals().weak_text_color());
                ui.weak(t(
                    en,
                    "Перетащите сюда файлы, текст или изображение",
                    "Drop files, text or an image here",
                ));
            });
        }
        let mut remove = None;
        let mut pin = None;
        egui::ScrollArea::vertical().show(ui,|ui|{
            for (group,ru,eng) in [(Pinned,"Закреплено","Pinned"),(File,"Файлы","Files"),(Folder,"Папки","Folders"),
                (Text,"Текст","Text"),(Link,"Ссылки","Links"),(Image,"Изображения","Images")]{
                let count=self.items.iter().filter(|it|it.group()==group).count();
                if count==0{continue;}
                ui.weak(format!("{}   {count}",t(en,ru,eng)));
                for item in self.items.iter().filter(|it|it.group()==group){
                    ui.push_id(item.id,|ui|ui.horizontal(|ui|{
                        if let Some(texture)=&item.thumbnail{
                            ui.add(egui::Image::new(texture).fit_to_exact_size(egui::vec2(26.,26.)).maintain_aspect_ratio(true));
                        }else{
                            let name=match item.kind{Folder=>"folder",Text=>"type",Link=>"link",Image=>"image",_=>"file-text"};
                            icon(ui,name,22.,ui.visuals().weak_text_color());
                        }
                        let response=ui.add_sized([(ui.available_width()-86.).max(24.),36.],
                            Button::new(&item.caption).truncate().sense(egui::Sense::click_and_drag()))
                            .on_hover_cursor(egui::CursorIcon::Grab).on_hover_ui(|ui|{
                                if let Some(texture)=&item.thumbnail{ui.image(texture);}
                                ui.set_max_width(320.);
                                ui.label(&item.hint);
                                ui.weak(t(en,"Перетащите или нажмите для копирования","Drag or click to copy"));
                            });
                        let drag=response.drag_started_by(egui::PointerButton::Primary);
                        if drag||response.clicked()||response.has_focus()&&ui.input(|i|i.modifiers.ctrl&&i.key_pressed(egui::Key::C)){
                            if matches!(&item.data,Data::Path(p) if native::local(&p.to_string_lossy())&&!p.exists()){
                                toast(tx,t(en,"Исходный файл или папка недоступны","Original file or folder unavailable"));
                            }else{
                                let ok=if drag{self.bridge.as_ref().is_some_and(|b|b.drag(&item.data))}else{item.data.copy()};
                                if !ok{toast(tx,t(en,"Не удалось передать данные","Could not transfer data"));}
                                else if !drag{toast(tx,t(en,"Скопировано","Copied"));}
                            }
                        }
                        let (name,label)=if item.pinned{("pin-off",t(en,"Открепить","Unpin"))}else{("pin",t(en,"Закрепить","Pin"))};
                        if symbol(ui,name,label).clicked(){pin=Some(item.id);}
                        if symbol(ui,"x",t(en,"Убрать с полки","Remove from shelf")).clicked()||
                            response.has_focus()&&ui.input(|i|i.key_pressed(egui::Key::Delete)){remove=Some(item.id);}
                    }));
                }
            }
        });
        if let Some(id) = remove {
            self.items.retain(|it| it.id != id);
        }
        if let Some(id) = pin {
            if let Some(item) = self.items.iter_mut().find(|it| it.id == id) {
                item.pinned = !item.pinned;
            }
        }
        if let Some(bridge) = &self.bridge {
            bridge.capacity(self.items.len(), self.size());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shelf_is_atomic_and_references_originals() {
        let mut shelf = Shelf::default();
        let ctx = egui::Context::default();
        let exe = std::env::current_exe().unwrap();
        assert!(shelf.insert(
            vec![
                Data::Path(exe.clone()),
                Data::Path(exe.parent().unwrap().to_owned())
            ],
            &ctx
        ));
        assert!(shelf.insert(vec![Data::Text("https://example.com".into())], &ctx));
        assert!(
            shelf.items[0].kind == Link
                && shelf.items[1].kind == File
                && shelf.items[2].kind == Folder
        );
        shelf.items[0].pinned = true;
        assert!(!shelf.insert((0..254).map(|_| Data::Text("x".into())).collect(), &ctx));
        assert_eq!(shelf.items.len(), 3);
        shelf.clear();
        assert_eq!(shelf.items.len(), 1);
        assert!(exe.exists());
    }
}
