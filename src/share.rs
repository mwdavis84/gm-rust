//! Windows desktop sharing. Never keep a usable invitation after its dialog closes.
use windows::{
    ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager},
    Foundation::{TypedEventHandler, Uri},
    Win32::{Foundation::HWND, UI::Shell::IDataTransferManagerInterop},
    core::{HSTRING, Result, factory},
};
thread_local! {
    static PREVIOUS: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
}

pub fn show(
    handle: raw_window_handle::Win32WindowHandle,
    link: std::sync::Weak<String>,
) -> Result<()> {
    let api = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    let hwnd = HWND(handle.hwnd.get() as _);
    // Both calls run on the main window's thread while Iced lends its HWND.
    let manager: DataTransferManager = unsafe { api.GetForWindow(hwnd)? };
    if let Some(token) = PREVIOUS.take() {
        manager.RemoveDataRequested(token)?;
    }
    let token = manager.DataRequested(&TypedEventHandler::<
        DataTransferManager,
        DataRequestedEventArgs,
    >::new(move |_, args| {
        let request = args.ok()?.Request()?;
        if let Some(url) = link.upgrade() {
            let data = request.Data()?;
            data.Properties()?
                .SetTitle(&HSTRING::from("GroupMe invitation"))?;
            data.SetWebLink(&Uri::CreateUri(&HSTRING::from(url.as_str()))?)?;
        } else {
            request.FailWithDisplayText(&HSTRING::from("Reopen the invitation to share it."))?;
        }
        Ok(())
    }))?;
    PREVIOUS.set(Some(token));
    unsafe { api.ShowShareUIForWindow(hwnd) }
}
