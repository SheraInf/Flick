use image::{imageops, RgbaImage};
use windows::{
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

fn choose(ru: String, en: String) -> String {
    if crate::words::lookup(&en, true).is_some() && crate::words::lookup(&ru, false).is_none() {
        return en;
    }
    let lost_letters = en.chars().all(char::is_alphabetic)
        && ru.chars().all(char::is_alphabetic)
        && en.chars().count() > ru.chars().count()
        && (en.chars().all(char::is_uppercase) || en.chars().skip(1).all(char::is_lowercase));
    if !en.is_empty() && (!ru.chars().any(|c| matches!(c, 'А'..='я' | 'Ё' | 'ё')) || lost_letters)
    {
        en
    } else {
        ru
    }
}

// Windows OCR often returns no lines at all for a tight 10–16 px selection.
// Only sample inside the selected rectangle, never adjacent screen content.
fn prepare(image: &RgbaImage, limit: u32, scale: u32, contrast: bool) -> Option<RgbaImage> {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 || h > 180 || w > limit.saturating_sub(64) {
        return None;
    }
    let k = (limit.saturating_sub(64) / w.max(h)).min(match h {
        0..=40 => scale,
        41..=72 => 3,
        _ => 2,
    });
    if k == 0 {
        return None;
    }
    let gray = imageops::grayscale(image);
    let border = (0..w)
        .flat_map(|x| [gray[(x, 0)][0], gray[(x, h - 1)][0]])
        .chain((0..h).flat_map(|y| [gray[(0, y)][0], gray[(w - 1, y)][0]]));
    let dark = border.map(u32::from).sum::<u32>() < 256 * (w + h);
    let mut pixels = imageops::resize(&gray, w * k, h * k, imageops::FilterType::Lanczos3);
    if dark {
        imageops::invert(&mut pixels)
    }
    let mut out = RgbaImage::from_pixel(w * k + 64, h * k + 64, image::Rgba([255; 4]));
    for (x, y, p) in pixels.enumerate_pixels() {
        let v = if contrast {
            ((p[0] as i32 - 180) * 4 + 128).clamp(0, 255) as u8
        } else {
            p[0]
        };
        out.put_pixel(x + 32, y + 32, image::Rgba([v, v, v, 255]));
    }
    Some(out)
}

fn read(image: &RgbaImage, lang: &str) -> windows::core::Result<Option<String>> {
    let limit = OcrEngine::MaxImageDimension()?;
    let long = image.width().max(image.height());
    let scaled;
    let img = if long > limit {
        let dim = |n: u32| ((n as u64 * limit as u64 / long as u64) as u32).max(1);
        scaled = imageops::resize(
            image,
            dim(image.width()),
            dim(image.height()),
            imageops::FilterType::Triangle,
        );
        &scaled
    } else {
        image
    };
    let mut bgra = img.as_raw().clone();
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let writer = DataWriter::new()?;
    writer.WriteBytes(&bgra)?;
    let buffer = writer.DetachBuffer()?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        img.width() as i32,
        img.height() as i32,
        BitmapAlphaMode::Ignore,
    )?;
    let languages = OcrEngine::AvailableRecognizerLanguages()?;
    let mut texts = [String::new(), String::new()];
    let mut installed = false;
    for (idx, code) in ["ru", "en"].iter().enumerate() {
        if matches!(lang, "ru" | "en") && *code != lang {
            continue;
        }
        for i in 0..languages.Size()? {
            let language = languages.GetAt(i)?;
            if !language
                .LanguageTag()?
                .to_string()
                .split('-')
                .next()
                .unwrap_or("")
                .eq_ignore_ascii_case(code)
            {
                continue;
            }
            let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) else {
                continue;
            };
            let result = engine.RecognizeAsync(&bitmap)?.get()?;
            let lines = result.Lines()?;
            let mut text = String::new();
            for j in 0..lines.Size()? {
                if j != 0 {
                    text.push_str("\r\n");
                }
                text.push_str(&lines.GetAt(j)?.Text()?.to_string());
            }
            installed = true;
            texts[idx] = text.trim().to_owned();
            break;
        }
    }
    let [ru, en] = texts;
    Ok(installed.then(|| choose(ru, en)))
}

pub fn ocr(image: &RgbaImage, lang: &str) -> Result<String, String> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                RoUninitialize();
            }
        }
    }
    // A caller might already be in a UI apartment. Run asynchronous OCR on
    // a dedicated MTA thread in that case to avoid blocking WinRT callbacks.
    let Ok(()) = (unsafe { RoInitialize(RO_INIT_MULTITHREADED) }) else {
        return std::thread::scope(|s| {
            s.spawn(|| {
                unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
                let _guard = Apartment;
                run(image, lang)
            })
            .join()
            .map_err(|_| "Windows OCR")?
        });
    };
    let _guard = Apartment;
    run(image, lang)
}
fn known(text: &str) -> bool {
    [true, false]
        .into_iter()
        .any(|ru| crate::words::lookup(text, ru).is_some())
}
fn run(image: &RgbaImage, lang: &str) -> Result<String, String> {
    let limit = OcrEngine::MaxImageDimension().map_err(|e| e.to_string())?;
    if let Some(scaled) = prepare(image, limit, 3, false) {
        let first = read(&scaled, lang).ok().flatten().unwrap_or_default();
        let small = image.height() <= 48 && image.width() <= 1024;
        // A high-contrast second pass can resolve thin strokes. Never rewrite
        // an OCR string using the dictionary; only rank real OCR candidates.
        if small && (first.is_empty() || (first.split_whitespace().count() > 1 && !known(&first))) {
            if let Some(second) = prepare(image, limit, 4, true) {
                if let Ok(Some(text)) = read(&second, lang) {
                    if !text.is_empty() && (first.is_empty() || known(&text)) {
                        return Ok(text);
                    }
                }
            }
        }
        if !first.is_empty() {
            return Ok(first);
        }
        if small {
            if let Some(last) = prepare(image, limit, 5, false) {
                if let Ok(Some(text)) = read(&last, lang) {
                    if !text.is_empty() {
                        return Ok(text);
                    }
                }
            }
        }
    }
    read(image, lang)
        .map_err(|e| format!("Windows OCR · {}", e.code()))?
        .ok_or_else(|| "Установите пакет OCR Windows / Install Windows OCR (RU, EN)".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::native::Surface;

    fn synthetic_ocr(text: &str, lang: &str) {
        let mut frame = Surface::new(660, 120).unwrap();
        frame.pixels().fill(255);
        frame.text(32, 24, 50, 0, text);
        let image = frame.image([0, 0, frame.w, frame.h]);
        let result = ocr(&image, lang).expect("Installed Windows OCR language");
        assert_eq!(result.to_lowercase(), text.to_lowercase());
    }

    #[test]
    #[ignore = "Requires the Windows English OCR language pack"]
    fn windows_ocr_english() {
        synthetic_ocr("Hello world", "en");
    }

    #[test]
    #[ignore = "Requires the Windows Russian OCR language pack"]
    fn windows_ocr_russian() {
        synthetic_ocr("Привет мир", "ru");
    }

    #[test]
    #[ignore = "Requires EN and RU Windows OCR"]
    fn windows_ocr_tight_crops() {
        let mut failures = Vec::new();
        for (word, size, dark) in [
            ("Hello", 12, true),
            ("Open", 14, false),
            ("Save", 13, true),
            ("cat", 14, false),
            ("File", 14, true),
            ("Help", 14, false),
            ("hello world", 13, true),
            ("Привет", 12, false),
            ("Кот", 14, true),
            ("Новая папка", 14, false),
            ("Доброе утро", 13, true),
        ] {
            let mut f = Surface::new(300, 48).unwrap();
            let background = if dark { 24 } else { 253 };
            f.pixels().fill(background);
            f.text(5, 5, size, if dark { 0xf5f5f5 } else { 0x131313 }, word);
            let img = f.image([0, 0, 300, 48]);
            let mut bounds = [300, 48, 0, 0];
            for (x, y, p) in img.enumerate_pixels() {
                if p[0] != background {
                    bounds[0] = bounds[0].min(x - 1);
                    bounds[1] = bounds[1].min(y - 1);
                    bounds[2] = bounds[2].max(x + 2);
                    bounds[3] = bounds[3].max(y + 2);
                }
            }
            let [x, y, r, b] = bounds;
            let crop = imageops::crop_imm(&img, x, y, r - x, b - y).to_image();
            let result = ocr(&crop, "auto").unwrap();
            println!("{word} {:?} -> {result:?}", crop.dimensions());
            if result.to_lowercase() != word.to_lowercase() {
                failures.push(word)
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn bilingual_selection() {
        assert_eq!(choose("Я здесь".into(), "R 3necb".into()), "Я здесь");
        assert_eq!(choose("F1ick".into(), "Flick".into()), "Flick");
        assert_eq!(choose("".into(), "".into()), "");
        assert_eq!(choose("123".into(), "".into()), "123");
    }
}
