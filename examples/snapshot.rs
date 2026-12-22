use fiscaldoc::canvas::Document;
use fiscaldoc::render::{Renderer, Snap};
use fiscaldoc::text::Fonts;
use std::path::{Path, PathBuf};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::{HSTRING, Result};

fn main() -> Result<()> {
    let mut arguments = std::env::args().skip(1).map(PathBuf::from);
    let output = arguments.next().expect("uso: snapshot <pasta-de-saida> <arquivo.xml>...");
    std::fs::create_dir_all(&output)?;
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let fonts = Fonts::new()?;
    let factory: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
    let imaging: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
    for input in arguments {
        let name = input.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        match fiscaldoc::documents::open(&input, &fonts) {
            Ok(document) => {
                println!("{name}: {} ({} página(s))", document.title, document.pages.len());
                for page in 0..document.pages.len() {
                    let file = output.join(format!("{name}-{}.png", page + 1));
                    save_page(&factory, &imaging, &document, page, &file)?;
                }
            }
            Err(error) => println!("{name}: {error}"),
        }
    }
    Ok(())
}

fn save_page(
    factory: &ID2D1Factory,
    imaging: &IWICImagingFactory,
    document: &Document,
    page: usize,
    file: &Path,
) -> Result<()> {
    let scale = 7.0;
    let width = (document.paper.width * scale).ceil() as u32;
    let height = (document.paper.height * scale).ceil() as u32;
    unsafe {
        let bitmap = imaging.CreateBitmap(width, height, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: Common::D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let target = factory.CreateWicBitmapRenderTarget(&bitmap, &properties)?;
        fiscaldoc::graphics::fix_text_quality(&target)?;
        target.BeginDraw();
        target.Clear(Some(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }));
        Renderer::new(&target, scale, (0.0, 0.0), (1.0, 1.0), Snap::Pixels)?.draw(&document.pages[page]);
        target.EndDraw(None, None)?;

        let stream = imaging.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(file), 0x4000_0000)?;
        let encoder = imaging.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.expect("quadro PNG");
        frame.Initialize(None)?;
        frame.SetSize(width, height)?;
        frame.WriteSource(&bitmap, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}
