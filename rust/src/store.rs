use crate::model::*;
use std::{
    collections::HashMap,
    ffi::{CStr, CString},
    path::Path,
    ptr::null_mut,
};
type Ptr = *mut std::ffi::c_void;
#[link(name = "winsqlite3", kind = "raw-dylib")]
extern "C" {
    fn sqlite3_open_v2(path: *const i8, db: *mut Ptr, flags: i32, vfs: Ptr) -> i32;
    fn sqlite3_close(db: Ptr) -> i32;
    fn sqlite3_busy_timeout(db: Ptr, ms: i32) -> i32;
    fn sqlite3_prepare_v2(db: Ptr, sql: *const i8, len: i32, stmt: *mut Ptr, tail: Ptr) -> i32;
    fn sqlite3_step(stmt: Ptr) -> i32;
    fn sqlite3_finalize(stmt: Ptr) -> i32;
    fn sqlite3_column_text(stmt: Ptr, i: i32) -> *const i8;
    fn sqlite3_bind_text(stmt: Ptr, i: i32, p: *const i8, len: i32, destructor: Ptr) -> i32;
}
pub struct Db(Ptr);
impl Drop for Db {
    fn drop(&mut self) {
        unsafe {
            sqlite3_close(self.0);
        }
    }
}
struct Statement(Ptr);
impl Drop for Statement {
    fn drop(&mut self) {
        unsafe {
            sqlite3_finalize(self.0);
        }
    }
}
impl Db {
    fn open(path: &Path, read_only: bool) -> Result<Self, ()> {
        let name = CString::new(path.to_str().ok_or(())?).map_err(|_| ())?;
        let mut db = Self(null_mut());
        unsafe {
            if sqlite3_open_v2(
                name.as_ptr(),
                &mut db.0,
                if read_only { 1 } else { 6 },
                null_mut(),
            ) != 0
            {
                return Err(());
            }
            sqlite3_busy_timeout(db.0, 600);
        }
        Ok(db)
    }
    fn query(&self, sql: &CStr, param: Option<&str>) -> Result<HashMap<String, String>, ()> {
        let mut stmt = Statement(null_mut());
        let mut map = HashMap::new();
        unsafe {
            if sqlite3_prepare_v2(self.0, sql.as_ptr(), -1, &mut stmt.0, null_mut()) != 0 {
                return Err(());
            }
            if let Some(s) = param {
                if sqlite3_bind_text(stmt.0, 1, s.as_ptr().cast(), s.len() as i32, null_mut()) != 0
                {
                    return Err(());
                }
            }
            let field = |i| {
                let p = sqlite3_column_text(stmt.0, i);
                if p.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(p).to_string_lossy().into_owned()
                }
            };
            loop {
                match sqlite3_step(stmt.0) {
                    100 => {
                        map.insert(field(0), field(1));
                    }
                    101 => return Ok(map),
                    _ => return Err(()),
                }
            }
        }
    }
    pub fn init(base: &Path) -> Result<(Self, Settings), ()> {
        let dir = base.join("Rust");
        std::fs::create_dir_all(&dir).map_err(|_| ())?;
        let db = Self::open(&dir.join("flick.db"), false)?;
        db.query(
            c"CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT NOT NULL)",
            None,
        )?;
        let rows = db.query(c"SELECT key,value FROM settings WHERE key='v1'", None)?;
        let mut s = if let Some(json) = rows.get("v1") {
            serde_json::from_str(json).map_err(|_| ())?
        } else if base.join("flick.db").exists() {
            let old = Self::open(&base.join("flick.db"), true)?;
            migrate(old.query(c"SELECT key,value FROM settings", None)?)
        } else {
            Settings::default()
        };
        s.clean();
        if rows.is_empty() {
            db.save(&s)?;
        }
        Ok((db, s))
    }
    pub fn save(&self, s: &Settings) -> Result<(), ()> {
        let data = serde_json::to_string(s).map_err(|_| ())?;
        self.query(
            c"INSERT OR REPLACE INTO settings VALUES ('v1',?)",
            Some(&data),
        )
        .map(|_| ())
    }
}
fn migrate(old: HashMap<String, String>) -> Settings {
    let mut s = Settings::default();
    let get = |k: &str| old.get(k).map(String::as_str).unwrap_or("");
    s.en = get("lang") == "en";
    s.compact = get("style") == "compact";
    s.onboarded = get("onboarded") == "1";
    s.mouse = get("mouse") == "1";
    s.sound = get("sound") == "1";
    s.motion = get("motion") != "0";
    s.fullscreen = get("fullscreen") == "1";
    s.speed = get("speed").parse::<f32>().unwrap_or(100.) / 100.;
    for (k, v) in [
        ("chord", &mut s.chord),
        ("theme", &mut s.theme),
        ("ocrLanguage", &mut s.ocr),
        ("translationEndpoint", &mut s.endpoint),
        ("translationModel", &mut s.model),
    ] {
        if !get(k).is_empty() {
            *v = get(k).into()
        }
    }
    macro_rules! number {($($key:literal=>$field:ident),*)=>{$(if let Ok(n)=get($key).parse(){s.$field=n;})*}}
    number!("size"=>size,"threshold"=>threshold,"profile"=>current,"accent"=>accent,"opacity"=>opacity,"blur"=>blur);
    macro_rules! json {($($key:literal=>$field:ident),*)=>{$(if let Ok(v)=serde_json::from_str(get($key)){s.$field=v;})*}}
    json!("profiles"=>profiles,"colors"=>colors,"quick-links"=>links,"gestures"=>directions,"flows"=>flows);
    for id in s.ids() {
        let icon = get(&format!("icon.{id}"));
        if !icon.is_empty() {
            s.icons.insert(id.clone(), icon.into());
        }
        if let Ok(n) = get(&format!("tone.{id}")).parse() {
            s.tones.insert(id, n);
        }
    }
    s
}
#[test]
fn roundtrip() {
    let path = std::env::temp_dir().join(format!("flick-test-{}-Б", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    let legacy = Db::open(&path.join("flick.db"), false).unwrap();
    legacy
        .query(
            c"CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL)",
            None,
        )
        .unwrap();
    legacy
        .query(c"INSERT INTO settings VALUES('size','410')", None)
        .unwrap();
    let (db, mut s) = Db::init(&path).unwrap();
    assert_eq!(s.size, 410);
    s.size = 305;
    s.toggle_favorite("type-translate");
    s.toggle_favorite("pin");
    s.profiles[0].apps = "кисть.exe".into();
    db.save(&s).unwrap();
    drop(db);
    assert!(Db::init(&path).unwrap().1 == s);
    assert_eq!(
        legacy
            .query(c"SELECT key,value FROM settings", None)
            .unwrap()["size"],
        "410"
    );
    drop(legacy);
    std::fs::remove_dir_all(path).unwrap();
}
