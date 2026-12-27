use image::{imageops, Rgba, RgbaImage};
use qrcode::{Color, QrCode};

// ISO QR quiet zone. Export whole modules so phone cameras see hard edges.
const MARGIN: usize = 4;

pub(super) fn encode(text: &str) -> Option<RgbaImage> {
    if text.trim().is_empty() || text.contains('\0') || text.len() > 7089 {
        return None;
    }
    let code = QrCode::new(text.as_bytes()).ok()?;
    let size = code.width() + 2 * MARGIN;
    let mut pixels = RgbaImage::from_pixel(size as u32, size as u32, Rgba([255; 4]));
    for y in 0..code.width() {
        for x in 0..code.width() {
            if code[(x, y)] == Color::Dark {
                pixels.put_pixel(
                    (x + MARGIN) as u32,
                    (y + MARGIN) as u32,
                    Rgba([0, 0, 0, 255]),
                );
            }
        }
    }
    Some(pixels)
}

pub(super) fn export(modules: &RgbaImage) -> RgbaImage {
    let side = modules.width() * (1024 / modules.width());
    imageops::resize(modules, side, side, imageops::FilterType::Nearest)
}

pub(super) fn decode(image: &RgbaImage) -> Vec<String> {
    let (w, h) = image.dimensions();
    if w < 21 || h < 21 {
        return Vec::new();
    }
    let mut found = Vec::new();
    // Pad tight selections. Try reversed contrast for codes on dark surfaces.
    let pad = 16;
    let (w, h) = (w as usize, h as usize);
    for inverted in [false, true] {
        let mut input =
            rqrr::PreparedImage::prepare_from_greyscale(w + 2 * pad, h + 2 * pad, |x, y| {
                if x < pad || y < pad || x >= w + pad || y >= h + pad {
                    return 255;
                }
                let [r, g, b, a] = image
                    .get_pixel((x - pad) as u32, (y - pad) as u32)
                    .0
                    .map(u32::from);
                let luma = (r * 77 + g * 150 + b * 29) >> 8;
                let gray = (255 - (255 - luma) * a / 255) as u8;
                if inverted {
                    255 - gray
                } else {
                    gray
                }
            });
        for grid in input.detect_grids() {
            if let Ok((_, payload)) = grid.decode() {
                if !payload.trim().is_empty()
                    && !payload.contains('\0')
                    && !found.contains(&payload)
                {
                    found.push(payload);
                }
            }
        }
        if !found.is_empty() {
            break;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    fn qr(text: &str) -> RgbaImage {
        let img = encode(text).unwrap();
        let n = img.width() * 6;
        imageops::resize(&img, n, n, imageops::FilterType::Nearest)
    }
    #[test]
    fn round_trip_and_quiet_zone() {
        for text in [
            "https://example.org/page?a=1&b=2",
            "Привет, Flick!\nВторая строка",
            "  0123456789  ",
        ] {
            let modules = encode(text).unwrap();
            let img = export(&modules);
            assert_eq!(img.width() % modules.width(), 0);
            let pad = img.width() / modules.width() * MARGIN as u32;
            assert!(img.enumerate_pixels().all(|(x, y, p)| {
                let edge = img.width() - pad;
                (x >= pad && x < edge && y >= pad && y < edge) || p.0 == [255; 4]
            }));
            assert_eq!(decode(&img), [text]);
        }
    }
    #[test]
    fn exported_png_is_readable() {
        let s = "https://example.org/ссылка?x=1&y=2";
        let path = tempfile::tempdir().unwrap();
        let file = path.path().join("qr.png");
        export(&encode(s).unwrap()).save(&file).unwrap();
        assert_eq!(decode(&image::open(file).unwrap().to_rgba8()), [s]);
    }

    #[test]
    fn reads_cropped_and_inverted() {
        let mut img = qr("Flick");
        let n = img.width() - 48;
        let tight = imageops::crop_imm(&img, 24, 24, n, n).to_image();
        assert_eq!(decode(&tight), ["Flick"]);
        imageops::invert(&mut img);
        assert_eq!(decode(&img), ["Flick"]);
    }
    #[test]
    fn multiple_codes_are_distinct() {
        let mut img = RgbaImage::from_pixel(650, 220, Rgba([255; 4]));
        for (i, text) in ["hello", "world", "hello"].iter().enumerate() {
            imageops::replace(&mut img, &qr(text), i as i64 * 212, 20);
        }
        let mut found = decode(&img);
        found.sort();
        assert_eq!(found, ["hello", "world"]);
    }
    #[test]
    #[ignore = "requires an interactive desktop; briefly shows a synthetic QR code"]
    fn screen_round_trip() {
        use crate::capture::native::{Popup, Surface, WindowFromPoint, POINT};
        let text = "https://example.org/Flick";
        let code = qr(text);
        let side = code.width() as i32;
        let rect = [100, 100, side, side];
        let window = Popup::new("Flick QR test", rect, false, false).unwrap();
        let mut display = Surface::new(side, side).unwrap();
        // The fixture is monochrome, so RGB and BGR channels are identical.
        display.pixels().copy_from_slice(code.as_raw());
        let center = POINT {
            x: 100 + side / 2,
            y: 100 + side / 2,
        };
        for _ in 0..15 {
            display.present(window.0);
            std::thread::sleep(std::time::Duration::from_millis(50));
            if unsafe { WindowFromPoint(center) } != window.0 {
                continue;
            }
            let mut capture = Surface::grab(rect).unwrap();
            let img = capture.image([0, 0, side, side]);
            if decode(&img) == [text] {
                return;
            }
        }
        panic!("The test QR was not visible and readable on this desktop");
    }
    #[test]
    fn rejects_empty_unsupported_and_oversized() {
        for s in [" ", "a\0b", &"Ж".repeat(2000), &"0".repeat(7090)] {
            assert!(encode(s).is_none())
        }
        assert!(decode(&RgbaImage::new(1, 1)).is_empty());
        assert!(decode(&RgbaImage::from_pixel(200, 120, Rgba([255; 4]))).is_empty());
    }
}
