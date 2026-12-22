use crate::canvas::{Document, Item};
use crate::geometry::{A4, Rect, Size};
use crate::graphics::{self, Engine};
use crate::render::{Renderer, Snap};
use crate::text::UNITS_PER_MM;
use std::ops::Range;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    E_FAIL, E_NOTIMPL, E_OUTOFMEMORY, ERROR_CANCELLED, ERROR_PRINT_CANCELLED, GlobalFree, HANDLE, HGLOBAL, HWND,
    LPARAM, WAIT_OBJECT_0, WIN32_ERROR, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_F;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, IWICImagingFactory};
use windows::Win32::Graphics::Printing::PrintTicket::*;
use windows::Win32::Storage::Xps::Printing::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, GUID, HSTRING, Interface, PCWSTR, Result, implement};

const CANCELLATIONS: [WIN32_ERROR; 2] = [ERROR_CANCELLED, ERROR_PRINT_CANCELLED];
const MM_PER_INCH: f32 = 25.4;
const UNITS_PER_INCH: f32 = 96.0;
pub const LONGEST_WAIT: Duration = Duration::from_secs(60);

pub fn print(owner: HWND, failure: u32, document: &Document) -> Result<Option<Job>> {
    match submit(owner, failure, document) {
        Err(error) if CANCELLATIONS.iter().any(|cause| cause.to_hresult() == error.code()) => Ok(None),
        result => result,
    }
}

fn submit(owner: HWND, failure: u32, document: &Document) -> Result<Option<Job>> {
    let Some(dialog) = PrintDialog::show(owner, document)? else {
        return Ok(None);
    };
    unsafe { SetCursor(LoadCursorW(None, IDC_WAIT).ok()) };
    let sheet = dialog.sheet();
    let printer = dialog.printer_name();
    let ticket = dialog.ticket(&printer)?;
    let (_, device) = graphics::create_device(Engine::Cpu)?;
    unsafe {
        let factory: IPrintDocumentPackageTargetFactory =
            CoCreateInstance(&PrintDocumentPackageTargetFactory, None, CLSCTX_INPROC_SERVER)?;
        let title = HSTRING::from(&document.title);
        let target = factory.CreateDocumentPackageTargetForPrintJob(&printer, &title, None, &ticket)?;
        let job =
            Job::watch(&target, StatusSink { finished: Arc::new(Signal::new()?), owner: owner.0 as isize, failure })?;
        let sent = send(&device, &target, document, dialog.pages(document.pages.len()), &sheet);
        if sent.is_err() {
            let _ = target.Cancel();
        }
        sent.map(|()| Some(job))
    }
}

fn send(
    device: &ID2D1Device,
    target: &IPrintDocumentPackageTarget,
    document: &Document,
    pages: Range<usize>,
    sheet: &Sheet,
) -> Result<()> {
    unsafe {
        let imaging: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let control = device.CreatePrintControl(&imaging, target, None)?;
        let context = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let size = D2D_SIZE_F { width: sheet.paper.width * UNITS_PER_MM, height: sheet.paper.height * UNITS_PER_MM };
        for page in &document.pages[pages] {
            let commands = record_page(&context, page, document.content, sheet)?;
            control.AddPage(&commands, size, None, None, None)?;
        }
        control.Close()
    }
}

fn record_page(context: &ID2D1DeviceContext, page: &[Item], content: Rect, sheet: &Sheet) -> Result<ID2D1CommandList> {
    let fit = fit(content, sheet);
    let origin = (fit.x * UNITS_PER_MM, fit.y * UNITS_PER_MM);
    unsafe {
        let commands = context.CreateCommandList()?;
        context.SetTarget(&commands);
        context.BeginDraw();
        Renderer::new(context, fit.scale * UNITS_PER_MM, origin, sheet.dot, Snap::Exact)?.draw(page);
        context.EndDraw(None, None)?;
        context.SetTarget(None);
        commands.Close()?;
        Ok(commands)
    }
}

struct Signal(OwnedHandle);

impl Signal {
    fn new() -> Result<Self> {
        unsafe { Ok(Self(OwnedHandle::from_raw_handle(CreateEventW(None, true, false, None)?.0))) }
    }

    fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
}

pub struct Job {
    finished: Arc<Signal>,
    point: IConnectionPoint,
    cookie: u32,
}

impl Job {
    fn watch(target: &IPrintDocumentPackageTarget, sink: StatusSink) -> Result<Self> {
        unsafe {
            let container: IConnectionPointContainer = target.cast()?;
            let point = container.FindConnectionPoint(&IPrintDocumentPackageStatusEvent::IID)?;
            let finished = sink.finished.clone();
            let sink: IPrintDocumentPackageStatusEvent = sink.into();
            let cookie = point.Advise(&sink)?;
            Ok(Self { finished, point, cookie })
        }
    }

    pub fn is_finished(&self) -> bool {
        unsafe { WaitForSingleObject(self.finished.handle(), 0) == WAIT_OBJECT_0 }
    }

    pub fn wait(&self, deadline: Instant) {
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            unsafe {
                let milliseconds = left.as_millis() as u32;
                if MsgWaitForMultipleObjects(Some(&[self.finished.handle()]), false, milliseconds, QS_ALLINPUT)
                    == WAIT_OBJECT_0
                {
                    return;
                }
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        let _ = unsafe { self.point.Unadvise(self.cookie) };
    }
}

#[implement(IPrintDocumentPackageStatusEvent)]
struct StatusSink {
    finished: Arc<Signal>,
    owner: isize,
    failure: u32,
}

impl IPrintDocumentPackageStatusEvent_Impl for StatusSink_Impl {
    fn PackageStatusUpdated(&self, status: *const PrintDocumentPackageStatus) -> Result<()> {
        unsafe {
            if (*status).Completion == PrintDocumentPackageCompletion_Failed {
                let _ = PostMessageW(Some(HWND(self.owner as _)), self.failure, WPARAM(0), LPARAM(0));
            }
            if (*status).Completion != PrintDocumentPackageCompletion_InProgress {
                SetEvent(self.finished.handle())?;
            }
        }
        Ok(())
    }
}

impl IDispatch_Impl for StatusSink_Impl {
    fn GetTypeInfoCount(&self) -> Result<u32> {
        Ok(0)
    }

    fn GetTypeInfo(&self, _: u32, _: u32) -> Result<ITypeInfo> {
        Err(E_NOTIMPL.into())
    }

    fn GetIDsOfNames(&self, _: *const GUID, _: *const PCWSTR, _: u32, _: u32, _: *mut i32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Invoke(
        &self,
        _: i32,
        _: *const GUID,
        _: u32,
        _: DISPATCH_FLAGS,
        _: *const DISPPARAMS,
        _: *mut VARIANT,
        _: *mut EXCEPINFO,
        _: *mut u32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

fn page_range(from: u16, to: u16, count: usize) -> Range<usize> {
    let first = usize::from(from.min(to)).clamp(1, count);
    let last = usize::from(from.max(to)).clamp(first, count);
    first - 1..last
}

struct Sheet {
    paper: Size,
    printable: Rect,
    dot: (f32, f32),
}

#[derive(Debug, PartialEq)]
struct Fit {
    scale: f32,
    x: f32,
    y: f32,
}

fn fit(content: Rect, sheet: &Sheet) -> Fit {
    let area = sheet.printable;
    let scale = (area.width / content.width).min(area.height / content.height).min(1.0);
    let (width, height) = (content.width * scale, content.height * scale);
    let left = ((sheet.paper.width - width) / 2.0).min(area.right() - width).max(area.x);
    let top = (content.y * scale).min(area.bottom() - height).max(area.y);
    Fit { scale, x: left - content.x * scale, y: top - content.y * scale }
}

struct PrintDialog(PRINTDLGW);

impl PrintDialog {
    fn show(owner: HWND, document: &Document) -> Result<Option<Self>> {
        let mut dialog = Self(PRINTDLGW {
            lStructSize: size_of::<PRINTDLGW>() as u32,
            hwndOwner: owner,
            Flags: PD_RETURNDEFAULT | PD_NOWARNING,
            ..Default::default()
        });
        let has_default = dialog.run().is_ok();
        if has_default && document.paper == A4 {
            dialog.select_a4();
        }
        let last_page = u16::try_from(document.pages.len()).unwrap_or(u16::MAX);
        let range = if last_page > 1 { PD_ALLPAGES } else { PD_NOPAGENUMS };
        dialog.0.Flags =
            PD_RETURNIC | PD_USEDEVMODECOPIESANDCOLLATE | PD_NOSELECTION | PD_HIDEPRINTTOFILE | PD_NOWARNING | range;
        dialog.0.nMinPage = 1;
        dialog.0.nMaxPage = last_page;
        dialog.0.nFromPage = 1;
        dialog.0.nToPage = last_page;
        Ok(dialog.run()?.then_some(dialog))
    }

    fn run(&mut self) -> Result<bool> {
        if unsafe { PrintDlgW(&mut self.0) }.as_bool() {
            return Ok(true);
        }
        match unsafe { CommDlgExtendedError() } {
            COMMON_DLG_ERRORS(0) => Ok(false),
            _ => Err(E_FAIL.into()),
        }
    }

    fn select_a4(&mut self) {
        if let Some(mode) = Locked::<DEVMODEW>::new(self.0.hDevMode) {
            unsafe {
                let mode = &mut *mode.data;
                mode.dmFields |= DM_ORIENTATION | DM_PAPERSIZE;
                mode.dmFields &= !(DM_PAPERLENGTH | DM_PAPERWIDTH | DM_FORMNAME);
                mode.Anonymous1.Anonymous1.dmOrientation = DMORIENT_PORTRAIT as i16;
                mode.Anonymous1.Anonymous1.dmPaperSize = DMPAPER_A4 as i16;
            }
        }
    }

    fn pages(&self, count: usize) -> Range<usize> {
        if self.0.Flags.contains(PD_PAGENUMS) { page_range(self.0.nFromPage, self.0.nToPage, count) } else { 0..count }
    }

    fn sheet(&self) -> Sheet {
        let caps = |index| unsafe { GetDeviceCaps(Some(self.0.hDC), index) } as f32;
        let (dpi_x, dpi_y) = (caps(LOGPIXELSX), caps(LOGPIXELSY));
        let horizontal = |index| caps(index) * MM_PER_INCH / dpi_x;
        let vertical = |index| caps(index) * MM_PER_INCH / dpi_y;
        Sheet {
            paper: Size { width: horizontal(PHYSICALWIDTH), height: vertical(PHYSICALHEIGHT) },
            printable: Rect::new(
                horizontal(PHYSICALOFFSETX),
                vertical(PHYSICALOFFSETY),
                horizontal(HORZRES),
                vertical(VERTRES),
            ),
            dot: (UNITS_PER_INCH / dpi_x, UNITS_PER_INCH / dpi_y),
        }
    }

    fn printer_name(&self) -> HSTRING {
        Locked::<DEVNAMES>::new(self.0.hDevNames).map_or_else(HSTRING::new, |names| unsafe {
            let offset = usize::from((*names.data).wDeviceOffset);
            HSTRING::from_wide(PCWSTR(names.data.cast::<u16>().add(offset)).as_wide())
        })
    }

    fn ticket(&self, printer: &HSTRING) -> Result<IStream> {
        let mode = Locked::<DEVMODEW>::new(self.0.hDevMode).ok_or_else(Error::from_thread)?;
        unsafe {
            let stream = SHCreateMemStream(None).ok_or(E_OUTOFMEMORY)?;
            let provider = Provider(PTOpenProvider(printer, 1)?);
            let size = u32::from((*mode.data).dmSize) + u32::from((*mode.data).dmDriverExtra);
            PTConvertDevModeToPrintTicket(provider.0, size, mode.data.cast(), kPTJobScope, &stream)?;
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            Ok(stream)
        }
    }
}

impl Drop for PrintDialog {
    fn drop(&mut self) {
        unsafe {
            if !self.0.hDC.is_invalid() {
                let _ = DeleteDC(self.0.hDC);
            }
            for memory in [self.0.hDevMode, self.0.hDevNames] {
                if !memory.is_invalid() {
                    let _ = GlobalFree(Some(memory));
                }
            }
        }
    }
}

struct Locked<T> {
    memory: HGLOBAL,
    data: *mut T,
}

impl<T> Locked<T> {
    fn new(memory: HGLOBAL) -> Option<Self> {
        let data = unsafe { GlobalLock(memory) }.cast::<T>();
        (!data.is_null()).then_some(Self { memory, data })
    }
}

impl<T> Drop for Locked<T> {
    fn drop(&mut self) {
        let _ = unsafe { GlobalUnlock(self.memory) };
    }
}

struct Provider(HPTPROVIDER);

impl Drop for Provider {
    fn drop(&mut self) {
        let _ = unsafe { PTCloseProvider(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::documents;
    use crate::text::Fonts;

    const CONTENT: Rect = Rect::new(5.0, 5.0, 200.0, 287.0);

    fn sheet(paper: Size, margin: f32) -> Sheet {
        let printable = Rect::new(0.0, 0.0, paper.width, paper.height).inset(margin, margin);
        Sheet { paper, printable, dot: (UNITS_PER_INCH / 600.0, UNITS_PER_INCH / 600.0) }
    }

    fn assert_inside(content: Rect, sheet: &Sheet) -> Fit {
        let fit = fit(content, sheet);
        let area = sheet.printable;
        assert!(content.x * fit.scale + fit.x >= area.x - 0.001);
        assert!(content.y * fit.scale + fit.y >= area.y - 0.001);
        assert!(content.right() * fit.scale + fit.x <= area.right() + 0.001);
        assert!(content.bottom() * fit.scale + fit.y <= area.bottom() + 0.001);
        fit
    }

    #[test]
    fn matching_paper_prints_at_full_size_in_place() {
        assert_eq!(fit(CONTENT, &sheet(A4, 4.0)), Fit { scale: 1.0, x: 0.0, y: 0.0 });
    }

    #[test]
    fn uneven_margins_shift_before_shrinking() {
        let mut sheet = sheet(A4, 0.0);
        sheet.printable = Rect::new(8.0, 3.0, 202.0, 288.0);
        let fit = assert_inside(CONTENT, &sheet);
        assert_eq!(fit.scale, 1.0);
        assert!((fit.x - 3.0).abs() < 0.001 && (fit.y + 1.0).abs() < 0.001);
    }

    #[test]
    fn wide_margins_shrink_just_enough() {
        let fit = assert_inside(CONTENT, &sheet(A4, 10.0));
        assert!((fit.scale - 190.0 / 200.0).abs() < 0.001);
    }

    #[test]
    fn shorter_paper_centers_the_reduced_page() {
        let letter = Size { width: 215.9, height: 279.4 };
        let fit = assert_inside(CONTENT, &sheet(letter, 5.0));
        let left = CONTENT.x * fit.scale + fit.x;
        let right = letter.width - (CONTENT.right() * fit.scale + fit.x);
        assert!(fit.scale < 1.0 && (left - right).abs() < 0.001);
    }

    #[test]
    fn page_ranges_tolerate_reversed_and_excessive_bounds() {
        assert_eq!(page_range(2, 3, 5), 1..3);
        assert_eq!(page_range(5, 2, 5), 1..5);
        assert_eq!(page_range(0, 9, 5), 0..5);
        assert_eq!(page_range(7, 9, 5), 4..5);
    }

    #[test]
    fn job_status_signals_only_when_finished() {
        unsafe {
            let finished = Arc::new(Signal::new().unwrap());
            let sink: IPrintDocumentPackageStatusEvent =
                StatusSink { finished: finished.clone(), owner: 0, failure: WM_APP }.into();
            let is_finished = || WaitForSingleObject(finished.handle(), 0) == WAIT_OBJECT_0;
            let mut status = PrintDocumentPackageStatus {
                Completion: PrintDocumentPackageCompletion_InProgress,
                ..Default::default()
            };
            sink.PackageStatusUpdated(&status).unwrap();
            assert!(!is_finished());
            status.Completion = PrintDocumentPackageCompletion_Completed;
            sink.PackageStatusUpdated(&status).unwrap();
            assert!(is_finished());
        }
    }

    #[test]
    fn records_every_page_without_a_printer() {
        let fonts = Fonts::new().unwrap();
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/nfce-homologacao.xml");
        let document = documents::open(sample.as_ref(), &fonts).unwrap();
        let (_, device) = graphics::create_device(Engine::Cpu).unwrap();
        let context = unsafe { device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE).unwrap() };
        for page in &document.pages {
            record_page(&context, page, document.content, &sheet(A4, 4.0)).unwrap();
        }
    }

    #[test]
    fn printed_codes_keep_their_size_on_every_printer() {
        let fonts = Fonts::new().unwrap();
        let (_, device) = graphics::create_device(Engine::Cpu).unwrap();
        let context = unsafe { device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE).unwrap() };
        for name in ["nfe-cnpj-alfanumerico", "cte-400-cnpj-alfanumerico", "mdfe-300-contingencia", "nfce-homologacao"]
        {
            let sample = format!("{}/tests/samples/{name}.xml", env!("CARGO_MANIFEST_DIR"));
            let document = documents::open(sample.as_ref(), &fonts).unwrap();
            for (dpi, dpi_y) in [(203.0, 203.0), (300.0, 300.0), (600.0, 600.0), (240.0, 144.0)] {
                let sheet = Sheet { dot: (UNITS_PER_INCH / dpi, UNITS_PER_INCH / dpi_y), ..sheet(document.paper, 2.0) };
                for item in document.pages.iter().flatten() {
                    let expected = match item {
                        Item::Barcode { area, .. } | Item::QrCode { area, .. } => area.width,
                        _ => continue,
                    };
                    let commands = record_page(&context, std::slice::from_ref(item), document.content, &sheet).unwrap();
                    let ink = unsafe { context.GetImageLocalBounds(&commands).unwrap() };
                    let width = (ink.right - ink.left) / UNITS_PER_MM;
                    assert!((width - expected).abs() <= 2.0 * MM_PER_INCH / dpi, "{name} {dpi}: {width} {expected}");
                }
            }
        }
    }

    #[test]
    fn barcode_edges_follow_the_horizontal_resolution() {
        let (_, device) = graphics::create_device(Engine::Cpu).unwrap();
        let context = unsafe { device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE).unwrap() };
        let sheet = Sheet { dot: (UNITS_PER_INCH / 240.0, UNITS_PER_INCH / 144.0), ..sheet(A4, 2.0) };
        let area = Rect::new(20.0, 20.0, 100.0, 10.0);
        for end in (7..200u8).step_by(7) {
            let bar = Item::Barcode { area, widths: vec![end, 200 - end] };
            let commands = record_page(&context, &[bar], CONTENT, &sheet).unwrap();
            let ink = unsafe { context.GetImageLocalBounds(&commands).unwrap() };
            let ideal = (area.x + area.width * f32::from(end) / 200.0) * UNITS_PER_MM;
            assert!((ink.right - ideal).abs() <= UNITS_PER_INCH / 240.0 / 2.0 + 0.01, "{end}: {} {ideal}", ink.right);
        }
    }
}
