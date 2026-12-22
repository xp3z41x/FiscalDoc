use crate::code128;
use crate::geometry::{Rect, Size};
use crate::text::{Align, Fonts, Style, TextBlock};

pub const HAIRLINE: f32 = 0.05;
pub const STROKE: f32 = 0.15;
pub const PADDING: f32 = 0.6;
pub const LABEL: Style = Style::regular(6.0);
pub const LABEL_HEIGHT: f32 = 2.45;

pub enum Item {
    Bar(Rect),
    Text { x: f32, y: f32, content: String, block: TextBlock },
    Barcode { area: Rect, widths: Vec<u8> },
    QrCode { area: Rect, code: qrcodegen::QrCode },
}

pub struct Document {
    pub title: String,
    pub paper: Size,
    pub content: Rect,
    pub pages: Vec<Vec<Item>>,
}

pub struct Canvas<'a> {
    pub fonts: &'a Fonts,
    pub items: Vec<Item>,
}

impl<'a> Canvas<'a> {
    pub fn new(fonts: &'a Fonts) -> Self {
        Self { fonts, items: Vec::new() }
    }

    pub fn horizontal(&mut self, x: f32, y: f32, length: f32, thickness: f32) {
        self.items.push(Item::Bar(Rect::new(x, y - thickness / 2.0, length, thickness)));
    }

    pub fn vertical(&mut self, x: f32, y: f32, length: f32, thickness: f32) {
        self.items.push(Item::Bar(Rect::new(x - thickness / 2.0, y, thickness, length)));
    }

    pub fn dashed(&mut self, x: f32, y: f32, length: f32) {
        let mut offset = 0.0;
        while offset < length {
            self.horizontal(x + offset, y, 2.0_f32.min(length - offset), STROKE);
            offset += 3.5;
        }
    }

    pub fn frame(&mut self, area: Rect) {
        let half = STROKE / 2.0;
        self.horizontal(area.x - half, area.y, area.width + STROKE, STROKE);
        self.horizontal(area.x - half, area.bottom(), area.width + STROKE, STROKE);
        self.vertical(area.x, area.y, area.height, STROKE);
        self.vertical(area.right(), area.y, area.height, STROKE);
    }

    pub fn line(&mut self, area: Rect, text: &str, style: Style, align: Align) {
        if !text.is_empty() {
            let block = self.fonts.single_line(text, style, area.width, align);
            self.place(area, text, block);
        }
    }

    pub fn paragraph(&mut self, area: Rect, text: &str, style: Style, align: Align) {
        if !text.is_empty() {
            let block = self.fonts.fitted_paragraph(text, style, area.width, area.height, align);
            self.place(area, text, block);
        }
    }

    pub fn top_paragraph(&mut self, area: Rect, text: &str, style: Style, align: Align) {
        if !text.is_empty() {
            let block = self.fonts.fitted_paragraph(text, style, area.width, area.height, align);
            self.push_text(area.x, area.y, text, block);
        }
    }

    pub fn broken_lines(&mut self, x: f32, y: f32, width: f32, lines: &[String], style: Style, align: Align) {
        if !lines.is_empty() {
            let text = lines.join("\n");
            let block = self.fonts.broken_lines(&text, style, width, align);
            self.push_text(x, y, &text, block);
        }
    }

    pub fn labeled(&mut self, area: Rect, label: &str, value: &str, align: Align, style: Style) {
        if align == Align::Center {
            let inner = self.labeled_frame(area, label);
            self.line(inner, value, style, align);
        } else {
            self.field(area, label, value, align, style);
        }
    }

    fn labeled_frame(&mut self, area: Rect, label: &str) -> Rect {
        self.frame(area);
        let mut inner = area.inset(PADDING, PADDING * 0.5);
        self.line(inner.take_top(LABEL_HEIGHT), label, LABEL, Align::Left);
        inner
    }

    pub fn field(&mut self, area: Rect, label: &str, value: &str, align: Align, style: Style) {
        let mut inner = self.labeled_frame(area, label);
        let wraps = align == Align::Left
            && self.fonts.overflows(value, style, inner.width)
            && self.fonts.paragraph(value, style, inner.width, align).height <= inner.height + 0.01;
        if wraps {
            self.top_paragraph(Rect { height: f32::MAX, ..inner }, value, style, align);
        } else {
            let height = self.fonts.line_height(style);
            self.line(inner.take_top(height), value, style, align);
        }
    }

    pub fn labeled_height(fonts: &Fonts, value: &str, width: f32, style: Style) -> f32 {
        let width = width - 2.0 * PADDING;
        let lines = if fonts.overflows(value, style, width) { value } else { "" };
        fonts.paragraph(lines, style, width, Align::Left).height + LABEL_HEIGHT + PADDING
    }

    pub fn barcode(&mut self, area: Rect, content: &str) {
        self.items.push(Item::Barcode { area, widths: code128::encode(content) });
    }

    pub fn qr_code(&mut self, area: Rect, content: &str) -> bool {
        let code = encode_qr(content);
        let drawn = code.is_some();
        self.items.extend(code.map(|code| Item::QrCode { area, code }));
        drawn
    }

    fn place(&mut self, area: Rect, text: &str, block: TextBlock) {
        let y = area.y + ((area.height - block.height) / 2.0).max(0.0);
        self.push_text(area.x, y, text, block);
    }

    fn push_text(&mut self, x: f32, y: f32, text: &str, block: TextBlock) {
        self.items.push(Item::Text { x, y, content: text.to_owned(), block });
    }
}

fn encode_qr(content: &str) -> Option<qrcodegen::QrCode> {
    use qrcodegen::{QrCode, QrCodeEcc, QrSegment, Version};
    if content.is_empty() {
        return None;
    }
    let segments = [QrSegment::make_bytes(content.as_bytes())];
    QrCode::encode_segments_advanced(&segments, QrCodeEcc::Medium, Version::MIN, Version::MAX, None, false).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_code_keeps_error_correction_level_m() {
        assert!(
            encode_qr("https://exemplo.gov.br/?p=ç").unwrap().error_correction_level() == qrcodegen::QrCodeEcc::Medium
        );
        assert!(encode_qr("").is_none());
    }
}
