use crate::geometry::{Rect, Size};

const PAGE_GAP: f32 = 18.0;
const SIDE_GAP: f32 = 24.0;
const MIN_ZOOM: f32 = 0.1;
const MAX_ZOOM: f32 = 5.0;
const MM_PER_INCH: f32 = 25.4;
const DEFAULT_DPI: f32 = 96.0;
const TRACK_INSET: f32 = 9.0;
const THUMB_THICKNESS: f32 = 7.0;
const SHORTEST_THUMB: f32 = 40.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Zoom {
    Width,
    Page,
    Factor(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub scale: f32,
    pub page: (f32, f32),
    pub pages: usize,
    pub view: (f32, f32),
    insets: (f32, f32),
    gap: f32,
    side: f32,
    dpi: f32,
}

impl Layout {
    pub fn new(paper: Size, pages: usize, zoom: Zoom, dpi: f32, view: (f32, f32), insets: (f32, f32)) -> Self {
        let interface = dpi / DEFAULT_DPI;
        let (gap, side) = ((PAGE_GAP * interface).round(), (SIDE_GAP * interface).round());
        let actual = dpi / MM_PER_INCH;
        let fit_width = (view.0 - 2.0 * side) / paper.width;
        let scale = match zoom {
            Zoom::Width => fit_width,
            Zoom::Page => fit_width.min((view.1 - insets.0 - insets.1) / paper.height),
            Zoom::Factor(factor) => factor * actual,
        };
        let scale = scale.clamp(MIN_ZOOM * actual, MAX_ZOOM * actual);
        let page = ((paper.width * scale).round(), (paper.height * scale).round());
        Self { scale, page, pages, view, insets, gap, side, dpi }
    }

    pub fn factor(&self) -> f32 {
        self.scale * MM_PER_INCH / self.dpi
    }

    pub fn page_area(&self, index: usize, scroll: (f32, f32)) -> Rect {
        let left = ((self.view.0 - self.page.0) / 2.0).round().max(self.side);
        Rect::new(left - scroll.0, self.page_top(index) - scroll.1, self.page.0, self.page.1)
    }

    pub fn clamp(&self, scroll: (f32, f32)) -> (f32, f32) {
        let range = self.range();
        (scroll.0.clamp(0.0, range.0), scroll.1.clamp(0.0, range.1))
    }

    pub fn current_page(&self, scroll: f32) -> usize {
        let range = self.range().1;
        let progress = if range > 0.0 { (scroll / range).clamp(0.0, 1.0) } else { 0.0 };
        let visible = self.view.1 - self.insets.0 - self.insets.1;
        self.page_at(scroll + self.insets.0 + visible * progress)
    }

    pub fn next_page(&self, scroll: f32) -> f32 {
        (1..self.pages)
            .map(|index| self.page_top(index) - self.insets.0)
            .find(|top| *top > scroll + 1.0)
            .unwrap_or(self.range().1)
    }

    pub fn page_start(&self, scroll: f32) -> f32 {
        let step = self.page.1 + self.gap;
        (scroll / step).round() * step
    }

    pub fn previous_page(&self, scroll: f32) -> f32 {
        (0..self.current_page(scroll))
            .rev()
            .map(|index| self.page_top(index) - self.insets.0)
            .find(|top| *top < scroll - 1.0)
            .unwrap_or(0.0)
    }

    pub fn follow(&self, old: &Self, scroll: (f32, f32), point: (f32, f32)) -> (f32, f32) {
        let anchor = point.1 - self.insets.0 + old.insets.0;
        let index = old.page_at(scroll.1 + anchor);
        let (before, after) = (old.page_area(index, scroll), self.page_area(index, (0.0, 0.0)));
        let x = (point.0 + (old.view.0 - self.view.0) / 2.0 - before.x) / before.width;
        let y = (anchor - before.y) / before.height;
        self.clamp((after.x + x * after.width - point.0, after.y + y * after.height - point.1))
    }

    pub fn thumb(&self, axis: Axis, scroll: (f32, f32)) -> Option<Rect> {
        let interface = self.dpi / DEFAULT_DPI;
        let (track, range, view, position) = self.track(axis, scroll);
        if range <= 0.5 {
            return None;
        }
        let length = (track * view / (view + range)).max(SHORTEST_THUMB * interface).min(track);
        let offset = (track - length) * position / range;
        let (inset, thickness) = (TRACK_INSET * interface, THUMB_THICKNESS * interface);
        Some(match axis {
            Axis::Vertical => Rect::new(self.view.0 - inset - thickness, self.insets.0 + offset, thickness, length),
            Axis::Horizontal => {
                Rect::new(self.side + offset, self.view.1 - self.insets.1 - thickness, length, thickness)
            }
        })
    }

    pub fn dragged(&self, axis: Axis, scroll: (f32, f32), distance: f32) -> (f32, f32) {
        let Some(thumb) = self.thumb(axis, scroll) else { return self.clamp(scroll) };
        let (track, range, ..) = self.track(axis, scroll);
        let length = if axis == Axis::Vertical { thumb.height } else { thumb.width };
        let moved = distance * range / (track - length).max(1.0);
        self.clamp(match axis {
            Axis::Vertical => (scroll.0, scroll.1 + moved),
            Axis::Horizontal => (scroll.0 + moved, scroll.1),
        })
    }

    pub fn range(&self) -> (f32, f32) {
        let width = self.page.0 + 2.0 * self.side;
        let height = self.page_top(self.pages) - self.gap + self.insets.1;
        ((width - self.view.0).max(0.0), (height - self.view.1).max(0.0))
    }

    fn track(&self, axis: Axis, scroll: (f32, f32)) -> (f32, f32, f32, f32) {
        let range = self.range();
        match axis {
            Axis::Vertical => (self.view.1 - self.insets.0 - self.side, range.1, self.view.1, scroll.1),
            Axis::Horizontal => (self.view.0 - 2.0 * self.side, range.0, self.view.0, scroll.0),
        }
    }

    fn page_top(&self, index: usize) -> f32 {
        self.insets.0 + index as f32 * (self.page.1 + self.gap)
    }

    fn page_at(&self, y: f32) -> usize {
        let index = ((y - self.insets.0) / (self.page.1 + self.gap)).max(0.0) as usize;
        index.min(self.pages - 1)
    }
}

pub fn zoomed(factor: f32, ratio: f32) -> Zoom {
    Zoom::Factor((factor * ratio).clamp(MIN_ZOOM, MAX_ZOOM))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::A4;

    const VIEW: (f32, f32) = (1000.0, 900.0);
    const INSETS: (f32, f32) = (72.0, 68.0);

    fn layout(pages: usize, zoom: Zoom) -> Layout {
        Layout::new(A4, pages, zoom, 96.0, VIEW, INSETS)
    }

    #[test]
    fn fit_modes_keep_the_page_clear_of_the_glass() {
        assert_eq!(layout(3, Zoom::Width).range().0, 0.0);
        let page = layout(1, Zoom::Page);
        let area = page.page_area(0, (0.0, 0.0));
        assert!(page.range().1 <= 1.0 && area.y >= INSETS.0 && area.bottom() <= VIEW.1 - INSETS.1 + 1.0);
    }

    #[test]
    fn page_keys_visit_every_page_and_never_stall() {
        for factor in [0.1, 0.3, 1.0, 3.0] {
            let layout = layout(5, Zoom::Factor(factor));
            let end = layout.range().1;
            let mut scroll = 0.0;
            for _ in 0..5 {
                scroll = layout.clamp((0.0, layout.next_page(scroll))).1;
            }
            assert_eq!(layout.current_page(end), if end > 0.0 { 4 } else { 0 });
            assert_eq!(layout.current_page(scroll), layout.current_page(end));
            for _ in 0..5 {
                scroll = layout.clamp((0.0, layout.previous_page(scroll))).1;
            }
            assert_eq!(scroll, 0.0);
        }
    }

    #[test]
    fn next_page_never_skips_content() {
        for (pages, factor) in [(20, 0.5), (30, 0.67), (7, 0.3), (12, 1.0)] {
            let layout = layout(pages, Zoom::Factor(factor));
            let seen = VIEW.1 - INSETS.0 - INSETS.1;
            let mut scroll = 0.0;
            while scroll < layout.range().1 {
                let next = layout.clamp((0.0, layout.next_page(scroll))).1;
                let step = seen.max(layout.page.1 + layout.gap) + 1.0;
                assert!(next > scroll && next - scroll <= step, "{pages} {factor}: {scroll} {next}");
                scroll = next;
            }
        }
    }

    #[test]
    fn aligning_to_a_page_settles_at_once() {
        let layout = Layout::new(A4, 9, Zoom::Page, 96.0, (640.0, 1400.0), INSETS);
        let align = |scroll: f32| layout.clamp((0.0, layout.page_start(scroll))).1;
        for part in 0..=20 {
            let once = align(layout.range().1 * part as f32 / 20.0);
            assert_eq!(align(once), once);
        }
    }

    #[test]
    fn resizing_keeps_the_horizontal_centre() {
        let zoom = Zoom::Factor(2.0);
        let before = layout(1, zoom);
        let after = Layout::new(A4, 1, zoom, 96.0, (1300.0, 900.0), INSETS);
        let centre = before.range().0 / 2.0;
        let there = after.follow(&before, (centre, 0.0), (650.0, INSETS.0));
        assert!((there.0 - after.range().0 / 2.0).abs() <= 1.0);
        assert!((before.follow(&after, there, (500.0, INSETS.0)).0 - centre).abs() <= 2.0);
    }

    #[test]
    fn next_page_reveals_the_rest_of_the_last_page() {
        let layout = layout(1, Zoom::Factor(3.0));
        assert!(layout.range().1 > 0.0);
        assert_eq!(layout.next_page(0.0), layout.range().1);
    }

    #[test]
    fn moving_to_another_monitor_keeps_the_top_of_the_page() {
        let before = layout(3, Zoom::Width);
        let after = Layout::new(A4, 3, Zoom::Width, 144.0, (1500.0, 1350.0), (108.0, 102.0));
        assert!(after.follow(&before, (0.0, 0.0), (500.0, 108.0)).1.abs() < 1.0);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_cursor() {
        let (before, after) = (layout(3, Zoom::Factor(2.0)), layout(3, Zoom::Factor(2.2)));
        let (scroll, point) = ((300.0, 3000.0), (400.0, 350.0));
        let back = before.follow(&after, after.follow(&before, scroll, point), point);
        assert!((back.0 - scroll.0).abs() <= 2.0 && (back.1 - scroll.1).abs() <= 2.0, "{back:?}");
    }

    #[test]
    fn dragging_the_thumb_reaches_both_ends() {
        let layout = layout(6, Zoom::Factor(2.0));
        for (axis, end) in [(Axis::Vertical, layout.range().1), (Axis::Horizontal, layout.range().0)] {
            let position = |scroll: (f32, f32)| if axis == Axis::Vertical { scroll.1 } else { scroll.0 };
            assert_eq!(position(layout.dragged(axis, (0.0, 0.0), 5000.0)), end);
            assert_eq!(position(layout.dragged(axis, layout.range(), -5000.0)), 0.0);
        }
        let short = Layout::new(A4, 1, Zoom::Page, 96.0, VIEW, INSETS);
        assert!(short.thumb(Axis::Horizontal, (0.0, 0.0)).is_none());
        assert_eq!(short.dragged(Axis::Vertical, (0.0, 500.0), 1.0), short.clamp((0.0, 500.0)));
    }
}
