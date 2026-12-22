use fiscaldoc::canvas::{Document, Item};
use fiscaldoc::code128;
use fiscaldoc::documents::open;
use fiscaldoc::render::{Renderer, Snap};
use fiscaldoc::text::{Fonts, UNITS_PER_MM};
use qrcodegen::{QrCode, QrCodeEcc, QrSegment, Version};
use std::path::PathBuf;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

const MARGIN: f32 = 12.0;
const OFFSET: (f32, f32) = (0.3, 0.6);

fn sample(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(name)
}

fn open_sample(name: &str) -> Document {
    open(&sample(name), &Fonts::new().unwrap()).unwrap()
}

fn encoded(content: &str) -> QrCode {
    let segments = [QrSegment::make_bytes(content.as_bytes())];
    QrCode::encode_segments_advanced(&segments, QrCodeEcc::Medium, Version::MIN, Version::MAX, None, false).unwrap()
}

#[test]
fn codes_carry_the_key_and_the_address_stated_in_the_file() {
    let (mut barcodes, mut addresses) = (0, 0);
    for entry in std::fs::read_dir(sample("")).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        if name.starts_with("recusar-") || name.starts_with("evento-") {
            continue;
        }
        let xml = fiscaldoc::xml::decode(&std::fs::read(sample(&name)).unwrap());
        let tree = roxmltree::Document::parse(&xml).unwrap();
        let named = |names: &[&str]| tree.descendants().find(|node| names.contains(&node.tag_name().name()));
        let id = named(&["infNFe", "infCte", "infMDFe"]).unwrap().attribute("Id").unwrap();
        let key = id.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        let address = named(&["qrCode", "qrCodCTe", "qrCodMDFe"]).and_then(|node| node.text());

        let document = open_sample(&name);
        let is_receipt = name.starts_with("nfce-");
        let mut codes = 0;
        for page in &document.pages {
            let bars = page.iter().find_map(|item| match item {
                Item::Barcode { widths, .. } => Some(widths),
                _ => None,
            });
            assert_eq!(bars, (!is_receipt).then(|| code128::encode(key)).as_ref(), "{name}");
            barcodes += usize::from(bars.is_some());
            for item in page {
                if let Item::QrCode { code, .. } = item {
                    assert!(*code == encoded(address.unwrap()), "{name}");
                    codes += 1;
                }
            }
        }
        let expected = if is_receipt { 1 } else { document.pages.len() };
        assert_eq!(codes, if address.is_some() { expected } else { 0 }, "{name}");
        addresses += codes;
    }
    assert!(barcodes > 30 && addresses > 25, "{barcodes} {addresses}");
}

type Check = fn(&Item, f32, f32, Snap);

struct Picture {
    width: usize,
    pixels: Vec<u8>,
}

impl Picture {
    fn is_dark(&self, x: usize, y: usize) -> bool {
        let level = self.pixels[(y * self.width + x) * 4];
        assert!(!(16..240).contains(&level), "pixel borrado em {x},{y}: {level}");
        level < 16
    }

    fn row(&self, y: usize) -> Vec<bool> {
        (0..self.width).map(|x| self.is_dark(x, y)).collect()
    }
}

fn draw(item: &Item, left: f32, top: f32, size: (f32, f32), scale: f32, dpi: f32, snap: Snap) -> Picture {
    let dot = 96.0 / dpi;
    let pixels_per_mm = scale / dot;
    let pixels = |length: f32| (length * pixels_per_mm + 2.0 * MARGIN).ceil() as u32;
    let (width, height) = (pixels(size.0), pixels(size.1));
    let origin = ((MARGIN + OFFSET.0) * dot - left * scale, (MARGIN + OFFSET.1) * dot - top * scale);
    let mut picture = Picture { width: width as usize, pixels: vec![0; width as usize * height as usize * 4] };
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
        let imaging: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
        let bitmap = imaging.CreateBitmap(width, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad).unwrap();
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi,
            dpiY: dpi,
            ..Default::default()
        };
        let target = factory.CreateWicBitmapRenderTarget(&bitmap, &properties).unwrap();
        target.BeginDraw();
        target.Clear(Some(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }));
        Renderer::new(&target, scale, origin, (dot, dot), snap).unwrap().draw(std::slice::from_ref(item));
        target.EndDraw(None, None).unwrap();
        bitmap.CopyPixels(std::ptr::null(), width * 4, &mut picture.pixels).unwrap();
    }
    picture
}

fn runs(row: &[bool]) -> Vec<(bool, usize)> {
    row.chunk_by(|a, b| a == b).map(|run| (run[0], run.len())).collect()
}

fn check_barcode(item: &Item, scale: f32, dpi: f32, snap: Snap) {
    let Item::Barcode { area, widths } = item else { panic!() };
    let picture = draw(item, area.x, area.y, (area.width, area.height), scale, dpi, snap);
    let length = area.width * scale * dpi / 96.0;
    let total: u32 = widths.iter().map(|width| u32::from(*width)).sum();
    let ideal = length / total as f32;
    let left = MARGIN + OFFSET.0;
    for share in [0.1, 0.5, 0.9] {
        let row = picture.row((MARGIN + OFFSET.1 + share * area.height * scale * dpi / 96.0) as usize);
        let found = runs(&row);
        assert_eq!(found.len(), widths.len() + 2);
        assert!(!found[0].0);
        let bars = &found[1..=widths.len()];
        let drawn: usize = bars.iter().map(|(_, length)| length).sum();
        let centre = found[0].1 as f32 + drawn as f32 / 2.0;
        assert!((centre - left - length / 2.0).abs() <= 1.0, "{centre}");
        if snap == Snap::Pixels {
            let module = ideal.floor() as usize;
            assert!(module >= 1);
            assert!(bars.iter().zip(widths).all(|((_, length), width)| *length == module * usize::from(*width)));
        } else {
            assert!((drawn as f32 - length).abs() <= 1.0);
            let modules = widths.iter().enumerate().flat_map(|(i, width)| (0..*width).map(move |_| i % 2 == 0));
            for (index, is_dark) in modules.enumerate() {
                assert_eq!(row[(left + (index as f32 + 0.5) * ideal) as usize], is_dark, "{index}");
            }
        }
    }
}

fn check_qr_code(item: &Item, scale: f32, dpi: f32, snap: Snap) {
    let Item::QrCode { area, code } = item else { panic!() };
    let picture = draw(item, area.x, area.y, (area.width, area.height), scale, dpi, snap);
    let ideal = area.width.min(area.height) * scale * dpi / 96.0 / code.size() as f32;
    let module = if snap == Snap::Pixels { ideal.floor() } else { ideal };
    assert!(module >= 1.0);
    let side = module * code.size() as f32;
    let start = |length: f32, offset: f32| {
        let start = MARGIN + offset + (length * scale * dpi / 96.0 - side) / 2.0;
        if snap == Snap::Pixels { start.round() } else { start }
    };
    let (left, top) = (start(area.width, OFFSET.0), start(area.height, OFFSET.1));
    let within: &[f32] = if snap == Snap::Pixels { &[0.0, 0.5, 0.999] } else { &[0.5] };
    for row in -1..=code.size() {
        for column in -1..=code.size() {
            for (across, down) in within.iter().flat_map(|x| within.iter().map(move |y| (x, y))) {
                let x = left + (column as f32 + across) * module;
                let y = top + (row as f32 + down) * module;
                assert_eq!(picture.is_dark(x as usize, y as usize), code.get_module(column, row), "{column},{row}");
            }
        }
    }
}

#[test]
fn drawn_codes_keep_every_module_on_screen_and_on_paper() {
    let mut checked = [0, 0];
    for name in ["mdfe-300-cnpj-alfanumerico.xml", "nfce-cnpj-alfanumerico.xml", "nfe-homologacao.xml"] {
        for item in &open_sample(name).pages[0] {
            let (kind, check): (usize, Check) = match item {
                Item::Barcode { .. } => (0, check_barcode),
                Item::QrCode { .. } => (1, check_qr_code),
                _ => continue,
            };
            for scale in [3.1, 5.37, 11.9] {
                check(item, scale, 96.0, Snap::Pixels);
            }
            for dpi in [203.0, 300.0, 600.0] {
                check(item, UNITS_PER_MM, dpi, Snap::Exact);
                check(item, 0.94 * UNITS_PER_MM, dpi, Snap::Exact);
            }
            checked[kind] += 1;
        }
    }
    assert_eq!(checked, [2, 2]);
}
