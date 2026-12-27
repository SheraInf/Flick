use super::*;
use engine::validate;

fn block(kind: &str, arg: &str) -> Block {
    Block {
        kind: kind.into(),
        arg: arg.into(),
    }
}

#[test]
fn templates_are_typed() {
    let settings = Settings::default();
    let exe = std::env::current_exe().unwrap();
    let mut webp = template("webp", &settings);
    let mut work = template("work", &settings);
    assert!(validate(&template("ocr", &settings).blocks, &settings).is_ok());
    assert!(validate(&webp.blocks, &settings).is_err());
    webp.blocks.last_mut().unwrap().arg = exe.parent().unwrap().to_string_lossy().into_owned();
    assert!(validate(&webp.blocks, &settings).is_ok());
    assert!(validate(&work.blocks, &settings).is_err());
    for b in &mut work.blocks {
        if b.kind == "launch" {
            b.arg = exe.to_string_lossy().into_owned();
        }
    }
    assert!(validate(&work.blocks, &settings).is_ok());
}

#[test]
fn reject_unsafe_and_incomplete_plans() {
    let settings = Settings::default();
    let launch = std::env::current_exe().unwrap();
    for blocks in [
        vec![],
        vec![block("shell", "echo test")],
        vec![block("launch", &format!("{} /arg", launch.display()))],
        vec![block("launch", r"\\host\share\app.exe")],
        vec![block("launch", r"C:\..\Windows\notepad.exe")],
        vec![block("image", ""), block("save", r"\\host\share")],
        vec![block("text", ""), block("ocr", ""), block("copy", "")],
        vec![block("image", ""), block("json", ""), block("copy", "")],
        vec![block("image", ""), block("resize", "0"), block("copy", "")],
        vec![block("text", ""), block("layout", "")],
        vec![block("image", ""), block("webp", ""), block("copy", "")],
        vec![block("profile", "unknown")],
        vec![block("arrange", "")],
        vec![block("volume", "101")],
        vec![block("notify", ""); 65],
    ] {
        assert!(validate(&blocks, &settings).is_err());
    }
}

#[test]
fn webp_resize_roundtrip() {
    let input = image::RgbaImage::from_pixel(4, 2, image::Rgba([38, 255, 25, 128]));
    let image = engine::resize(&input, 8).unwrap();
    let encoded = engine::webp(&image).unwrap();
    assert_eq!(&encoded[8..12], b"WEBP");
    assert_eq!(
        image::load_from_memory(&encoded).unwrap().into_rgba8(),
        image
    );
    assert_eq!(image.dimensions(), (8, 4));
}

#[test]
fn save_bindings() {
    let mut settings = Settings::default();
    let mut edit = Editor::open(template("ocr", &settings), &settings);
    edit.flow.hotkey = "Space".into();
    assert!(edit.validate(&settings).is_err());
    edit.flow.hotkey = "Ctrl+Shift+E".into();
    edit.sector = Some(3);
    edit.gesture = Some(6);
    assert!(edit.validate(&settings).is_ok());
    edit.save(&mut settings);
    assert_eq!(settings.flows.len(), 1);
    let id = &settings.flows[0].id;
    assert_eq!(&settings.profiles[0].items[3], id);
    assert_eq!(settings.directions["W"], *id);
    assert!(settings.mouse);
}
