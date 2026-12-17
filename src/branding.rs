//! Shared identity for the main window, pop-outs, and desktop notifications.
use iced::{Task, window};

pub const NAME: &str = env!("CARGO_PKG_NAME");

pub fn icon() -> window::Icon {
    // Windows uses this image for the caption. X11 uses it for the whole app.
    #[cfg(windows)]
    let bytes = include_bytes!("../assets/branding/app-icon-small-24.png");
    #[cfg(not(windows))]
    let bytes = include_bytes!("../assets/branding/app-icon-128.png");
    let rgba = image::load_from_memory(bytes)
        .expect("CrabMe icon")
        .into_rgba8();
    let (width, height) = rgba.dimensions();
    window::icon::from_rgba(rgba.into_raw(), width, height).expect("RGBA icon")
}

pub fn open(settings: window::Settings) -> (window::Id, Task<window::Id>) {
    let (id, opened) = window::open(settings);
    #[cfg(windows)]
    let opened = opened.then(|id| {
        window::run(id, move |window| {
            if let Ok(raw_window_handle::RawWindowHandle::Win32(handle)) =
                window.window_handle().map(|h| h.as_raw())
            {
                set_taskbar_icon(handle);
            }
            id
        })
    });
    (id, opened)
}

#[cfg(windows)]
pub const APP_ID: &str = "CrabMe.Desktop";

#[cfg(windows)]
pub fn set_app_id() {
    use windows::{Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID, core::HSTRING};
    // Match the toast sender before creating the first window.
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID));
    }
}

#[cfg(windows)]
fn set_taskbar_icon(handle: raw_window_handle::Win32WindowHandle) {
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{ICON_BIG, LoadIconW, SendMessageW, WM_SETICON},
        },
        core::PCWSTR,
    };
    // Winit sets only ICON_SMALL. LoadIconW shares the executable's icon
    // (resource 1 from winresource) for the lifetime of the process.
    let resource = PCWSTR(std::ptr::without_provenance(1)); // MAKEINTRESOURCEW(1)
    unsafe {
        if let Ok(module) = GetModuleHandleW(None)
            && let Ok(icon) = LoadIconW(Some(module.into()), resource)
        {
            SendMessageW(
                HWND(handle.hwnd.get() as _),
                WM_SETICON,
                Some(WPARAM(ICON_BIG as usize)),
                Some(LPARAM(icon.0 as isize)),
            );
        }
    }
}
