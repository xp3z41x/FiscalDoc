use crate::geometry::Rect;

const MARGIN: f32 = 10.0;
const BAR_HEIGHT: f32 = 50.0;
const PILL_HEIGHT: f32 = 46.0;
const PILL_PADDING: f32 = 6.0;
const GROUP_GAP: f32 = 13.0;
const BUTTON_HEIGHT: f32 = 34.0;
const CAPTION_WIDTH: f32 = 42.0;
const EMBLEM: f32 = 32.0;
const CARD: (f32, f32) = (500.0, 292.0);
const NOTICE: (f32, f32) = (560.0, 46.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Open,
    Print,
    PreviousPage,
    NextPage,
    ZoomOut,
    ActualSize,
    ZoomIn,
    FitWidth,
    FitPage,
    Choose,
    Minimize,
    Maximize,
    Close,
}

impl Control {
    pub const COUNT: usize = 13;

    pub fn is_caption(self) -> bool {
        matches!(self, Self::Minimize | Self::Maximize | Self::Close)
    }
}

pub struct Chrome {
    pub scale: f32,
    pub bar: Rect,
    pub emblem: Rect,
    pub title: Rect,
    pub pill: Option<Rect>,
    pub pager: Option<Rect>,
    pub dividers: Vec<Rect>,
    pub card: Option<Rect>,
    pub notice: Rect,
    pub controls: Vec<(Control, Rect)>,
}

impl Chrome {
    pub fn arrange(view: (f32, f32), scale: f32, pages: Option<usize>) -> Self {
        let (width, height) = (view.0 / scale, view.1 / scale);
        let bar = Rect::new(MARGIN, MARGIN, width - 2.0 * MARGIN, BAR_HEIGHT);
        let button_top = bar.y + (BAR_HEIGHT - BUTTON_HEIGHT) / 2.0;
        let button = |x: f32, width: f32| Rect::new(x, button_top, width, BUTTON_HEIGHT);
        let emblem = Rect::new(bar.x + 9.0, bar.y + (BAR_HEIGHT - EMBLEM) / 2.0, EMBLEM, EMBLEM);
        let open = button(emblem.right() + 8.0, 84.0);
        let print = button(open.right() + 4.0, 102.0);
        let captions = bar.right() - 8.0 - 3.0 * CAPTION_WIDTH;
        let caption = |index: f32| button(captions + index * CAPTION_WIDTH, CAPTION_WIDTH);
        let room = (print.right() + 14.0, captions - 14.0);
        let half = (width / 2.0 - room.0).min(room.1 - width / 2.0);
        let title = if half > 130.0 {
            Rect::new(width / 2.0 - half, bar.y, 2.0 * half, BAR_HEIGHT)
        } else {
            Rect::new(room.0, bar.y, (room.1 - room.0).max(0.0), BAR_HEIGHT)
        };
        let mut chrome = Self {
            scale,
            bar,
            emblem,
            title,
            pill: None,
            pager: None,
            dividers: Vec::new(),
            card: None,
            notice: {
                let wide = NOTICE.0.min(width - 2.0 * MARGIN);
                Rect::new((width - wide) / 2.0, height - 2.0 * MARGIN - PILL_HEIGHT - NOTICE.1 - 4.0, wide, NOTICE.1)
            },
            controls: vec![(Control::Open, open), (Control::Print, print)],
        };
        match pages {
            Some(pages) => chrome.add_pill(width, height, pages > 1),
            None => chrome.add_card(width, height),
        }
        chrome.controls.extend([
            (Control::Minimize, caption(0.0)),
            (Control::Maximize, caption(1.0)),
            (Control::Close, caption(2.0)),
        ]);
        chrome.magnify(scale);
        chrome
    }

    pub fn insets(scale: f32) -> (f32, f32) {
        let top = (2.0 * MARGIN + BAR_HEIGHT + 2.0) * scale;
        let bottom = (2.0 * MARGIN + PILL_HEIGHT + 2.0) * scale;
        (top.round(), bottom.round())
    }

    pub fn control_at(&self, x: f32, y: f32) -> Option<Control> {
        self.controls.iter().find(|(_, area)| area.contains(x, y)).map(|(control, _)| *control)
    }

    fn add_pill(&mut self, width: f32, height: f32, paged: bool) {
        const PAGES: [(Option<Control>, f32); 3] =
            [(Some(Control::PreviousPage), 36.0), (None, 74.0), (Some(Control::NextPage), 36.0)];
        const ZOOM: [(Option<Control>, f32); 3] =
            [(Some(Control::ZoomOut), 36.0), (Some(Control::ActualSize), 60.0), (Some(Control::ZoomIn), 36.0)];
        const FIT: [(Option<Control>, f32); 2] = [(Some(Control::FitWidth), 76.0), (Some(Control::FitPage), 72.0)];
        let groups: Vec<&[(Option<Control>, f32)]> = if paged { vec![&PAGES, &ZOOM, &FIT] } else { vec![&ZOOM, &FIT] };
        let content: f32 = groups.iter().flat_map(|group| group.iter()).map(|(_, width)| width).sum();
        let total = content + (groups.len() - 1) as f32 * GROUP_GAP + 2.0 * PILL_PADDING;
        let pill = Rect::new((width - total) / 2.0, height - MARGIN - PILL_HEIGHT, total, PILL_HEIGHT);
        let mut x = pill.x + PILL_PADDING;
        let top = pill.y + (PILL_HEIGHT - BUTTON_HEIGHT) / 2.0;
        for (index, group) in groups.into_iter().enumerate() {
            if index > 0 {
                self.dividers.push(Rect::new(x + GROUP_GAP / 2.0 - 0.5, top + 7.0, 1.0, BUTTON_HEIGHT - 14.0));
                x += GROUP_GAP;
            }
            for (control, width) in group {
                let area = Rect::new(x, top, *width, BUTTON_HEIGHT);
                match control {
                    Some(control) => self.controls.push((*control, area)),
                    None => self.pager = Some(area),
                }
                x += width;
            }
        }
        self.pill = Some(pill);
    }

    fn add_card(&mut self, width: f32, height: f32) {
        let top = 2.0 * MARGIN + BAR_HEIGHT;
        let size = (CARD.0.min(width - 2.0 * MARGIN), CARD.1.min(height - top - MARGIN));
        let y = top + (height - top - MARGIN - size.1) / 2.0;
        let card = Rect::new((width - size.0) / 2.0, y, size.0, size.1);
        self.controls.push((Control::Choose, Rect::new(width / 2.0 - 88.0, card.bottom() - 68.0, 176.0, 40.0)));
        self.card = Some(card);
    }

    fn magnify(&mut self, scale: f32) {
        let areas = [&mut self.bar, &mut self.emblem, &mut self.title, &mut self.notice];
        let optional = self.pill.iter_mut().chain(&mut self.pager).chain(&mut self.card).chain(&mut self.dividers);
        let controls = self.controls.iter_mut().map(|(_, area)| area);
        for area in areas.into_iter().chain(optional).chain(controls) {
            let (left, top) = ((area.x * scale).round(), (area.y * scale).round());
            let (right, bottom) = ((area.right() * scale).round(), (area.bottom() * scale).round());
            *area = Rect::new(left, top, right - left, bottom - top);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_stay_inside_the_window_without_overlapping() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for size in [(640.0, 440.0), (1000.0, 900.0), (2560.0, 1400.0)] {
                for pages in [None, Some(1), Some(12)] {
                    let view = (size.0 * scale, size.1 * scale);
                    let chrome = Chrome::arrange(view, scale, pages);
                    for (index, (control, area)) in chrome.controls.iter().enumerate() {
                        assert!(area.x >= 0.0 && area.right() <= view.0 && area.bottom() <= view.1, "{control:?}");
                        for (other, second) in &chrome.controls[index + 1..] {
                            let apart = area.right() <= second.x
                                || second.right() <= area.x
                                || area.bottom() <= second.y
                                || second.bottom() <= area.y;
                            assert!(apart, "{control:?} {other:?}");
                        }
                        let center = (area.x + area.width / 2.0, area.y + area.height / 2.0);
                        assert_eq!(chrome.control_at(center.0, center.1), Some(*control));
                    }
                    assert!(chrome.title.width > 100.0 * scale);
                }
            }
        }
    }

    #[test]
    fn page_controls_exist_only_for_several_pages() {
        let has_pager = |pages| {
            let chrome = Chrome::arrange((1000.0, 800.0), 1.0, pages);
            chrome.controls.iter().any(|(control, _)| *control == Control::NextPage)
        };
        assert!(has_pager(Some(2)));
        assert!(!has_pager(Some(1)) && !has_pager(None));
    }
}
