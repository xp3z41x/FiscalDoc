use crate::geometry::Rect;
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND, POINT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

const DPI: f32 = 96.0;
const GLASS_BLUR: f32 = 16.0;
const GLASS_SATURATION: f32 = 1.9;
const NOISE_SIDE: u32 = 256;
const NOISE_OPACITY: f32 = 0.006;

pub const INK: D2D1_COLOR_F = rgb(0x06283A, 1.0);
pub const PAPER: D2D1_COLOR_F = rgb(0xFFFFFF, 1.0);
pub const CORAL: D2D1_COLOR_F = rgb(0xF4503C, 1.0);
pub const PETROL: u32 = 0x0B4269;

pub const fn rgb(hex: u32, alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a: alpha,
    }
}

pub fn hairline(scale: f32) -> f32 {
    scale.round().max(1.0)
}

pub fn faded(color: D2D1_COLOR_F, alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { a: color.a * alpha, ..color }
}

#[derive(Clone, Copy)]
pub enum Engine {
    Gpu,
    Cpu,
}

pub fn create_device(engine: Engine) -> Result<(IDXGIDevice, ID2D1Device)> {
    let driver = match engine {
        Engine::Gpu => D3D_DRIVER_TYPE_HARDWARE,
        Engine::Cpu => D3D_DRIVER_TYPE_WARP,
    };
    let levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
    let mut device = None;
    unsafe {
        D3D11CreateDevice(
            None,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
        let device: IDXGIDevice = device.ok_or(E_FAIL)?.cast()?;
        let direct2d = D2D1CreateDevice(&device, None)?;
        Ok((device, direct2d))
    }
}

pub fn fix_text_quality(target: &ID2D1RenderTarget) -> Result<()> {
    unsafe {
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        target.SetTextRenderingParams(&text_quality(DWRITE_GRID_FIT_MODE_DISABLED)?);
    }
    Ok(())
}

fn text_quality(grid: DWRITE_GRID_FIT_MODE) -> Result<IDWriteRenderingParams3> {
    unsafe {
        let factory: IDWriteFactory3 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        factory.CreateCustomRenderingParams(
            1.8,
            0.5,
            1.5,
            0.0,
            DWRITE_PIXEL_GEOMETRY_FLAT,
            DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC,
            grid,
        )
    }
}

#[derive(Clone, Copy)]
pub enum Face {
    Regular(f32),
    Strong(f32),
    Icon(f32),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Lines {
    Single,
    Wrapped,
}

pub struct Stage {
    surfaces: Option<Surfaces>,
    pub context: ID2D1DeviceContext,
    composition: IDCompositionDevice,
    visual: IDCompositionVisual,
    _target: IDCompositionTarget,
    fonts: IDWriteFactory,
    blur: ID2D1Effect,
    saturation: ID2D1Effect,
    page_text: IDWriteRenderingParams3,
    interface_text: IDWriteRenderingParams3,
    noise: ID2D1BitmapBrush1,
}

struct Surfaces {
    window: IDCompositionSurface,
    backdrop: ID2D1Bitmap1,
    scene: ID2D1Bitmap1,
    size: (u32, u32),
}

impl Stage {
    pub fn new(window: HWND, engine: Engine) -> Result<Self> {
        unsafe {
            let (dxgi, device) = create_device(engine)?;
            let context = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            context.SetDpi(DPI, DPI);
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let composition: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = composition.CreateTargetForHwnd(window, true)?;
            let visual = composition.CreateVisual()?;
            target.SetRoot(&visual)?;

            let blur = context.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            set_number(&blur, D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32, D2D1_BORDER_MODE_HARD.0 as u32)?;
            let saturation = context.CreateEffect(&CLSID_D2D1Saturation)?;
            set_float(&saturation, D2D1_SATURATION_PROP_SATURATION.0 as u32, GLASS_SATURATION)?;
            saturation.SetInput(0, &blur.GetOutput()?, true);
            let noise = create_noise(&context)?;
            Ok(Self {
                surfaces: None,
                context,
                composition,
                visual,
                _target: target,
                fonts: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                blur,
                saturation,
                page_text: text_quality(DWRITE_GRID_FIT_MODE_DISABLED)?,
                interface_text: text_quality(DWRITE_GRID_FIT_MODE_ENABLED)?,
                noise,
            })
        }
    }

    pub fn fit(&mut self, width: u32, height: u32, scale: f32) -> Result<bool> {
        let size = (width.max(1), height.max(1));
        if self.surfaces.as_ref().is_some_and(|surfaces| surfaces.size == size) {
            return Ok(false);
        }
        unsafe {
            self.context.SetTarget(None);
            self.surfaces = None;
            self.blur.SetInput(0, None, true);
            let window =
                self.composition.CreateSurface(size.0, size.1, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_IGNORE)?;
            self.visual.SetContent(&window)?;
            let gradient = create_canvas(&self.context, size, DXGI_FORMAT_R16G16B16A16_FLOAT)?;
            self.context.SetTarget(&gradient);
            self.context.BeginDraw();
            self.context.Clear(Some(&rgb(PETROL, 1.0)));
            let painted = self.paint_backdrop(Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32));
            self.context.EndDraw(None, None)?;
            painted?;
            let backdrop = create_canvas(&self.context, size, DXGI_FORMAT_B8G8R8A8_UNORM)?;
            self.context.SetTarget(&backdrop);
            self.context.BeginDraw();
            self.copy(&gradient);
            self.context.EndDraw(None, None)?;
            let scene = create_canvas(&self.context, size, DXGI_FORMAT_B8G8R8A8_UNORM)?;
            set_float(&self.blur, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32, GLASS_BLUR * scale)?;
            self.blur.SetInput(0, &scene, true);
            self.surfaces = Some(Surfaces { window, backdrop, scene, size });
        }
        Ok(true)
    }

    pub fn frame(
        &self,
        scene: Option<impl FnOnce(&Self) -> Result<()>>,
        overlay: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<()> {
        let surfaces = self.surfaces.as_ref().ok_or(E_FAIL)?;
        unsafe {
            if let Some(scene) = scene {
                self.context.SetTarget(&surfaces.scene);
                self.context.BeginDraw();
                self.context.SetTextRenderingParams(&self.page_text);
                self.copy(&surfaces.backdrop);
                let drawn = scene(self);
                self.context.EndDraw(None, None)?;
                drawn?;
                self.blur.SetInput(0, &surfaces.scene, true);
            }
            let mut offset = POINT::default();
            let buffer: IDXGISurface = surfaces.window.BeginDraw(None, &mut offset)?;
            let drawn = self.draw_window(surfaces, &buffer, offset, overlay);
            self.context.SetTarget(None);
            self.context.SetTransform(&Matrix3x2::identity());
            surfaces.window.EndDraw()?;
            drawn?;
            self.composition.Commit()?;
            self.composition.WaitForCommitCompletion()
        }
    }

    fn draw_window(
        &self,
        surfaces: &Surfaces,
        buffer: &IDXGISurface,
        offset: POINT,
        overlay: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<()> {
        unsafe {
            let options = D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            let properties = bitmap_properties(options, D2D1_ALPHA_MODE_IGNORE);
            let target = self.context.CreateBitmapFromDxgiSurface(buffer, Some(&properties))?;
            let window = Rect::new(0.0, 0.0, surfaces.size.0 as f32, surfaces.size.1 as f32);
            self.context.SetTarget(&target);
            self.context.BeginDraw();
            self.context.SetTransform(&Matrix3x2::translation(offset.x as f32, offset.y as f32));
            self.context.PushAxisAlignedClip(&corners(window), D2D1_ANTIALIAS_MODE_ALIASED);
            self.context.SetTextRenderingParams(&self.interface_text);
            self.copy(&surfaces.scene);
            let drawn = overlay(self);
            self.context.PopAxisAlignedClip();
            self.context.EndDraw(None, None)?;
            drawn
        }
    }

    fn copy(&self, picture: &ID2D1Bitmap1) {
        unsafe {
            self.context.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
            self.context.DrawBitmap(picture, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            self.context.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
        }
    }

    pub fn blended(&self, opacity: f32, draw: impl FnOnce(&Self) -> Result<()>) -> Result<()> {
        if opacity >= 1.0 {
            return draw(self);
        }
        let everywhere = D2D_RECT_F { left: f32::MIN, top: f32::MIN, right: f32::MAX, bottom: f32::MAX };
        let layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: everywhere,
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: opacity.max(0.0),
            ..Default::default()
        };
        unsafe {
            self.context.PushLayer(&layer, None);
            let drawn = draw(self);
            self.context.PopLayer();
            drawn
        }
    }

    fn paint_backdrop(&self, area: Rect) -> Result<()> {
        let base = [(0.0, rgb(0x0A4A6B, 1.0)), (0.55, rgb(0x0B3A66, 1.0)), (1.0, rgb(0x2A2F6B, 1.0))];
        self.gradient(area, 0.0, (area.x, area.y), (area.right(), area.bottom()), &base)?;
        let reach = area.width.max(area.height);
        for (x, y, radius, color) in [
            (0.0, 0.0, 0.62, rgb(0x19D3C5, 0.78)),
            (0.72, 0.0, 0.42, rgb(0x3F7BFF, 0.55)),
            (0.12, 1.0, 0.46, rgb(0x0FA3D8, 0.55)),
            (0.86, 0.72, 0.36, rgb(0xC2529B, 0.55)),
            (1.02, 1.02, 0.42, rgb(0xFF7A55, 0.95)),
        ] {
            let center = Vector2 { x: area.x + area.width * x, y: area.y + area.height * y };
            self.glow(area, center, reach * radius, color)?;
        }
        unsafe { self.context.FillRectangle(&corners(area), &self.noise) };
        Ok(())
    }

    pub fn glass(&self, area: Rect, radius: f32, scale: f32) -> Result<()> {
        self.frost(area, radius)?;
        self.fill(area, radius, rgb(0xFBFDFF, 0.62))?;

        let hair = hairline(scale);
        let top = (area.x, area.y);
        let sheen = [(0.0, rgb(0xFFFFFF, 0.42)), (0.45, rgb(0xFFFFFF, 0.06)), (1.0, rgb(0xFFFFFF, 0.0))];
        self.gradient(area, radius, top, (area.x, area.bottom()), &sheen)?;
        self.outline(
            area,
            radius,
            hair,
            top,
            (area.x, area.bottom()),
            &[(0.0, rgb(PETROL, 0.45)), (1.0, rgb(PETROL, 0.60))],
        )?;
        let rim = [(0.0, rgb(0xFFFFFF, 0.98)), (0.45, rgb(0xFFFFFF, 0.30)), (1.0, rgb(0xFFFFFF, 0.72))];
        self.outline(area.inset(hair, hair), radius - hair, hair, top, (area.right(), area.bottom()), &rim)
    }

    fn frost(&self, area: Rect, radius: f32) -> Result<()> {
        let left = area.x.floor();
        let top = area.y.floor();
        let source = Rect::new(left, top, area.right().ceil() - left, area.bottom().ceil() - top);
        let image = D2D1_IMAGE_BRUSH_PROPERTIES {
            sourceRectangle: corners(source),
            extendModeX: D2D1_EXTEND_MODE_CLAMP,
            extendModeY: D2D1_EXTEND_MODE_CLAMP,
            interpolationMode: D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
        };
        let brush = D2D1_BRUSH_PROPERTIES { opacity: 1.0, transform: Matrix3x2::translation(left, top) };
        unsafe {
            let brush = self.context.CreateImageBrush(&self.saturation.GetOutput()?, &image, Some(&brush))?;
            self.context.FillRoundedRectangle(&rounded(area, radius), &brush);
        }
        Ok(())
    }

    pub fn fill(&self, area: Rect, radius: f32, color: D2D1_COLOR_F) -> Result<()> {
        unsafe {
            let brush = self.context.CreateSolidColorBrush(&color, None)?;
            self.context.FillRoundedRectangle(&rounded(area, radius), &brush);
        }
        Ok(())
    }

    pub fn stroke(&self, area: Rect, radius: f32, width: f32, color: D2D1_COLOR_F) -> Result<()> {
        unsafe {
            let brush = self.context.CreateSolidColorBrush(&color, None)?;
            let inner = area.inset(width / 2.0, width / 2.0);
            self.context.DrawRoundedRectangle(&rounded(inner, radius - width / 2.0), &brush, width, None);
        }
        Ok(())
    }

    pub fn emblem(&self, area: Rect) -> Result<()> {
        let unit = area.width / 256.0;
        let part = |x: f32, y: f32, width: f32, height: f32| {
            let (left, top) = ((area.x + x * unit).round(), (area.y + y * unit).round());
            let (right, bottom) = ((area.x + (x + width) * unit).round(), (area.y + (y + height) * unit).round());
            Rect::new(left, top, right - left, bottom - top)
        };
        let tile = part(8.0, 8.0, 240.0, 240.0);
        let stub = part(48.0, 48.0, 48.0, 160.0);
        let diagonal = |area: Rect| ((area.x, area.y), (area.x + area.width * 0.6, area.bottom()));
        let (from, to) = diagonal(tile);
        self.gradient(tile, 54.0 * unit, from, to, &[(0.0, rgb(0x17A8A6, 1.0)), (1.0, rgb(PETROL, 1.0))])?;
        let (from, to) = diagonal(stub);
        self.gradient(stub, 12.0 * unit, from, to, &[(0.0, rgb(0xFFA873, 1.0)), (1.0, CORAL)])?;
        for (x, width) in [(112.0, 16.0), (136.0, 8.0), (152.0, 28.0), (188.0, 20.0)] {
            self.fill(part(x, 48.0, width, 60.0), 0.0, PAPER)?;
        }
        for (x, width) in [(112.0, 16.0), (136.0, 8.0), (152.0, 28.0)] {
            self.fill(part(x, 128.0, width, 44.0), 0.0, PAPER)?;
        }
        Ok(())
    }

    pub fn text(&self, area: Rect, text: &str, face: Face, lines: Lines, color: D2D1_COLOR_F) -> Result<()> {
        let (family, size, weight) = match face {
            Face::Regular(size) => (w!("Segoe UI"), size, DWRITE_FONT_WEIGHT_NORMAL),
            Face::Strong(size) => (w!("Segoe UI"), size, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Face::Icon(size) => (w!("Segoe MDL2 Assets"), size.round(), DWRITE_FONT_WEIGHT_NORMAL),
        };
        let area = if matches!(face, Face::Icon(_)) { area.middle(size, size) } else { area };
        unsafe {
            let format = self.fonts.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("pt-BR"),
            )?;
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            if lines == Lines::Single {
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let sign = self.fonts.CreateEllipsisTrimmingSign(&format)?;
                let trimming =
                    DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                format.SetTrimming(&trimming, &sign)?;
            }
            let brush = self.context.CreateSolidColorBrush(&color, None)?;
            let text: Vec<u16> = text.encode_utf16().collect();
            let layout = self.fonts.CreateTextLayout(&text, &format, area.width.max(0.0), area.height.max(0.0))?;
            let origin = Vector2 { x: area.x, y: area.y };
            self.context.DrawTextLayout(origin, &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        Ok(())
    }

    fn glow(&self, area: Rect, center: Vector2, radius: f32, color: D2D1_COLOR_F) -> Result<()> {
        unsafe {
            let stops = self.stops(&[(0.0, color), (0.5, faded(color, 0.38)), (1.0, faded(color, 0.0))])?;
            let properties = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center,
                gradientOriginOffset: Vector2::default(),
                radiusX: radius,
                radiusY: radius,
            };
            let brush = self.context.CreateRadialGradientBrush(&properties, None, &stops)?;
            self.context.FillRectangle(&corners(area), &brush);
        }
        Ok(())
    }

    fn gradient(
        &self,
        area: Rect,
        radius: f32,
        from: (f32, f32),
        to: (f32, f32),
        stops: &[(f32, D2D1_COLOR_F)],
    ) -> Result<()> {
        let brush = self.linear(from, to, stops)?;
        unsafe { self.context.FillRoundedRectangle(&rounded(area, radius), &brush) };
        Ok(())
    }

    fn outline(
        &self,
        area: Rect,
        radius: f32,
        width: f32,
        from: (f32, f32),
        to: (f32, f32),
        stops: &[(f32, D2D1_COLOR_F)],
    ) -> Result<()> {
        let brush = self.linear(from, to, stops)?;
        let inner = area.inset(width / 2.0, width / 2.0);
        unsafe { self.context.DrawRoundedRectangle(&rounded(inner, radius - width / 2.0), &brush, width, None) };
        Ok(())
    }

    fn linear(
        &self,
        from: (f32, f32),
        to: (f32, f32),
        stops: &[(f32, D2D1_COLOR_F)],
    ) -> Result<ID2D1LinearGradientBrush> {
        let properties = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 { x: from.0, y: from.1 },
            endPoint: Vector2 { x: to.0, y: to.1 },
        };
        unsafe { self.context.CreateLinearGradientBrush(&properties, None, &self.stops(stops)?) }
    }

    fn stops(&self, stops: &[(f32, D2D1_COLOR_F)]) -> Result<ID2D1GradientStopCollection> {
        let stops: Vec<_> =
            stops.iter().map(|(position, color)| D2D1_GRADIENT_STOP { position: *position, color: *color }).collect();
        let target: &ID2D1RenderTarget = &self.context;
        unsafe { target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) }
    }
}

fn create_canvas(context: &ID2D1DeviceContext, size: (u32, u32), format: DXGI_FORMAT) -> Result<ID2D1Bitmap1> {
    let mut properties = bitmap_properties(D2D1_BITMAP_OPTIONS_TARGET, D2D1_ALPHA_MODE_PREMULTIPLIED);
    properties.pixelFormat.format = format;
    unsafe { context.CreateBitmap(D2D_SIZE_U { width: size.0, height: size.1 }, None, 0, &properties) }
}

fn create_noise(context: &ID2D1DeviceContext) -> Result<ID2D1BitmapBrush1> {
    let mut state = 0x9E37_79B9_u32;
    let pixels: Vec<u8> = (0..NOISE_SIDE * NOISE_SIDE)
        .flat_map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let level = (state >> 24) as u8;
            [level, level, level, 255]
        })
        .collect();
    let size = D2D_SIZE_U { width: NOISE_SIDE, height: NOISE_SIDE };
    let properties = bitmap_properties(D2D1_BITMAP_OPTIONS_NONE, D2D1_ALPHA_MODE_PREMULTIPLIED);
    let tile = D2D1_BITMAP_BRUSH_PROPERTIES1 {
        extendModeX: D2D1_EXTEND_MODE_WRAP,
        extendModeY: D2D1_EXTEND_MODE_WRAP,
        interpolationMode: D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
    };
    let brush = D2D1_BRUSH_PROPERTIES { opacity: NOISE_OPACITY, transform: Matrix3x2::identity() };
    unsafe {
        let bitmap = context.CreateBitmap(size, Some(pixels.as_ptr().cast()), NOISE_SIDE * 4, &properties)?;
        context.CreateBitmapBrush(&bitmap, Some(&tile), Some(&brush))
    }
}

fn bitmap_properties(options: D2D1_BITMAP_OPTIONS, alpha: D2D1_ALPHA_MODE) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: alpha },
        dpiX: DPI,
        dpiY: DPI,
        bitmapOptions: options,
        ..Default::default()
    }
}

fn set_float(effect: &ID2D1Effect, index: u32, value: f32) -> Result<()> {
    unsafe { effect.SetValue(index, D2D1_PROPERTY_TYPE_UNKNOWN, &value.to_le_bytes()) }
}

fn set_number(effect: &ID2D1Effect, index: u32, value: u32) -> Result<()> {
    unsafe { effect.SetValue(index, D2D1_PROPERTY_TYPE_UNKNOWN, &value.to_le_bytes()) }
}

fn corners(area: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: area.x, top: area.y, right: area.right(), bottom: area.bottom() }
}

fn rounded(area: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius.max(0.0);
    D2D1_ROUNDED_RECT { rect: corners(area), radiusX: radius, radiusY: radius }
}
