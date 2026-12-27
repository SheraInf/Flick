use image::{imageops, RgbaImage};
use windows::{
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

fn choose(ru: String, en: String) -> String {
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
fn run(image: &RgbaImage, lang: &str) -> Result<String, String> {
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
    fn bilingual_selection() {
        assert_eq!(choose("Я здесь".into(), "R 3necb".into()), "Я здесь");
        assert_eq!(choose("F1ick".into(), "Flick".into()), "Flick");
        assert_eq!(choose("".into(), "".into()), "");
        assert_eq!(choose("123".into(), "".into()), "123");
    }
}
