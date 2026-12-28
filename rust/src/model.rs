use crate::t;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
pub const TOOLS: &[(&str, &str, &str, &str, &str, &str)] = &[
    (
        "text",
        "scan-text",
        "Текст",
        "Text",
        "Распознать текст с экрана",
        "Recognize text on screen",
    ),
    (
        "pin",
        "pin",
        "Фрагмент",
        "Pin",
        "Закрепить область поверх окон",
        "Pin an area above other windows",
    ),
    (
        "color",
        "pipette",
        "Пипетка",
        "Color",
        "Скопировать цвет пикселя",
        "Copy a pixel color",
    ),
    (
        "qr",
        "qr-code",
        "Создать QR",
        "Create QR",
        "Показать ссылку или текст на телефоне",
        "Share a link or text with your phone",
    ),
    (
        "qr-scan",
        "scan-qr",
        "Считать QR",
        "Scan QR",
        "Считать QR-код с экрана",
        "Read a QR code on screen",
    ),
    (
        "shot",
        "camera",
        "Снимок",
        "Capture",
        "Скопировать область экрана",
        "Copy a screen region",
    ),
    (
        "palette",
        "palette",
        "Палитра",
        "Palette",
        "История и коллекции цветов",
        "Recent colors and saved palettes",
    ),
    (
        "settings",
        "settings",
        "Настройки",
        "Settings",
        "Настроить Flick",
        "Configure Flick",
    ),
    (
        "home",
        "house",
        "Главная",
        "Home",
        "Открыть Flick",
        "Open Flick",
    ),
    (
        "more",
        "layout-grid",
        "Ещё",
        "More",
        "Открыть вложенное меню",
        "Open submenu",
    ),
    (
        "shelf",
        "archive",
        "Полка",
        "Shelf",
        "Перенести файлы, картинки и текст",
        "Collect files, images and text",
    ),
    (
        "freeze",
        "snowflake",
        "Заморозка",
        "Freeze",
        "Остановить изображение и рисовать",
        "Freeze and annotate the screen",
    ),
    (
        "paste",
        "clipboard-paste",
        "Вставка",
        "Paste",
        "Обработать текст перед вставкой",
        "Transform text before pasting",
    ),
    (
        "translate",
        "languages",
        "Перевод",
        "Translate",
        "Распознать и перевести область",
        "Recognize and translate a region",
    ),
    (
        "quick",
        "zap",
        "Действия",
        "Actions",
        "Приложения, окна и звук",
        "Apps, windows and sound",
    ),
    (
        "commands",
        "command",
        "Поиск",
        "Search",
        "Найти инструмент или автоматизацию",
        "Find a tool or flow",
    ),
];
pub const DEFAULTS: [&str; 8] = [
    "text",
    "pin",
    "color",
    "shelf",
    "freeze",
    "paste",
    "translate",
    "quick",
];
pub const MORE: [&str; 8] = [
    "text", "pin", "color", "shot", "palette", "qr-scan", "settings", "home",
];
pub const DIRECTIONS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
pub fn items(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|x| x.to_string()).collect()
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Profile {
    pub name: String,
    pub apps: String,
    pub items: Vec<String>,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Block {
    pub kind: String,
    pub arg: String,
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Default)]
#[serde(default, rename_all = "PascalCase")]
pub struct Flow {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: usize,
    pub hotkey: String,
    pub blocks: Vec<Block>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub chord: String,
    pub en: bool,
    pub paused: bool,
    pub fullscreen: bool,
    pub auto_updates: bool,
    pub size: u32,
    pub threshold: u32,
    pub motion: bool,
    pub speed: f32,
    pub sound: bool,
    pub theme: String,
    pub compact: bool,
    pub accent: usize,
    pub opacity: u32,
    pub blur: u32,
    pub icons: HashMap<String, String>,
    pub tones: HashMap<String, usize>,
    pub ocr: String,
    pub colors: Value,
    pub links: Value,
    pub profiles: Vec<Profile>,
    pub current: usize,
    pub flows: Vec<Flow>,
    pub mouse: bool,
    pub directions: HashMap<String, String>,
    pub favorites: Vec<String>,
    pub onboarded: bool,
    pub endpoint: String,
    pub model: String,
    #[serde(skip)]
    pub light: bool,
    #[serde(skip)]
    pub gestures: HashMap<String, String>,
    #[serde(skip)]
    pub shortcuts: HashMap<String, String>,
}
impl Default for Settings {
    fn default() -> Self {
        let profile = |name: &str, ids: &[&str]| Profile {
            name: name.to_owned(),
            items: items(ids),
            ..Default::default()
        };
        Self {
            chord: "Alt+Space".into(),
            en: false,
            paused: false,
            fullscreen: false,
            auto_updates: false,
            size: 320,
            threshold: 52,
            motion: true,
            speed: 1.,
            sound: false,
            theme: "dark".into(),
            compact: false,
            accent: 0,
            opacity: 96,
            blur: 55,
            icons: HashMap::new(),
            tones: HashMap::new(),
            ocr: "auto".into(),
            colors: serde_json::json!({}),
            links: serde_json::json!([]),
            profiles: vec![
                profile("@default", &DEFAULTS),
                profile(
                    "Графика",
                    &[
                        "color", "palette", "pin", "shelf", "freeze", "shot", "text", "more",
                    ],
                ),
                profile(
                    "Текст",
                    &["text", "translate", "paste", "shelf", "shot", "quick"],
                ),
            ],
            current: 0,
            flows: vec![],
            mouse: false,
            directions: HashMap::new(),
            favorites: vec![],
            onboarded: false,
            endpoint: "http://127.0.0.1:5000/translate".into(),
            model: String::new(),
            light: false,
            gestures: HashMap::new(),
            shortcuts: HashMap::new(),
        }
    }
}
impl Settings {
    pub fn clean(&mut self) {
        self.size = self.size.clamp(270, 480);
        self.speed = self.speed.clamp(0.6, 1.8);
        self.threshold = self.threshold.clamp(20, 85);
        self.opacity = self.opacity.clamp(65, 100);
        self.blur = self.blur.min(100);
        self.accent = self.accent.min(4);
        if self.profiles.is_empty() {
            self.profiles = Self::default().profiles
        }
        self.profiles[0].name = "@default".into();
        self.current = self.current.min(self.profiles.len() - 1);
        self.flows.retain(|f| f.id.starts_with("flow-"));
        let ids = self.ids();
        for p in &mut self.profiles {
            // Retire only the old pin control, preserving all other sector positions.
            if let Some(replacement) = DEFAULTS
                .iter()
                .find(|id| !p.items.iter().any(|item| item == **id))
            {
                for slot in p.items.iter_mut().filter(|slot| *slot == "unlock") {
                    *slot = (*replacement).into();
                }
            }
            if !(3..=8).contains(&p.items.len()) || !p.items.iter().all(|x| ids.contains(x)) {
                p.items = items(&DEFAULTS)
            }
        }
        self.directions.retain(|_, v| ids.contains(v));
        let mut seen = std::collections::HashSet::new();
        self.favorites
            .retain(|id| Self::can_favorite(&ids, id) && seen.insert(id.clone()));
    }
    fn can_favorite(ids: &[String], id: &str) -> bool {
        matches!(id, "qr-image" | "type-translate")
            || (id != "commands" && ids.iter().any(|item| item == id))
    }
    pub fn favorite(&self, id: &str) -> bool {
        self.favorites.iter().any(|item| item == id)
    }
    pub fn toggle_favorite(&mut self, id: &str) {
        if self.favorite(id) {
            self.favorites.retain(|item| item != id);
        } else if Self::can_favorite(&self.ids(), id) {
            self.favorites.push(id.into());
        }
    }
    pub fn native(&self) -> Self {
        let mut s = self.clone();
        if s.mouse {
            s.gestures = s.directions.clone()
        }
        s.shortcuts = s
            .flows
            .iter()
            .filter(|f| !f.hotkey.is_empty())
            .map(|f| (f.hotkey.clone(), f.id.clone()))
            .collect();
        s
    }
    pub fn ids(&self) -> Vec<String> {
        DEFAULTS
            .iter()
            .chain(["qr", "qr-scan"].iter())
            .chain(["shot", "palette", "settings", "home"].iter())
            .chain(["more", "commands"].iter())
            .map(|x| x.to_string())
            .chain(self.flows.iter().map(|f| f.id.clone()))
            .collect()
    }
    pub fn profile(&self, i: usize) -> &str {
        if i == 0 {
            t(self.en, "Основной", "Default")
        } else {
            &self.profiles[i].name
        }
    }
    pub fn slots(&self, exe: &str, nested: bool) -> Vec<String> {
        if nested {
            return items(&MORE);
        }
        self.profiles
            .iter()
            .find(|p| {
                !exe.is_empty()
                    && p.apps
                        .split(',')
                        .any(|a| a.trim().eq_ignore_ascii_case(exe))
            })
            .unwrap_or(&self.profiles[self.current])
            .items
            .clone()
    }
    pub fn tool(&self, id: &str) -> (&str, &str, &str, Option<usize>) {
        if let Some(f) = self.flows.iter().find(|f| f.id == id) {
            return (
                &f.name,
                &f.icon,
                t(self.en, "Запустить цепочку", "Run flow"),
                Some(f.color),
            );
        }
        let &(_, icon, ru, en, rh, eh) = TOOLS.iter().find(|x| x.0 == id).unwrap_or(&TOOLS[0]);
        (
            t(self.en, ru, en),
            self.icons.get(id).map_or(icon, String::as_str),
            t(self.en, rh, eh),
            self.tones.get(id).copied(),
        )
    }
    pub fn tone(&self, i: usize) -> [u8; 4] {
        let rgb: u32 = if self.light {
            [0x6640BE, 0x115D9B, 0x066650, 0x974509, 0xAA2D5B]
        } else {
            [0xB9A0FF, 0x7DC5FF, 0x72DAB5, 0xFFB980, 0xFDA4BC]
        }[i.min(4)];
        [(rgb >> 16) as _, (rgb >> 8) as _, rgb as _, 255]
    }
}
#[test]
fn qr_actions_survive_profile_validation() {
    let mut settings = Settings::default();
    assert_eq!(settings.slots("", false), items(&DEFAULTS));
    settings.profiles[0].items = items(&["qr", "qr-scan", "text"]);
    settings.clean();
    assert_eq!(settings.slots("", false), items(&["qr", "qr-scan", "text"]));
    for id in ["qr", "qr-scan"] {
        assert!(crate::wheel::names().contains(&settings.tool(id).1));
    }
}

#[test]
fn context_switch() {
    let mut s = Settings::default();
    s.profiles[1].apps = "A.exe, PAINT.EXE".into();
    assert_eq!(s.slots("paint.exe", false)[0], "color");
    assert_eq!(s.slots("", false), items(&DEFAULTS));
    assert_eq!(s.slots("A.exe", true), items(&MORE));
}

#[test]
fn old_pin_control_keeps_other_slots() {
    let mut s = Settings::default();
    s.profiles[0].items = items(&["pin", "unlock", "qr", "text"]);
    s.directions.insert("N".into(), "unlock".into());
    s.clean();
    assert_eq!(s.slots("", false), items(&["pin", "color", "qr", "text"]));
    assert!(s.directions.is_empty());
    assert!(!s.ids().iter().any(|id| id == "unlock"));
    assert_eq!(s.ids().len(), TOOLS.len());
}
