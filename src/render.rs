use crate::canvas::Item;
use crate::geometry::Rect;
use crate::text::UNITS_PER_MM;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{D2D1_DRAW_TEXT_OPTIONS_NONE, ID2D1RenderTarget, ID2D1SolidColorBrush};
use windows::core::Result;
use windows_numerics::{Matrix3x2, Vector2};

const THICKEST_STROKE: f32 = 0.5;

#[derive(Clone, Copy, PartialEq)]
pub enum Snap {
    Pixels,
    Exact,
}

pub struct Renderer<'a> {
    target: &'a ID2D1RenderTarget,
    ink: ID2D1SolidColorBrush,
    scale: f32,
    origin: (f32, f32),
    dot: (f32, f32),
    snap: Snap,
}

impl<'a> Renderer<'a> {
    pub fn new(
        target: &'a ID2D1RenderTarget,
        scale: f32,
        origin: (f32, f32),
        dot: (f32, f32),
        snap: Snap,
    ) -> Result<Self> {
        let black = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
        let ink = unsafe { target.CreateSolidColorBrush(&black, None)? };
        Ok(Self { target, ink, scale, origin, dot, snap })
    }

    pub fn draw(&self, items: &[Item]) {
        for item in items {
            match item {
                Item::Bar(area) => self.bar(area),
                Item::Text { x, y, block, .. } => {
                    let scale = self.scale / UNITS_PER_MM;
                    let transform = Matrix3x2 {
                        m11: scale,
                        m12: 0.0,
                        m21: 0.0,
                        m22: scale,
                        m31: self.origin.0 + x * self.scale,
                        m32: self.origin.1 + y * self.scale,
                    };
                    unsafe {
                        self.target.SetTransform(&transform);
                        self.target.DrawTextLayout(
                            Vector2::default(),
                            &block.layout,
                            &self.ink,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                        );
                        self.target.SetTransform(&Matrix3x2::identity());
                    }
                }
                Item::Barcode { area, widths } => self.barcode(area, widths),
                Item::QrCode { area, code } => self.qr_code(area, code),
            }
        }
    }

    fn bar(&self, area: &Rect) {
        let thickness = area.width.min(area.height) * self.scale;
        let span = |start, length, dot| self.stroke_span(start, length, thickness, dot);
        let (left, width) = span(self.origin.0 + area.x * self.scale, area.width * self.scale, self.dot.0);
        let (top, height) = span(self.origin.1 + area.y * self.scale, area.height * self.scale, self.dot.1);
        self.fill(left, top, width, height);
    }

    fn stroke_span(&self, start: f32, length: f32, thickness: f32, dot: f32) -> (f32, f32) {
        match self.snap {
            Snap::Exact => {
                let visible = length.max(dot);
                (start - (visible - length) / 2.0, visible)
            }
            Snap::Pixels if length > THICKEST_STROKE * self.scale => {
                let snapped = align(start, dot);
                let end = align(start + length - thickness, dot) + align(thickness, dot).max(dot);
                (snapped, end - snapped)
            }
            Snap::Pixels => (align(start, dot), align(length, dot).max(dot)),
        }
    }

    fn barcode(&self, area: &Rect, widths: &[u8]) {
        let total: u32 = widths.iter().map(|width| u32::from(*width)).sum();
        let ideal = area.width * self.scale / total as f32;
        let module = self.module(ideal);
        let slack = area.width * self.scale - module * total as f32;
        let left = self.origin.0 + area.x * self.scale + slack / 2.0;
        let edge = |modules: u32| self.edge(left, modules as f32, module, self.dot.0);
        let y = self.origin.1 + area.y * self.scale;
        let mut start = 0;
        for (index, width) in widths.iter().enumerate() {
            let end = start + u32::from(*width);
            if index % 2 == 0 {
                self.fill(edge(start), y, edge(end) - edge(start), area.height * self.scale);
            }
            start = end;
        }
    }

    fn qr_code(&self, area: &Rect, code: &qrcodegen::QrCode) {
        let size = code.size();
        let module = self.module(area.width.min(area.height) * self.scale / size as f32);
        let side = module * size as f32;
        let left = self.origin.0 + area.x * self.scale + (area.width * self.scale - side) / 2.0;
        let top = self.origin.1 + area.y * self.scale + (area.height * self.scale - side) / 2.0;
        let across = |column: i32| self.edge(left, column as f32, module, self.dot.0);
        let down = |row: i32| self.edge(top, row as f32, module, self.dot.1);
        for row in 0..size {
            let mut column = 0;
            while column < size {
                let start = column;
                while column < size && code.get_module(column, row) {
                    column += 1;
                }
                if column > start {
                    let (x, y) = (across(start), down(row));
                    self.fill(x, y, across(column) - x, down(row + 1) - y);
                }
                column += 1;
            }
        }
    }

    fn module(&self, ideal: f32) -> f32 {
        match self.snap {
            Snap::Pixels => whole_dots(ideal, self.dot.0),
            Snap::Exact => ideal,
        }
    }

    fn edge(&self, start: f32, modules: f32, module: f32, dot: f32) -> f32 {
        match self.snap {
            Snap::Pixels => align(start, dot) + modules * module,
            Snap::Exact => align(start + modules * module, dot),
        }
    }

    fn fill(&self, x: f32, y: f32, width: f32, height: f32) {
        let area = D2D_RECT_F { left: x, top: y, right: x + width, bottom: y + height };
        unsafe { self.target.FillRectangle(&area, &self.ink) };
    }
}

fn whole_dots(length: f32, dot: f32) -> f32 {
    let dots = (length / dot + 0.001).floor();
    if dots >= 1.0 { dots * dot } else { length }
}

fn align(value: f32, dot: f32) -> f32 {
    (value / dot).round() * dot
}
