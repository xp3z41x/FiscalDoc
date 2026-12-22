use crate::canvas::{Canvas, Document, HAIRLINE, LABEL, LABEL_HEIGHT, PADDING, STROKE};
use crate::geometry::{Rect, Size};
use crate::text::{Align, Fonts, Style};

const SECTION: Style = Style::bold(5.5);
const COLUMN_TITLE: Style = Style::regular(5.0);
const SECTION_HEIGHT: f32 = 4.2;
const COLUMN_TITLE_HEIGHT: f32 = 5.0;
const BOX_LABEL_HEIGHT: f32 = 3.0;
const ROW_PADDING: f32 = 0.35;

#[derive(Clone, Copy)]
pub struct Setup {
    pub paper: Size,
    pub content: Rect,
    pub header_height: f32,
    pub first_page_extra: f32,
    pub field_height: f32,
    pub value_points: f32,
    pub body_points: f32,
}

pub struct Field<'t> {
    label: &'t str,
    value: String,
    weight: f32,
    align: Align,
    bold: bool,
}

impl<'t> Field<'t> {
    pub fn new(label: &'t str, value: impl Into<String>, weight: f32) -> Self {
        Self { label, value: value.into(), weight, align: Align::Left, bold: false }
    }

    pub fn right(self) -> Self {
        Self { align: Align::Right, ..self }
    }

    pub fn center(self) -> Self {
        Self { align: Align::Center, ..self }
    }

    pub fn bold(self) -> Self {
        Self { bold: true, ..self }
    }
}

pub struct Column {
    title: &'static str,
    weight: f32,
    align: Align,
    wrap: bool,
}

impl Column {
    pub const fn text(title: &'static str, weight: f32) -> Self {
        Self { title, weight, align: Align::Left, wrap: true }
    }

    pub const fn code(title: &'static str, weight: f32) -> Self {
        Self { title, weight, align: Align::Center, wrap: false }
    }

    pub const fn number(title: &'static str, weight: f32) -> Self {
        Self { title, weight, align: Align::Right, wrap: false }
    }
}

#[derive(Default)]
pub struct Row {
    pub cells: Vec<String>,
    pub note: String,
}

impl<const N: usize> From<[String; N]> for Row {
    fn from(cells: [String; N]) -> Self {
        Self { cells: cells.into(), note: String::new() }
    }
}

struct MeasuredRow {
    cells: Vec<Vec<String>>,
    note: Vec<String>,
}

impl MeasuredRow {
    fn body_lines(&self) -> usize {
        self.cells.iter().map(Vec::len).max().unwrap_or(0).max(1)
    }

    fn body_height(&self, line_height: f32) -> f32 {
        self.body_lines() as f32 * line_height + ROW_PADDING
    }

    fn height(&self, line_height: f32) -> f32 {
        (self.body_lines() + self.note.len()) as f32 * line_height + 2.0 * ROW_PADDING
    }
}

pub struct Flow<'a> {
    fonts: &'a Fonts,
    setup: Setup,
    pages: Vec<Canvas<'a>>,
    y: f32,
    fresh: bool,
    current_section: Option<String>,
    pending_section: Option<String>,
}

impl<'a> Flow<'a> {
    pub fn new(fonts: &'a Fonts, setup: Setup) -> Self {
        Self {
            fonts,
            setup,
            pages: vec![Canvas::new(fonts)],
            y: setup.content.y + setup.header_height + setup.first_page_extra,
            fresh: true,
            current_section: None,
            pending_section: None,
        }
    }

    pub fn canvas(&mut self) -> &mut Canvas<'a> {
        self.pages.last_mut().expect("flow always has a page")
    }

    pub fn section(&mut self, title: &str) {
        self.current_section = Some(title.to_uppercase());
        self.pending_section = self.current_section.clone();
    }

    pub fn place(&mut self, height: f32) -> Rect {
        self.reserve(height);
        let content = self.setup.content;
        let area = Rect::new(content.x, self.y, content.width, height);
        self.y += height;
        area
    }

    pub fn fields(&mut self, fields: &[Field]) {
        let areas = self.place(self.fields_height(fields)).columns(&weights_of(fields));
        for (field, area) in fields.iter().zip(areas) {
            let style = self.style_of(field);
            self.canvas().field(area, field.label, &field.value, field.align, style);
        }
    }

    pub fn table_under(&mut self, fields: &[Field], columns: &[Column], rows: Vec<Row>) {
        let rows = self.measure_rows(columns, rows);
        let first_row = rows.first().map_or(0.0, |row| row.height(self.fonts.line_height(self.body())));
        self.keep_section(self.fields_height(fields) + COLUMN_TITLE_HEIGHT + first_row);
        self.fields(fields);
        self.draw_table(columns, &rows, None);
    }

    fn fields_height(&self, fields: &[Field]) -> f32 {
        let widths = Rect { height: 0.0, ..self.setup.content }.columns(&weights_of(fields));
        fields
            .iter()
            .zip(widths)
            .filter(|(field, _)| field.align == Align::Left)
            .map(|(field, area)| Canvas::labeled_height(self.fonts, &field.value, area.width, self.style_of(field)))
            .fold(self.setup.field_height, f32::max)
    }

    fn style_of(&self, field: &Field) -> Style {
        Style { points: self.setup.value_points, bold: field.bold }
    }

    pub fn grid<'t>(&mut self, fields: impl IntoIterator<Item = Field<'t>>, per_row: usize) {
        let mut fields = fields.into_iter().peekable();
        while fields.peek().is_some() {
            let mut row: Vec<Field> = fields.by_ref().take(per_row).collect();
            row.resize_with(per_row, || Field::new("", "", 1.0));
            self.keep_section(self.fields_height(&row));
            self.fields(&row);
        }
    }

    pub fn text_box(&mut self, label: &str, content: &str, min_height: f32) {
        self.text_box_beside(label, content, min_height, None);
    }

    pub fn text_box_beside(&mut self, label: &str, content: &str, min_height: f32, side: Option<(&str, f32)>) {
        let width = self.setup.content.width - side.map_or(0.0, |(_, width)| width);
        let line_height = self.fonts.line_height(self.body());
        let lines = self.fonts.lines(content, self.body(), width - 2.0 * PADDING);
        let mut rest = lines.as_slice();
        loop {
            let least = BOX_LABEL_HEIGHT + rest.len().min(3) as f32 * line_height + PADDING;
            self.reserve(least.max(if rest.len() <= 3 { min_height } else { 0.0 }));
            let available = self.bottom() - self.y;
            let capacity = ((available - BOX_LABEL_HEIGHT - PADDING) / line_height + 0.01).max(1.0) as usize;
            let (now, later) = rest.split_at(rest.len().min(capacity));
            let needed = BOX_LABEL_HEIGHT + now.len() as f32 * line_height + PADDING;
            let height = if later.is_empty() { needed.max(min_height).min(available.max(needed)) } else { available };

            let row = self.place(height);
            let main = Rect { width, ..row };
            self.labeled_box(main, label);
            let (x, y) = (main.x + PADDING, main.y + BOX_LABEL_HEIGHT);
            let body = self.body();
            self.canvas().broken_lines(x, y, width - 2.0 * PADDING, now, body, Align::Left);
            if let Some((label, side_width)) = side {
                self.labeled_box(Rect { x: main.right(), width: side_width, ..row }, label);
            }
            rest = later;
            if rest.is_empty() {
                break;
            }
        }
    }

    pub fn text_box_height(&self, content: &str, width: f32, min_height: f32) -> f32 {
        let lines = self.fonts.lines(content, self.body(), width - 2.0 * PADDING).len();
        (BOX_LABEL_HEIGHT + lines as f32 * self.fonts.line_height(self.body()) + PADDING).max(min_height)
    }

    pub fn table(&mut self, columns: &[Column], rows: Vec<Row>) {
        self.lay_table(columns, rows, None);
    }

    pub fn stretched_table(&mut self, columns: &[Column], rows: Vec<Row>, footer_height: f32) {
        self.lay_table(columns, rows, Some(footer_height));
    }

    fn lay_table(&mut self, columns: &[Column], rows: Vec<Row>, stretch: Option<f32>) {
        let rows = self.measure_rows(columns, rows);
        self.draw_table(columns, &rows, stretch);
    }

    fn column_areas(&self, columns: &[Column]) -> Vec<Rect> {
        let weights: Vec<f32> = columns.iter().map(|column| column.weight).collect();
        let content = self.setup.content;
        Rect::new(content.x, 0.0, content.width, COLUMN_TITLE_HEIGHT).columns(&weights)
    }

    fn measure_rows(&self, columns: &[Column], rows: Vec<Row>) -> Vec<MeasuredRow> {
        let areas = self.column_areas(columns);
        let line_height = self.fonts.line_height(self.body());
        let page_body = self.setup.content.height - self.setup.header_height - SECTION_HEIGHT - COLUMN_TITLE_HEIGHT;
        let max_lines = ((page_body - 2.0 * ROW_PADDING) / line_height).max(2.0) as usize;
        rows.into_iter().flat_map(|row| self.measure_row(columns, &areas, row, max_lines)).collect()
    }

    fn draw_table(&mut self, columns: &[Column], rows: &[MeasuredRow], stretch: Option<f32>) {
        let areas = self.column_areas(columns);
        let content = self.setup.content;
        let line_height = self.fonts.line_height(self.body());
        let footer = stretch.unwrap_or(0.0);

        let mut index = 0;
        loop {
            let row_height = rows.get(index).map_or(0.0, |row| row.height(line_height));
            self.keep_section(COLUMN_TITLE_HEIGHT + row_height);
            let top = self.y;
            self.y += COLUMN_TITLE_HEIGHT;
            for (column, area) in columns.iter().zip(&areas) {
                let area = Rect { y: top, ..*area }.inset(0.4, 0.2);
                self.canvas().paragraph(area, column.title, COLUMN_TITLE, Align::Center);
            }
            self.canvas().horizontal(content.x, top + COLUMN_TITLE_HEIGHT, content.width, STROKE);

            let mut separators_top = top;
            let first = index;
            while index < rows.len() && (index == first || self.y + rows[index].height(line_height) <= self.bottom()) {
                if index > first {
                    let y = self.y;
                    self.canvas().horizontal(content.x, y, content.width - STROKE / 2.0, HAIRLINE);
                }
                let separators_end = self.y + rows[index].body_height(line_height);
                self.draw_row(columns, &areas, &rows[index], line_height);
                if !rows[index].note.is_empty() {
                    self.separators(&areas, separators_top, separators_end);
                    separators_top = self.y;
                }
                index += 1;
            }

            let done = index >= rows.len();
            let limit = self.bottom() - if done { footer } else { 0.0 };
            if stretch.is_some() {
                self.y = if self.y <= limit { limit } else { self.bottom() };
            }
            let height = self.y - top;
            let end = self.y;
            self.separators(&areas, separators_top, end);
            self.canvas().frame(Rect::new(content.x, top, content.width, height));
            if done {
                break;
            }
            self.break_page();
            self.pending_section = self.current_section.clone();
        }
    }

    fn measure_row(&self, columns: &[Column], areas: &[Rect], row: Row, max_lines: usize) -> Vec<MeasuredRow> {
        let mut cells: Vec<Vec<String>> = columns
            .iter()
            .zip(areas)
            .zip(row.cells)
            .map(|((column, area), text)| {
                if column.wrap {
                    self.fonts.lines(&text, self.body(), area.width - 2.0 * PADDING)
                } else {
                    text.split('\n').map(str::to_owned).collect()
                }
            })
            .collect();
        let mut note = self.fonts.lines(&row.note, self.body(), self.setup.content.width - 2.0 * PADDING);
        let mut pieces = Vec::new();
        while cells.iter().any(|lines| lines.len() + note.len() > max_lines && lines.len() > 1) {
            let head = cells
                .iter_mut()
                .map(|lines| {
                    let tail = lines.split_off(lines.len().min(max_lines));
                    std::mem::replace(lines, tail)
                })
                .collect();
            pieces.push(MeasuredRow { cells: head, note: Vec::new() });
        }
        while note.len() >= max_lines {
            let tail = note.split_off(max_lines - 1);
            let head = std::mem::replace(&mut note, tail);
            pieces.push(MeasuredRow { cells: std::mem::take(&mut cells), note: head });
        }
        pieces.push(MeasuredRow { cells, note });
        pieces
    }

    fn separators(&mut self, areas: &[Rect], top: f32, bottom: f32) {
        if bottom > top {
            for area in &areas[1..] {
                self.canvas().vertical(area.x, top, bottom - top, STROKE);
            }
        }
    }

    fn draw_row(&mut self, columns: &[Column], areas: &[Rect], row: &MeasuredRow, line_height: f32) {
        let y = self.y + ROW_PADDING;
        for ((column, area), lines) in columns.iter().zip(areas).zip(&row.cells) {
            let cell = Rect::new(area.x + PADDING, y, area.width - 2.0 * PADDING, line_height);
            if column.wrap {
                let body = self.body();
                self.canvas().broken_lines(cell.x, cell.y, cell.width, lines, body, column.align);
            } else {
                let mut stack = Rect { height: f32::MAX, ..cell };
                for text in lines {
                    let body = self.body();
                    self.canvas().line(stack.take_top(line_height), text, body, column.align);
                }
            }
        }
        let content = self.setup.content;
        let note_y = y + row.body_lines() as f32 * line_height;
        let body = self.body();
        let width = content.width - 2.0 * PADDING;
        self.canvas().broken_lines(content.x + PADDING, note_y, width, &row.note, body, Align::Left);
        self.y += row.height(line_height);
    }

    pub fn finish(mut self, title: String, mut header: impl FnMut(&mut Canvas<'a>, usize, usize)) -> Document {
        let total = self.pages.len();
        for (index, page) in self.pages.iter_mut().enumerate() {
            header(page, index + 1, total);
        }
        Document {
            title,
            paper: self.setup.paper,
            content: self.setup.content,
            pages: self.pages.into_iter().map(|page| page.items).collect(),
        }
    }

    pub fn finish_roll(self, title: String, header: impl FnMut(&mut Canvas<'a>, usize, usize)) -> Document {
        let end = self.y;
        let bottom_margin = self.setup.paper.height - self.bottom();
        let mut document = self.finish(title, header);
        if document.pages.len() == 1 {
            document.content.height = end - document.content.y;
            document.paper.height = end + bottom_margin;
        }
        document
    }

    fn labeled_box(&mut self, area: Rect, label: &str) {
        self.canvas().frame(area);
        let label_area = Rect::new(area.x + PADDING, area.y + 0.3, area.width - 2.0 * PADDING, LABEL_HEIGHT);
        self.canvas().line(label_area, label, LABEL, Align::Left);
    }

    fn body(&self) -> Style {
        Style::regular(self.setup.body_points)
    }

    fn bottom(&self) -> f32 {
        self.setup.content.bottom()
    }

    fn keep_section(&mut self, height: f32) {
        if self.pending_section.is_none() && !self.fits(height) {
            self.pending_section = self.current_section.clone();
        }
        self.reserve(height);
    }

    fn fits(&self, height: f32) -> bool {
        self.fresh || self.y + height <= self.bottom() + 0.01
    }

    fn reserve(&mut self, height: f32) {
        let title_height = if self.pending_section.is_some() { SECTION_HEIGHT } else { 0.0 };
        if !self.fits(title_height + height) {
            self.break_page();
        }
        if let Some(title) = self.pending_section.take() {
            let content = self.setup.content;
            let area = Rect::new(content.x + PADDING, self.y, content.width - 2.0 * PADDING, SECTION_HEIGHT);
            self.canvas().line(area, &title, SECTION, Align::Left);
            self.y += SECTION_HEIGHT;
        }
        self.fresh = false;
    }

    fn break_page(&mut self) {
        self.pages.push(Canvas::new(self.fonts));
        self.y = self.setup.content.y + self.setup.header_height;
        self.fresh = true;
    }
}

fn weights_of(fields: &[Field]) -> Vec<f32> {
    fields.iter().map(|field| field.weight).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Item;
    use crate::geometry::A4;

    const SETUP: Setup = Setup {
        paper: A4,
        content: Rect::new(5.0, 5.0, 200.0, 287.0),
        header_height: 40.0,
        first_page_extra: 0.0,
        field_height: 7.0,
        value_points: 8.0,
        body_points: 6.0,
    };
    const COLUMNS: [Column; 2] = [Column::text("A", 1.0), Column::text("B", 1.0)];

    fn draw(fonts: &Fonts, setup: Setup, fill: impl FnOnce(&mut Flow)) -> Vec<Vec<Item>> {
        let mut flow = Flow::new(fonts, setup);
        fill(&mut flow);
        flow.finish(String::new(), |_, _, _| {}).pages
    }

    fn rows(count: usize) -> Vec<Row> {
        (0..count).map(|index| [index.to_string(), "x".to_owned()].into()).collect()
    }

    fn shows(page: &[Item], text: &str) -> bool {
        page.iter().any(|item| matches!(item, Item::Text { content, .. } if content == text))
    }

    #[test]
    fn continuation_pages_repeat_the_section_title() {
        let fonts = Fonts::new().unwrap();
        let fields = || [Field::new("CAMPO", "valor", 1.0)];
        let table_after_fields = draw(&fonts, SETUP, |flow| {
            flow.section("Título");
            flow.fields(&fields());
            flow.table(&COLUMNS, rows(200));
        });
        let grid = draw(&fonts, SETUP, |flow| {
            flow.section("Título");
            flow.grid((0..150).map(|_| Field::new("CAMPO", "valor", 1.0)), 3);
        });
        for pages in [table_after_fields, grid] {
            assert!(pages.len() > 1 && pages.iter().all(|page| shows(page, "TÍTULO")));
        }
    }

    #[test]
    fn fields_over_a_table_stay_with_its_first_row() {
        let fonts = Fonts::new().unwrap();
        let pages = draw(&fonts, SETUP, |flow| {
            flow.section("Título");
            flow.place(225.0);
            let long = [Row::from(["palavra ".repeat(100), String::new()])];
            flow.table_under(&[Field::new("CAMPO", "emitente", 1.0)], &COLUMNS, long.into());
        });
        assert_eq!(pages.len(), 2);
        assert!(!shows(&pages[0], "emitente") && shows(&pages[1], "emitente") && shows(&pages[1], "TÍTULO"));
    }

    #[test]
    fn table_lines_are_continuous_and_end_at_the_frame() {
        let fonts = Fonts::new().unwrap();
        let pages = draw(&fonts, SETUP, |flow| flow.table(&COLUMNS, rows(20)));
        let bars: Vec<&Rect> =
            pages[0].iter().filter_map(|item| if let Item::Bar(area) = item { Some(area) } else { None }).collect();
        assert_eq!(
            bars.iter().filter(|bar| (bar.x + bar.width / 2.0 - 105.0).abs() < 0.01 && bar.width < 1.0).count(),
            1
        );
        assert!(bars.iter().filter(|bar| bar.height < HAIRLINE + 0.001).all(|bar| bar.right() < 205.0));
    }

    #[test]
    fn oversized_headers_do_not_stall_the_table() {
        let fonts = Fonts::new().unwrap();
        let pages = draw(&fonts, Setup { header_height: 285.0, ..SETUP }, |flow| {
            flow.table(&COLUMNS, vec![Row { note: "nota".to_owned(), ..rows(1).remove(0) }]);
        });
        assert!(pages.iter().any(|page| shows(page, "nota")));
    }
}
