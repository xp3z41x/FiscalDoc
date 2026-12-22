#![windows_subsystem = "windows"]

use fiscaldoc::graphics::Engine;
use fiscaldoc::window;
use std::ffi::OsString;
use std::path::PathBuf;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
use windows::core::{HSTRING, Result, w};

fn main() -> Result<()> {
    let result = start();
    if let Err(error) = &result {
        let text = HSTRING::from(format!("O FiscalDoc não conseguiu iniciar.\n{}", error.message()));
        unsafe { MessageBoxW(None, &text, w!("FiscalDoc"), MB_ICONERROR) };
    }
    result
}

fn start() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _ = CreateMutexW(None, false, w!("FiscalDocRunning"));
    }
    let is_option = |argument: &OsString| argument.to_string_lossy().starts_with("--");
    let (options, files): (Vec<_>, Vec<_>) = std::env::args_os().skip(1).partition(is_option);
    let on_cpu = options.iter().any(|option| option.eq_ignore_ascii_case("--cpu"));
    let engine = if on_cpu { Engine::Cpu } else { Engine::Gpu };
    let absolute = |file: OsString| std::path::absolute(&file).unwrap_or_else(|_| file.into());
    let files: Vec<PathBuf> = files.into_iter().map(absolute).collect();
    window::leave_current_folder();
    window::run(&files, engine)
}
