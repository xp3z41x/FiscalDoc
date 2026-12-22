use crate::canvas::Document;
use crate::chrome::{Chrome, Control};
use crate::documents::{self, OpenError};
use crate::geometry::Rect;
use crate::graphics::{CORAL, Engine, Face, INK, Lines, PAPER, PETROL, Stage, faded, hairline, rgb};
use crate::motion::Spring;
use crate::print::{self, Job};
use crate::render::{Renderer, Snap};
use crate::scroll::{Axis, Layout, Zoom, zoomed};
use crate::text::Fonts;
use crate::xml;
use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

const MK_SHIFT: u32 = 0x0004;
const MK_CONTROL: u32 = 0x0008;
const DEFAULT_DPI: f32 = 96.0;
const LINE_STEP: f32 = 60.0;
const WHEEL_STEP: f32 = 110.0;
const ZOOM_STEP: f32 = 1.1;
const RESIZE_BAND: f32 = 6.0;
const CORNER_BAND: f32 = 14.0;
const THUMB_REACH: f32 = 7.0;
const SMALLEST_WINDOW: (f32, f32) = (640.0, 440.0);
const FIRST_WINDOW: (f32, f32) = (1040.0, 920.0);
const NOTICE_TIMER: usize = 1;
const RETRY_TIMER: usize = 2;
const RETRY_MILLISECONDS: u32 = 250;
const FAILURE_SPAN: Duration = Duration::from_secs(10);
const NOTICE_MILLISECONDS: u32 = 7000;
const FIRST_STEP: f32 = 1.0 / 60.0;
const LONGEST_STEP: f32 = 0.05;
const SCROLL_STIFFNESS: f32 = 20.0;
const ZOOM_STIFFNESS: f32 = 22.0;
const ENTRANCE_STIFFNESS: f32 = 11.0;
const PANEL_STIFFNESS: f32 = 24.0;
const ENTRANCE_RISE: f32 = 46.0;
const NOTICE_RISE: f32 = 22.0;

const WM_PRINT_FAILED: u32 = WM_APP;
const WM_FILE_READ: u32 = WM_APP + 1;
const PATIENCE: Duration = Duration::from_millis(300);

const ONE_AT_A_TIME: &str = "Um documento por vez: só o primeiro arquivo foi considerado.";
const PRINT_FAILED: &str = "Não foi possível imprimir. Verifique a impressora e tente de novo.";
const FOCUSABLE: [Control; 10] = [
    Control::Open,
    Control::Print,
    Control::Choose,
    Control::PreviousPage,
    Control::NextPage,
    Control::ZoomOut,
    Control::ActualSize,
    Control::ZoomIn,
    Control::FitWidth,
    Control::FitPage,
];

type FileBytes = std::result::Result<Vec<u8>, OpenError>;

#[derive(Clone)]
enum Content {
    Welcome,
    Opening,
    Failure(String),
    Document(Rc<Document>),
}

#[derive(Clone, Copy, PartialEq)]
enum Press {
    Control(Control),
    Thumb(Axis, f32, (f32, f32)),
}

#[derive(Clone, Copy, Default)]
struct Motion {
    scroll: (Spring, Spring),
    zoom: Spring,
    entrance: Spring,
    notice: Spring,
    fitted: Spring,
    fit_side: Spring,
    glow: [Spring; Control::COUNT],
}

#[derive(Clone, Copy)]
struct ZoomStart {
    layout: Layout,
    scroll: (f32, f32),
    point: (f32, f32),
}

#[derive(Clone, Copy, PartialEq)]
struct Scene {
    scroll: (f32, f32),
    scale: f32,
    entrance: f32,
}

struct App {
    window: HWND,
    fonts: Fonts,
    engine: Cell<Engine>,
    last_failure: Cell<Option<Instant>>,
    stage: RefCell<Option<Stage>>,
    content: RefCell<Content>,
    zoom: Cell<Zoom>,
    layout: Cell<Option<Layout>>,
    motion: Cell<Motion>,
    zoom_start: Cell<Option<ZoomStart>>,
    goal: Cell<(f32, f32)>,
    painted: Cell<Option<Scene>>,
    hover: Cell<Option<Control>>,
    press: Cell<Option<Press>>,
    focus: Cell<Option<Control>>,
    last_frame: Cell<Option<Instant>>,
    notice: Cell<bool>,
    notice_text: Cell<&'static str>,
    jobs: RefCell<Vec<Job>>,
    reading: RefCell<Option<Receiver<FileBytes>>>,
}

pub fn run(paths: &[PathBuf], engine: Engine) -> Result<()> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: LoadIconW(Some(instance), PCWSTR(1 as _))?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: CreateSolidBrush(colorref(PETROL)),
            lpszClassName: w!("FiscalDoc"),
            ..Default::default()
        });
        let window = CreateWindowExW(
            WS_EX_ACCEPTFILES | WS_EX_APPWINDOW,
            w!("FiscalDoc"),
            w!("FiscalDoc"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            None,
            None,
            Some(instance),
            None,
        )?;
        let app = App {
            window,
            fonts: Fonts::new()?,
            engine: Cell::new(engine),
            last_failure: Cell::default(),
            stage: RefCell::default(),
            content: RefCell::new(Content::Welcome),
            zoom: Cell::new(Zoom::Page),
            layout: Cell::default(),
            motion: Cell::default(),
            zoom_start: Cell::default(),
            goal: Cell::default(),
            painted: Cell::default(),
            hover: Cell::default(),
            press: Cell::default(),
            focus: Cell::default(),
            last_frame: Cell::default(),
            notice: Cell::default(),
            notice_text: Cell::default(),
            jobs: RefCell::default(),
            reading: RefCell::default(),
        };
        SetWindowLongPtrW(window, GWLP_USERDATA, &raw const app as isize);
        app.dress_frame();
        app.center_on_screen()?;
        app.open_first(paths);
        app.paint();
        let _ = ShowWindow(window, SW_SHOWDEFAULT);
        app.pump()?;
        let deadline = Instant::now() + print::LONGEST_WAIT;
        app.jobs.take().iter().for_each(|job| job.wait(deadline));
        Ok(())
    }
}

impl App {
    fn pump(&self) -> Result<()> {
        let accelerators = [
            (FCONTROL, VK_O, Control::Open),
            (FCONTROL, VK_P, Control::Print),
            (FCONTROL, VK_0, Control::ActualSize),
            (FCONTROL, VK_NUMPAD0, Control::ActualSize),
            (FCONTROL, VK_OEM_PLUS, Control::ZoomIn),
            (FCONTROL | FSHIFT, VK_OEM_PLUS, Control::ZoomIn),
            (FCONTROL, VK_ADD, Control::ZoomIn),
            (FCONTROL, VK_OEM_MINUS, Control::ZoomOut),
            (FCONTROL, VK_SUBTRACT, Control::ZoomOut),
        ]
        .map(|(modifiers, key, control)| ACCEL {
            fVirt: FVIRTKEY | modifiers,
            key: key.0,
            cmd: control as u16,
        });
        unsafe {
            let accelerators = CreateAcceleratorTableW(&accelerators)?;
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                if TranslateAcceleratorW(self.window, accelerators, &message) == 0 {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
        Ok(())
    }

    fn dpi(&self) -> f32 {
        unsafe { GetDpiForWindow(self.window) as f32 }
    }

    fn scale(&self) -> f32 {
        self.dpi() / DEFAULT_DPI
    }

    fn view(&self) -> (f32, f32) {
        let mut client = RECT::default();
        let _ = unsafe { GetClientRect(self.window, &mut client) };
        (client.right as f32, client.bottom as f32)
    }

    fn is_maximized(&self) -> bool {
        unsafe { IsZoomed(self.window).as_bool() }
    }

    fn dress_frame(&self) {
        let set = |attribute, value: u32| unsafe {
            let _ = DwmSetWindowAttribute(self.window, attribute, (&raw const value).cast(), 4);
        };
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32);
        set(DWMWA_BORDER_COLOR, colorref(PETROL).0);
        let margins = MARGINS { cyTopHeight: 1, ..Default::default() };
        let _ = unsafe { DwmExtendFrameIntoClientArea(self.window, &margins) };
    }

    fn center_on_screen(&self) -> Result<()> {
        unsafe {
            let area = monitor_of(self.window).rcWork;
            let (available_width, available_height) = (area.right - area.left, area.bottom - area.top);
            let width = ((FIRST_WINDOW.0 * self.scale()) as i32).min(available_width);
            let height = ((FIRST_WINDOW.1 * self.scale()) as i32).min(available_height);
            let x = area.left + (available_width - width) / 2;
            let y = area.top + (available_height - height) / 2;
            SetWindowPos(self.window, None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED)
        }
    }

    fn chrome(&self) -> Chrome {
        Chrome::arrange(self.view(), self.scale(), self.layout.get().map(|layout| layout.pages))
    }

    fn is_enabled(&self, control: Control) -> bool {
        let Some(layout) = self.layout.get() else { return control != Control::Print };
        match control {
            Control::PreviousPage => self.goal.get().1 > 0.5,
            Control::NextPage => self.goal.get().1 < layout.range().1 - 0.5,
            _ => true,
        }
    }

    fn execute(&self, control: Control) {
        if !self.is_enabled(control) {
            return;
        }
        let command = |command: u32| unsafe {
            let _ = PostMessageW(Some(self.window), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0));
        };
        match control {
            Control::Open | Control::Choose => {
                if let Some(path) = self.choose_file() {
                    self.open(&path);
                }
            }
            Control::Print => self.print(),
            Control::PreviousPage => self.key(VK_PRIOR),
            Control::NextPage => self.key(VK_NEXT),
            Control::ZoomOut => self.zoom_by(-1.0, None),
            Control::ActualSize => self.set_zoom(Zoom::Factor(1.0), None),
            Control::ZoomIn => self.zoom_by(1.0, None),
            Control::FitWidth => self.set_zoom(Zoom::Width, None),
            Control::FitPage => self.set_zoom(Zoom::Page, None),
            Control::Minimize => command(SC_MINIMIZE),
            Control::Maximize => command(if self.is_maximized() { SC_RESTORE } else { SC_MAXIMIZE }),
            Control::Close => command(SC_CLOSE),
        }
    }

    fn choose_file(&self) -> Option<PathBuf> {
        let mut file = vec![0u16; 32 * 1024];
        let mut dialog = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.window,
            lpstrFilter: w!("Documentos fiscais (*.xml)\0*.xml\0Todos os arquivos (*.*)\0*.*\0"),
            lpstrFile: PWSTR(file.as_mut_ptr()),
            nMaxFile: file.len() as u32,
            lpstrTitle: w!("Abrir documento fiscal"),
            Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT,
            ..Default::default()
        };
        let chosen = unsafe { GetOpenFileNameW(&mut dialog).as_bool() };
        leave_current_folder();
        chosen.then(|| path_from(&file))
    }

    fn open_dropped(&self, drop: HDROP) {
        let mut file = vec![0u16; 32 * 1024];
        let paths: Vec<PathBuf> = unsafe {
            let paths = (0..DragQueryFileW(drop, u32::MAX, None)).map(|index| {
                DragQueryFileW(drop, index, Some(&mut file));
                path_from(&file)
            });
            let paths = paths.collect();
            DragFinish(drop);
            let _ = SetForegroundWindow(self.window);
            paths
        };
        self.open_first(&paths);
    }

    fn open_first(&self, paths: &[PathBuf]) {
        if let Some(path) = paths.first() {
            self.open(path);
        }
        if paths.len() > 1 {
            self.notify(ONE_AT_A_TIME);
        }
    }

    fn open(&self, path: &Path) {
        self.notice.set(false);
        let (sender, receiver) = channel();
        let (path, window) = (path.to_owned(), self.window.0 as isize);
        std::thread::spawn(move || {
            let _ = sender.send(documents::read(&path));
            let _ = unsafe { PostMessageW(Some(HWND(window as _)), WM_FILE_READ, WPARAM(0), LPARAM(0)) };
        });
        let cursor = unsafe { SetCursor(LoadCursorW(None, IDC_WAIT).ok()) };
        let file = receiver.recv_timeout(PATIENCE);
        unsafe { SetCursor(Some(cursor)) };
        self.reading.replace(None);
        match file {
            Ok(file) => self.show(file),
            Err(RecvTimeoutError::Disconnected) => self.show(Err(OpenError::Unreadable)),
            Err(RecvTimeoutError::Timeout) => {
                self.reading.replace(Some(receiver));
                self.present("FiscalDoc", Content::Opening);
            }
        }
    }

    fn file_read(&self) {
        let file = self.reading.borrow().as_ref().and_then(|receiver| receiver.try_recv().ok());
        if let Some(file) = file {
            self.reading.replace(None);
            self.show(file);
        }
    }

    fn show(&self, file: FileBytes) {
        let cursor = unsafe { SetCursor(LoadCursorW(None, IDC_WAIT).ok()) };
        let document = file.and_then(|bytes| documents::parse(&xml::decode(&bytes), &self.fonts));
        let (title, content) = match document {
            Ok(document) => (format!("FiscalDoc – {}", document.title), Content::Document(Rc::new(document))),
            Err(error) => ("FiscalDoc – Não foi possível abrir".to_owned(), Content::Failure(error.to_string())),
        };
        self.present(&title, content);
        unsafe { SetCursor(Some(cursor)) };
    }

    fn present(&self, title: &str, content: Content) {
        self.content.replace(content);
        self.layout.set(None);
        self.zoom.set(Zoom::Page);
        self.update_motion(|motion| {
            motion.entrance = Spring::default();
            motion.fitted = Spring::resting(1.0);
            motion.fit_side = Spring::resting(1.0);
        });
        self.jump_to((0.0, 0.0));
        self.focus.set(None);
        self.relayout();
        let _ = unsafe { SetWindowTextW(self.window, &HSTRING::from(title)) };
    }

    fn scroll(&self) -> (f32, f32) {
        let (x, y) = self.motion.get().scroll;
        (x.at, y.at)
    }

    fn update_motion(&self, change: impl FnOnce(&mut Motion)) {
        let mut motion = self.motion.get();
        change(&mut motion);
        self.motion.set(motion);
    }

    fn document(&self) -> Option<Rc<Document>> {
        match &*self.content.borrow() {
            Content::Document(document) => Some(document.clone()),
            _ => None,
        }
    }

    fn print(&self) {
        let Some(document) = self.document() else { return };
        self.notice.set(false);
        self.refresh();
        let result = print::print(self.window, WM_PRINT_FAILED, &document);
        leave_current_folder();
        unsafe { SetCursor(LoadCursorW(None, IDC_ARROW).ok()) };
        match result {
            Ok(job) => {
                let mut jobs = self.jobs.borrow_mut();
                jobs.retain(|job| !job.is_finished());
                jobs.extend(job);
            }
            Err(_) => self.notify(PRINT_FAILED),
        }
    }

    fn notify(&self, text: &'static str) {
        self.notice_text.set(text);
        self.notice.set(true);
        unsafe { SetTimer(Some(self.window), NOTICE_TIMER, NOTICE_MILLISECONDS, None) };
        self.refresh();
    }

    fn zoom_by(&self, steps: f32, point: Option<(f32, f32)>) {
        if let Some(layout) = self.layout_for(self.zoom.get()) {
            self.set_zoom(zoomed(layout.factor(), ZOOM_STEP.powf(steps)), point);
        }
    }

    fn set_zoom(&self, zoom: Zoom, point: Option<(f32, f32)>) {
        if self.is_dragging() {
            return;
        }
        self.zoom.set(zoom);
        if let Some(layout) = self.layout.get() {
            if self.zoom_start.get().is_none() && point.is_none() {
                self.rest_at(self.goal.get());
            }
            let point = point.unwrap_or_else(|| self.resting_point());
            if self.zoom_start.get().is_none() {
                self.update_motion(|motion| motion.zoom = Spring::resting(layout.factor().ln()));
            }
            self.zoom_start.set(Some(ZoomStart { layout, scroll: self.scroll(), point }));
            self.refresh();
        }
    }

    fn resting_point(&self) -> (f32, f32) {
        (self.view().0 / 2.0, Chrome::insets(self.scale()).0)
    }

    fn layout_for(&self, zoom: Zoom) -> Option<Layout> {
        let document = self.document()?;
        let insets = Chrome::insets(self.scale());
        Some(Layout::new(document.paper, document.pages.len(), zoom, self.dpi(), self.view(), insets))
    }

    fn relayout(&self) {
        if self.is_dragging() {
            self.press.set(None);
        }
        self.finish_zoom();
        let layout = self.layout_for(self.zoom.get());
        let scroll = match (self.layout.get(), layout) {
            (Some(old), Some(new)) => {
                let point = (new.view.0 / 2.0, Chrome::insets(self.scale()).0);
                new.follow(&old, self.goal.get(), point)
            }
            _ => (0.0, 0.0),
        };
        self.layout.set(layout);
        self.jump_to(scroll);
    }

    fn jump_to(&self, scroll: (f32, f32)) {
        self.zoom_start.set(None);
        self.rest_at(scroll);
        self.painted.set(None);
        self.refresh();
    }

    fn rest_at(&self, scroll: (f32, f32)) {
        self.goal.set(scroll);
        self.update_motion(|motion| motion.scroll = (Spring::resting(scroll.0), Spring::resting(scroll.1)));
    }

    fn is_dragging(&self) -> bool {
        matches!(self.press.get(), Some(Press::Thumb(..)))
    }

    fn glide_to(&self, x: f32, y: f32) {
        if self.is_dragging() {
            return;
        }
        self.finish_zoom();
        if let Some(layout) = self.layout.get() {
            self.goal.set(layout.clamp((x, y)));
            self.refresh();
        }
    }

    fn finish_zoom(&self) {
        if let Some(start) = self.zoom_start.take()
            && let Some(layout) = self.layout_for(self.zoom.get())
        {
            self.layout.set(Some(layout));
            let scroll = layout.follow(&start.layout, start.scroll, start.point);
            self.rest_at(scroll);
            if self.zoom.get() == Zoom::Page {
                self.goal.set(layout.clamp((scroll.0, layout.page_start(scroll.1))));
            }
        }
    }

    fn glide_by(&self, x: f32, y: f32) {
        self.finish_zoom();
        let goal = self.goal.get();
        self.glide_to(goal.0 + x, goal.1 + y);
    }

    fn refresh(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.window), None, false);
        }
    }

    fn wheel(&self, wparam: WPARAM, lparam: LPARAM) {
        let keys = low_word(wparam.0) as u32;
        let steps = f32::from(high_word(wparam.0) as i16) / WHEEL_DELTA as f32;
        let distance = steps * WHEEL_STEP * self.scale();
        if keys & MK_CONTROL != 0 {
            self.zoom_by(steps, Some(self.client_point(lparam)));
        } else if keys & MK_SHIFT != 0 {
            self.glide_by(-distance, 0.0);
        } else {
            self.glide_by(0.0, -distance);
        }
    }

    fn key(&self, key: VIRTUAL_KEY) {
        match key {
            VK_TAB => return self.move_focus(unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0),
            VK_ESCAPE => {
                self.focus.set(None);
                self.notice.set(false);
                return self.refresh();
            }
            VK_RETURN | VK_SPACE => {
                if let Some(control) = self.focus.get() {
                    self.execute(control);
                }
                return;
            }
            VK_PRIOR | VK_NEXT | VK_HOME | VK_END => self.finish_zoom(),
            _ => {}
        }
        let Some(layout) = self.layout.get() else { return };
        let (x, y) = self.goal.get();
        let line = LINE_STEP * self.scale();
        match key {
            VK_UP => self.glide_by(0.0, -line),
            VK_DOWN => self.glide_by(0.0, line),
            VK_LEFT => self.glide_by(-line, 0.0),
            VK_RIGHT => self.glide_by(line, 0.0),
            VK_PRIOR => self.glide_to(x, layout.previous_page(y)),
            VK_NEXT => self.glide_to(x, layout.next_page(y)),
            VK_HOME => self.glide_to(x, 0.0),
            VK_END => self.glide_to(x, layout.range().1),
            _ => {}
        }
    }

    fn move_focus(&self, backwards: bool) {
        let chrome = self.chrome();
        let mut stops: Vec<Control> = FOCUSABLE
            .into_iter()
            .filter(|control| chrome.controls.iter().any(|(shown, _)| shown == control))
            .filter(|control| self.is_enabled(*control) || Some(*control) == self.focus.get())
            .collect();
        if backwards {
            stops.reverse();
        }
        let position = stops.iter().position(|control| Some(*control) == self.focus.get());
        let next = position.map_or(0, |index| index + 1);
        self.focus.set(stops.get(next % stops.len()).copied());
        self.refresh();
    }

    fn client_point(&self, lparam: LPARAM) -> (f32, f32) {
        let (x, y) = signed_point(lparam);
        let mut point = POINT { x, y };
        let _ = unsafe { ScreenToClient(self.window, &mut point) };
        (point.x as f32, point.y as f32)
    }

    fn thumb_at(&self, x: f32, y: f32) -> Option<Axis> {
        let layout = self.layout.get()?;
        let reach = THUMB_REACH * self.scale();
        [Axis::Vertical, Axis::Horizontal].into_iter().find(|axis| {
            layout.thumb(*axis, self.scroll()).is_some_and(|thumb| {
                let (across, down) = if *axis == Axis::Vertical { (reach, 0.0) } else { (0.0, reach) };
                thumb.inset(-across, -down).contains(x, y)
            })
        })
    }

    fn set_hover(&self, hover: Option<Control>) {
        if self.hover.replace(hover) != hover {
            self.refresh();
        }
    }

    fn mouse_moved(&self, x: f32, y: f32) {
        if let Some(Press::Thumb(axis, start, scroll)) = self.press.get()
            && let Some(layout) = self.layout.get()
        {
            let position = if axis == Axis::Vertical { y } else { x };
            self.jump_to(layout.dragged(axis, scroll, position - start));
            return;
        }
        self.set_hover(self.chrome().control_at(x, y));
        self.track_leave(TME_LEAVE);
    }

    fn mouse_pressed(&self, x: f32, y: f32) {
        self.focus.set(None);
        if self.notice.get() && self.chrome().notice.contains(x, y) {
            self.notice.set(false);
        } else if let Some(control) = self.chrome().control_at(x, y) {
            self.press.set(Some(Press::Control(control)));
        } else if let Some(axis) = self.thumb_at(x, y) {
            self.finish_zoom();
            self.rest_at(self.scroll());
            let start = if axis == Axis::Vertical { y } else { x };
            self.press.set(Some(Press::Thumb(axis, start, self.scroll())));
        }
        if self.press.get().is_some() {
            unsafe { SetCapture(self.window) };
        }
        self.refresh();
    }

    fn mouse_released(&self, x: f32, y: f32) {
        let press = self.press.take();
        unsafe {
            let _ = ReleaseCapture();
        }
        self.refresh();
        if let Some(Press::Control(control)) = press
            && self.chrome().control_at(x, y) == Some(control)
        {
            self.execute(control);
        }
    }

    fn track_leave(&self, flags: TRACKMOUSEEVENT_FLAGS) {
        let mut event = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: flags,
            hwndTrack: self.window,
            dwHoverTime: 0,
        };
        let _ = unsafe { TrackMouseEvent(&mut event) };
    }

    fn hit_test(&self, lparam: LPARAM) -> u32 {
        let (x, y) = self.client_point(lparam);
        let chrome = self.chrome();
        let control = chrome.control_at(x, y);
        match control {
            Some(Control::Minimize) => return HTMINBUTTON,
            Some(Control::Maximize) => return HTMAXBUTTON,
            Some(Control::Close) => return HTCLOSE,
            _ => {}
        }
        if !self.is_maximized() {
            let (width, height) = self.view();
            let (band, corner) = (RESIZE_BAND * self.scale(), CORNER_BAND * self.scale());
            let edge = |distance: f32| distance < band;
            let near = |distance: f32| distance < corner;
            let (left, top, right, bottom) = (x, y, width - x, height - y);
            if edge(left) || edge(top) || edge(right) || edge(bottom) {
                return match (near(left), near(top), near(right), near(bottom)) {
                    (true, true, _, _) => HTTOPLEFT,
                    (_, true, true, _) => HTTOPRIGHT,
                    (true, _, _, true) => HTBOTTOMLEFT,
                    (_, _, true, true) => HTBOTTOMRIGHT,
                    _ if edge(left) => HTLEFT,
                    _ if edge(right) => HTRIGHT,
                    _ if edge(top) => HTTOP,
                    _ => HTBOTTOM,
                };
            }
        }
        if control.is_none() && y < chrome.bar.bottom() { HTCAPTION } else { HTCLIENT }
    }

    fn show_system_menu(&self, lparam: LPARAM) {
        let (x, y) = signed_point(lparam);
        let maximized = self.is_maximized();
        unsafe {
            let menu = GetSystemMenu(self.window, false);
            for (item, enabled) in
                [(SC_RESTORE, maximized), (SC_MOVE, !maximized), (SC_SIZE, !maximized), (SC_MAXIMIZE, !maximized)]
            {
                let state = if enabled { MF_ENABLED } else { MF_GRAYED };
                let _ = EnableMenuItem(menu, item, MF_BYCOMMAND | state);
            }
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD, x, y, None, self.window, None);
            if chosen.0 != 0 {
                let _ = PostMessageW(Some(self.window), WM_SYSCOMMAND, WPARAM(chosen.0 as usize), LPARAM(0));
            }
        }
    }

    fn advance(&self) -> bool {
        let now = Instant::now();
        let step = self.last_frame.replace(Some(now)).map_or(FIRST_STEP, |last| (now - last).as_secs_f32());
        let step = step.min(LONGEST_STEP);
        let mut motion = self.motion.get();
        let mut moving = false;

        if let (Some(start), Some(end)) = (self.zoom_start.get(), self.layout_for(self.zoom.get())) {
            let zooming = motion.zoom.follow(end.factor().ln(), ZOOM_STIFFNESS, 0.0005, step);
            self.motion.set(motion);
            if zooming && let Some(layout) = self.layout_for(Zoom::Factor(motion.zoom.at.exp())) {
                moving = true;
                self.layout.set(Some(layout));
                self.rest_at(layout.follow(&start.layout, start.scroll, start.point));
            } else {
                self.finish_zoom();
            }
            motion = self.motion.get();
        }

        let goal = self.goal.get();
        moving |= motion.scroll.0.follow(goal.0, SCROLL_STIFFNESS, 0.5, step);
        moving |= motion.scroll.1.follow(goal.1, SCROLL_STIFFNESS, 0.5, step);
        moving |= motion.entrance.follow(1.0, ENTRANCE_STIFFNESS, 0.004, step);
        moving |= motion.notice.follow(level(self.notice.get()), PANEL_STIFFNESS, 0.004, step);
        let zoom = self.zoom.get();
        moving |= motion.fitted.follow(level(!matches!(zoom, Zoom::Factor(_))), PANEL_STIFFNESS, 0.004, step);
        if !matches!(zoom, Zoom::Factor(_)) {
            moving |= motion.fit_side.follow(level(zoom == Zoom::Page), PANEL_STIFFNESS, 0.004, step);
        }
        for (control, _) in self.chrome().controls {
            let lit = self.hover.get() == Some(control) && self.is_enabled(control);
            moving |= motion.glow[control as usize].follow(level(lit), PANEL_STIFFNESS, 0.004, step);
        }
        self.motion.set(motion);
        !moving
    }

    fn paint(&self) {
        if unsafe { IsIconic(self.window) }.as_bool() {
            return;
        }
        let settled = self.advance();
        if settled {
            self.last_frame.set(None);
        }
        if self.draw().is_err() {
            self.stage.replace(None);
            self.painted.set(None);
            let last = self.last_failure.replace(Some(Instant::now()));
            if last.is_some_and(|last| last.elapsed() < FAILURE_SPAN) {
                self.engine.set(Engine::Cpu);
            }
            unsafe { SetTimer(Some(self.window), RETRY_TIMER, RETRY_MILLISECONDS, None) };
        } else if !settled {
            self.refresh();
        }
    }

    fn create_stage(&self) -> Result<Stage> {
        Stage::new(self.window, self.engine.get()).or_else(|error| match self.engine.replace(Engine::Cpu) {
            Engine::Gpu => Stage::new(self.window, Engine::Cpu),
            Engine::Cpu => Err(error),
        })
    }

    fn draw(&self) -> Result<()> {
        let mut slot = self.stage.borrow_mut();
        if slot.is_none() {
            *slot = Some(self.create_stage()?);
        }
        let Some(stage) = slot.as_mut() else { return Ok(()) };
        let view = self.view();
        let resized = stage.fit(view.0 as u32, view.1 as u32, self.scale())?;
        let scroll = (self.scroll().0.round(), self.scroll().1.round());
        let picture = Scene {
            scroll,
            scale: self.layout.get().map_or(0.0, |layout| layout.scale),
            entrance: self.document().map_or(1.0, |_| self.motion.get().entrance.at),
        };
        let stale = self.painted.replace(Some(picture)) != Some(picture);
        let scene = (resized || stale).then_some(|stage: &Stage| self.draw_scene(stage, scroll));
        stage.frame(scene, |stage| self.draw_chrome(stage))
    }

    fn draw_scene(&self, stage: &Stage, scroll: (f32, f32)) -> Result<()> {
        let view = self.view();
        let (Some(layout), Some(document)) = (self.layout.get(), self.document()) else { return Ok(()) };
        let scale = self.scale();
        let entrance = self.motion.get().entrance.at;
        let rise = ((1.0 - entrance) * ENTRANCE_RISE * scale).round();
        stage.blended(entrance, |stage| {
            for (index, page) in document.pages.iter().enumerate() {
                let area = layout.page_area(index, scroll).moved(0.0, rise);
                if area.bottom() < 0.0 || area.y > view.1 {
                    continue;
                }
                stage.fill(area, 0.0, PAPER)?;
                Renderer::new(&stage.context, layout.scale, (area.x, area.y), (1.0, 1.0), Snap::Pixels)?.draw(page);
            }
            Ok(())
        })
    }

    fn draw_chrome(&self, stage: &Stage) -> Result<()> {
        let chrome = self.chrome();
        let scale = chrome.scale;
        let motion = self.motion.get();
        let entrance = motion.entrance.at;
        let rise = ((1.0 - entrance) * ENTRANCE_RISE * scale).round();
        self.draw_thumbs(stage, scale)?;

        stage.glass(chrome.bar, 17.0 * scale, scale)?;
        stage.emblem(chrome.emblem)?;
        if let Some(document) = self.document() {
            let ink = faded(INK, entrance);
            stage.text(chrome.title, &document.title, Face::Strong(13.5 * scale), Lines::Single, ink)?;
        }
        let in_bar = |area: &Rect| area.bottom() <= chrome.bar.bottom();
        for (control, area) in chrome.controls.iter().filter(|(_, area)| in_bar(area)) {
            self.draw_control(stage, *control, *area, scale)?;
        }

        stage.blended(entrance, |stage| {
            if let Some(card) = chrome.card {
                let card = card.moved(0.0, rise);
                stage.glass(card, 28.0 * scale, scale)?;
                self.draw_card(stage, card, scale)?;
            }
            if let Some(pill) = chrome.pill {
                stage.glass(pill.moved(0.0, rise), pill.height / 2.0, scale)?;
                self.draw_marker(stage, &chrome, rise)?;
            }
            for divider in &chrome.dividers {
                stage.fill(divider.moved(0.0, rise), 0.0, faded(INK, 0.18))?;
            }
            if let (Some(pager), Some(layout)) = (chrome.pager, self.layout.get()) {
                let text = format!("{} de {}", layout.current_page(self.scroll().1) + 1, layout.pages);
                stage.text(pager.moved(0.0, rise), &text, Face::Strong(13.0 * scale), Lines::Single, INK)?;
            }
            for (control, area) in chrome.controls.iter().filter(|(_, area)| !in_bar(area)) {
                self.draw_control(stage, *control, area.moved(0.0, rise), scale)?;
            }
            Ok(())
        })?;

        let notice = motion.notice.at;
        if notice > 0.0 {
            let area = chrome.notice.moved(0.0, ((1.0 - notice) * NOTICE_RISE * scale).round());
            stage.blended(notice, |stage| {
                stage.glass(area, 16.0 * scale, scale)?;
                let mark =
                    Rect::new(area.x + 9.0 * scale, area.y + 11.0 * scale, 4.0 * scale, area.height - 22.0 * scale);
                stage.fill(mark, 2.0 * scale, CORAL)?;
                let face = Face::Strong(13.0 * scale);
                stage.text(area.inset(18.0 * scale, 0.0), self.notice_text.get(), face, Lines::Single, INK)
            })?;
        }
        Ok(())
    }

    fn draw_marker(&self, stage: &Stage, chrome: &Chrome, rise: f32) -> Result<()> {
        let area_of = |wanted: Control| chrome.controls.iter().find(|(control, _)| *control == wanted);
        let (Some((_, width)), Some((_, page))) = (area_of(Control::FitWidth), area_of(Control::FitPage)) else {
            return Ok(());
        };
        let motion = self.motion.get();
        let (area, radius) = (width.between(page, motion.fit_side.at).moved(0.0, rise), 11.0 * chrome.scale);
        stage.fill(area, radius, rgb(0xFFFFFF, 0.80 * motion.fitted.at))?;
        stage.stroke(area, radius, hairline(chrome.scale), rgb(PETROL, 0.16 * motion.fitted.at))
    }

    fn draw_card(&self, stage: &Stage, card: Rect, scale: f32) -> Result<()> {
        let (heading, message) = match &*self.content.borrow() {
            Content::Opening => ("Abrindo o arquivo…", "O local do arquivo está demorando para responder.".to_owned()),
            Content::Failure(message) => ("Não foi possível abrir", message.clone()),
            _ => (
                "Abra um documento fiscal",
                "NF-e, NFC-e, CT-e, MDF-e ou evento, em XML.\nEscolha o arquivo ou arraste-o para esta janela."
                    .to_owned(),
            ),
        };
        let mut inner = card.inset(32.0 * scale, 26.0 * scale);
        let emblem = inner.take_top(72.0 * scale);
        let side = emblem.height;
        stage.emblem(Rect::new((emblem.x + (emblem.width - side) / 2.0).round(), emblem.y, side, side))?;
        inner.take_top(12.0 * scale);
        stage.text(inner.take_top(34.0 * scale), heading, Face::Strong(23.0 * scale), Lines::Single, INK)?;
        inner.take_top(6.0 * scale);
        stage.text(inner, &message, Face::Regular(14.0 * scale), Lines::Wrapped, faded(INK, 0.86))
    }

    fn draw_thumbs(&self, stage: &Stage, scale: f32) -> Result<()> {
        let Some(layout) = self.layout.get() else { return Ok(()) };
        for axis in [Axis::Vertical, Axis::Horizontal] {
            if let Some(thumb) = layout.thumb(axis, self.scroll()) {
                let thumb = Rect::new(thumb.x.round(), thumb.y.round(), thumb.width.round(), thumb.height.round());
                let radius = thumb.width.min(thumb.height) / 2.0;
                stage.fill(thumb, radius, rgb(PETROL, 0.60))?;
                stage.stroke(thumb, radius, hairline(scale), rgb(0xFFFFFF, 0.80))?;
            }
        }
        Ok(())
    }

    fn draw_control(&self, stage: &Stage, control: Control, area: Rect, scale: f32) -> Result<()> {
        let enabled = self.is_enabled(control);
        let pressed = enabled && self.press.get() == Some(Press::Control(control)) && self.hover.get() == Some(control);
        let glow = self.motion.get().glow[control as usize].at;
        let radius = 11.0 * scale;
        let mut ink = if enabled { INK } else { faded(INK, 0.38) };

        match control {
            Control::Choose => {
                stage.fill(area, radius, rgb(PETROL, 1.0))?;
                stage.fill(area, radius, rgb(0x17A8A6, 0.55 * glow))?;
                ink = PAPER;
            }
            Control::Close => {
                stage.fill(area, radius, faded(CORAL, glow))?;
                if glow > 0.5 {
                    ink = PAPER;
                }
            }
            _ => stage.fill(area, radius, rgb(0xFFFFFF, 0.62 * glow))?,
        }
        if pressed {
            stage.fill(area, radius, rgb(PETROL, 0.16))?;
        }
        if self.focus.get() == Some(control) {
            let gap = (if control == Control::Choose { 4.0 } else { 2.0 } * scale).round();
            stage.stroke(area.inset(-gap, -gap), radius + gap, (2.0 * scale).round(), rgb(PETROL, 1.0))?;
        }

        let icon = |size: f32| Face::Icon(size * scale);
        let label = Face::Strong(13.0 * scale);
        let iconic = |glyph: &str, text: &str| {
            let mut rest = area.inset(8.0 * scale, 0.0);
            let mark = Rect { width: 22.0 * scale, ..rest };
            rest.x += mark.width;
            rest.width -= mark.width;
            stage.text(mark, glyph, icon(16.0), Lines::Single, ink)?;
            stage.text(rest, text, label, Lines::Single, ink)
        };
        let line = |width: f32, height: f32| stage.fill(area.middle(width, height), 0.0, ink);
        let stroke = (1.5 * scale).round();
        let sign = 2.0 * (5.0 * scale).round() + stroke;
        let (hair, side) = (scale.round(), (10.0 * scale).round());
        match control {
            Control::Open => iconic("\u{E8E5}", "Abrir"),
            Control::Print => iconic("\u{E749}", "Imprimir"),
            Control::Choose => stage.text(area, "Escolher arquivo", Face::Strong(14.0 * scale), Lines::Single, ink),
            Control::PreviousPage => stage.text(area, "\u{E76B}", icon(12.0), Lines::Single, ink),
            Control::NextPage => stage.text(area, "\u{E76C}", icon(12.0), Lines::Single, ink),
            Control::ZoomOut => line(sign, stroke),
            Control::ZoomIn => {
                line(sign, stroke)?;
                line(stroke, sign)
            }
            Control::ActualSize => {
                let percent = self.layout.get().map_or(100.0, |layout| layout.factor() * 100.0);
                stage.text(area, &format!("{percent:.0}%"), label, Lines::Single, ink)
            }
            Control::FitWidth => stage.text(area, "Largura", label, Lines::Single, ink),
            Control::FitPage => stage.text(area, "Página", label, Lines::Single, ink),
            Control::Minimize => line(side, hair),
            Control::Maximize if self.is_maximized() => stage.text(area, "\u{E923}", icon(10.0), Lines::Single, ink),
            Control::Maximize => stage.stroke(area.middle(side, side), 0.0, hair, ink),
            Control::Close => stage.text(area, "\u{E8BB}", icon(10.0), Lines::Single, ink),
        }
    }
}

const fn colorref(hex: u32) -> COLORREF {
    COLORREF((hex & 0xFF) << 16 | (hex & 0xFF00) | hex >> 16)
}

fn monitor_of(window: HWND) -> MONITORINFO {
    let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &mut monitor);
    }
    monitor
}

fn trim_maximized(window: HWND, area: &mut RECT) {
    unsafe {
        let dpi = GetDpiForWindow(window);
        let padding = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        let across = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + padding;
        let down = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + padding;
        area.left += across;
        area.right -= across;
        area.top += down;
        area.bottom -= down;

        let mut query = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
        if SHAppBarMessage(ABM_GETSTATE, &mut query) as u32 & ABS_AUTOHIDE == 0 {
            return;
        }
        query.rc = monitor_of(window).rcMonitor;
        let mut hides_at = |edge| {
            query.uEdge = edge;
            i32::from(SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut query) != 0) * 2
        };
        area.left += hides_at(ABE_LEFT);
        area.top += hides_at(ABE_TOP);
        area.right -= hides_at(ABE_RIGHT);
        area.bottom -= hides_at(ABE_BOTTOM);
    }
}

pub fn leave_current_folder() {
    if let Ok(program) = std::env::current_exe()
        && let Some(folder) = program.parent()
    {
        let _ = std::env::set_current_dir(folder);
    }
}

fn path_from(buffer: &[u16]) -> PathBuf {
    let length = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
    OsString::from_wide(&buffer[..length]).into()
}

fn level(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

fn low_word(value: usize) -> u16 {
    value as u16
}

fn high_word(value: usize) -> u16 {
    (value >> 16) as u16
}

fn signed_point(lparam: LPARAM) -> (i32, i32) {
    let value = lparam.0 as usize;
    (i32::from(low_word(value) as i16), i32::from(high_word(value) as i16))
}

fn caption_control(hit: usize) -> Option<Control> {
    match hit as u32 {
        HTMINBUTTON => Some(Control::Minimize),
        HTMAXBUTTON => Some(Control::Maximize),
        HTCLOSE => Some(Control::Close),
        _ => None,
    }
}

unsafe fn app_of<'a>(window: HWND) -> Option<&'a App> {
    unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const App).as_ref() }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let default = || DefWindowProcW(window, message, wparam, lparam);
        let Some(app) = app_of(window) else { return default() };
        let point = signed_point(lparam);
        let point = (point.0 as f32, point.1 as f32);
        match message {
            WM_NCCALCSIZE if wparam.0 != 0 => {
                let area = lparam.0 as *mut RECT;
                let proposed = *area;
                default();
                *area = proposed;
                if app.is_maximized() {
                    trim_maximized(window, &mut *area);
                    return LRESULT(0);
                }
                return LRESULT(WVR_REDRAW as isize);
            }
            WM_NCHITTEST => return LRESULT(app.hit_test(lparam) as isize),
            WM_NCACTIVATE => return DefWindowProcW(window, message, wparam, LPARAM(-1)),
            WM_NCMOUSEMOVE => {
                app.set_hover(caption_control(wparam.0));
                app.track_leave(TME_LEAVE | TME_NONCLIENT);
                return default();
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => match caption_control(wparam.0) {
                Some(control) => {
                    app.press.set(Some(Press::Control(control)));
                    app.refresh();
                }
                None => return default(),
            },
            WM_NCLBUTTONUP => {
                let press = app.press.take();
                app.refresh();
                match caption_control(wparam.0) {
                    Some(control) if press == Some(Press::Control(control)) => app.execute(control),
                    Some(_) => {}
                    None => return default(),
                }
            }
            WM_NCRBUTTONUP if wparam.0 as u32 == HTCAPTION => app.show_system_menu(lparam),
            WM_NCMOUSELEAVE | WM_MOUSELEAVE => {
                if app.press.get().is_some_and(|press| matches!(press, Press::Control(control) if control.is_caption()))
                {
                    app.press.set(None);
                }
                app.set_hover(None);
            }
            WM_MOUSEMOVE => app.mouse_moved(point.0, point.1),
            WM_LBUTTONDOWN => app.mouse_pressed(point.0, point.1),
            WM_LBUTTONUP => app.mouse_released(point.0, point.1),
            WM_CAPTURECHANGED => {
                app.press.set(None);
                app.refresh();
            }
            WM_MOUSEWHEEL => app.wheel(wparam, lparam),
            WM_MOUSEHWHEEL => {
                let steps = f32::from(high_word(wparam.0) as i16) / WHEEL_DELTA as f32;
                app.glide_by(steps * WHEEL_STEP * app.scale(), 0.0);
            }
            WM_KEYDOWN => app.key(VIRTUAL_KEY(wparam.0 as u16)),
            WM_COMMAND => {
                let command = low_word(wparam.0);
                if let Some(control) = FOCUSABLE.into_iter().find(|control| *control as u16 == command) {
                    app.execute(control);
                }
            }
            WM_TIMER => {
                let _ = KillTimer(Some(window), wparam.0);
                if wparam.0 == NOTICE_TIMER {
                    app.notice.set(false);
                }
                app.refresh();
            }
            WM_FILE_READ => app.file_read(),
            WM_PRINT_FAILED => app.notify(PRINT_FAILED),
            WM_DROPFILES => app.open_dropped(HDROP(wparam.0 as _)),
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let _ = ValidateRect(Some(window), None);
                app.paint();
            }
            WM_SIZE if wparam.0 != SIZE_MINIMIZED as usize => {
                app.relayout();
                let _ = ValidateRect(Some(window), None);
                app.paint();
            }
            WM_GETMINMAXINFO => {
                let limits = &mut *(lparam.0 as *mut MINMAXINFO);
                let pixels = |length: f32| (length * app.scale()).round() as i32;
                limits.ptMinTrackSize = POINT { x: pixels(SMALLEST_WINDOW.0), y: pixels(SMALLEST_WINDOW.1) };
            }
            WM_DPICHANGED => {
                let area = *(lparam.0 as *const RECT);
                let (width, height) = (area.right - area.left, area.bottom - area.top);
                app.stage.replace(None);
                let _ = SetWindowPos(window, None, area.left, area.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
                app.dress_frame();
                app.relayout();
            }
            WM_DESTROY => {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                PostQuitMessage(0);
            }
            _ => return default(),
        }
    }
    LRESULT(0)
}
