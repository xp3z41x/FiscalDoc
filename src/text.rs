use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{Result, w};

pub const UNITS_PER_MM: f32 = 96.0 / 25.4;
const UNITS_PER_POINT: f32 = 96.0 / 72.0;
const SMALLEST_POINTS: f32 = 4.0;
const SHORTEST_SHRINK: f32 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub points: f32,
    pub bold: bool,
}

impl Style {
    pub const fn regular(points: f32) -> Self {
        Self { points, bold: false }
    }

    pub const fn bold(points: f32) -> Self {
        Self { points, bold: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Breaks {
    Words,
    Explicit,
    Ellipsis,
}

pub struct TextBlock {
    pub layout: IDWriteTextLayout,
    pub width: f32,
    pub height: f32,
}

pub struct Fonts {
    factory: IDWriteFactory,
}

impl Fonts {
    pub fn new() -> Result<Self> {
        let factory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        Ok(Self { factory })
    }

    pub fn single_line(&self, text: &str, style: Style, width: f32, align: Align) -> TextBlock {
        let natural = self.block(text, style, None, Align::Left);
        let shrink = if natural.width > width { 0.98 * width / natural.width } else { 1.0 };
        let style = Style { points: (style.points * shrink).max(SMALLEST_POINTS.min(style.points)), ..style };
        self.shape(text, style, Some(width), align, Breaks::Ellipsis).expect("DirectWrite text layout")
    }

    pub fn broken_lines(&self, text: &str, style: Style, width: f32, align: Align) -> TextBlock {
        self.shape(text, style, Some(width), align, Breaks::Explicit).expect("DirectWrite text layout")
    }

    pub fn overflows(&self, text: &str, style: Style, width: f32) -> bool {
        self.block(text, style, None, Align::Left).width > width / SHORTEST_SHRINK
    }

    pub fn paragraph(&self, text: &str, style: Style, width: f32, align: Align) -> TextBlock {
        self.block(text, style, Some(width), align)
    }

    pub fn fitted_paragraph(&self, text: &str, mut style: Style, width: f32, height: f32, align: Align) -> TextBlock {
        loop {
            let block = self.paragraph(text, style, width, align);
            if block.height <= height || style.points <= SMALLEST_POINTS {
                return block;
            }
            style.points -= 0.25;
        }
    }

    pub fn line_height(&self, style: Style) -> f32 {
        self.block("X", style, None, Align::Left).height
    }

    pub fn lines(&self, text: &str, style: Style, width: f32) -> Vec<String> {
        if text.is_empty() {
            return Vec::new();
        }
        let block = self.paragraph(text, style, width, Align::Left);
        let mut count = 0;
        let mut metrics = Vec::new();
        unsafe {
            let _ = block.layout.GetLineMetrics(None, &mut count);
            metrics.resize(count as usize, DWRITE_LINE_METRICS::default());
            block.layout.GetLineMetrics(Some(&mut metrics), &mut count).expect("DirectWrite line metrics");
        }
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let mut start = 0;
        metrics
            .iter()
            .map(|line| {
                let end = start + line.length as usize;
                let content = String::from_utf16_lossy(&utf16[start..end]);
                start = end;
                content.trim_end().to_owned()
            })
            .collect()
    }

    fn block(&self, text: &str, style: Style, width: Option<f32>, align: Align) -> TextBlock {
        self.shape(text, style, width, align, Breaks::Words).expect("DirectWrite text layout")
    }

    fn shape(&self, text: &str, style: Style, width: Option<f32>, align: Align, breaks: Breaks) -> Result<TextBlock> {
        let weight = if style.bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let max_width = width.map_or(f32::from(u16::MAX), |mm| mm.max(0.0) * UNITS_PER_MM);
        unsafe {
            let format = self.factory.CreateTextFormat(
                w!("Times New Roman"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                style.points * UNITS_PER_POINT,
                w!("pt-BR"),
            )?;
            format.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            format.SetWordWrapping(match breaks {
                Breaks::Words => DWRITE_WORD_WRAPPING_EMERGENCY_BREAK,
                Breaks::Explicit | Breaks::Ellipsis => DWRITE_WORD_WRAPPING_NO_WRAP,
            })?;
            if breaks == Breaks::Ellipsis {
                let sign = self.factory.CreateEllipsisTrimmingSign(&format)?;
                let trimming =
                    DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                format.SetTrimming(&trimming, &sign)?;
            }
            let layout = self.factory.CreateTextLayout(&utf16, &format, max_width, 0.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok(TextBlock {
                layout,
                width: metrics.widthIncludingTrailingWhitespace / UNITS_PER_MM,
                height: metrics.height / UNITS_PER_MM,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_cover_the_whole_text() {
        let fonts = Fonts::new().unwrap();
        let text = "uma descrição razoavelmente longa de produto SEMESPACOSEMESPACOSEMESPACO\nfim";
        let lines = fonts.lines(text, Style::regular(6.0), 15.0);
        assert!(lines.len() > 3);
        assert_eq!(lines.last().unwrap(), "fim");
        let squash = |s: &str| s.split_whitespace().collect::<String>();
        assert_eq!(squash(&lines.concat()), squash(text));
    }

    #[test]
    fn broken_lines_keep_the_measured_height() {
        let fonts = Fonts::new().unwrap();
        let style = Style::regular(6.0);
        let words = ["aprox.", "LTDA", "peça", "de", "reposição", "para", "motor", "AB-1234/56", "nº", "conforme"];
        for seed in 0..400usize {
            let text: Vec<&str> = (0..40).map(|i| words[(seed * 7 + i * i * (seed % 13 + 1)) % words.len()]).collect();
            let lines = fonts.lines(&text.join(" "), style, 41.4);
            let block = fonts.broken_lines(&lines.join("\n"), style, 41.4, Align::Left);
            assert!((block.height - lines.len() as f32 * fonts.line_height(style)).abs() < 0.05);
        }
    }

    #[test]
    fn long_single_lines_shrink_to_their_box() {
        let fonts = Fonts::new().unwrap();
        let block = fonts.single_line("123.456.789.012,00", Style::regular(7.0), 15.0, Align::Right);
        assert!(block.width <= 15.1, "{}", block.width);
    }
}
