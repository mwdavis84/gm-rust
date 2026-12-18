//! Windows Camera's return-for-result protocol, as used by Windows App SDK
//! dev/Interop/CameraCaptureUI. ApplicationData::Current requires MSIX identity.
//! Use our own two temporary files instead, even for a plain cargo build.
use crate::prepare::Prepared;
use windows::{
    ApplicationModel::DataTransfer::SharedStorageAccessManager as Share,
    Foundation::{Collections::ValueSet, IPropertyValue, PropertyValue, Uri},
    Storage::StorageFile,
    System::{LaunchUriStatus, Launcher, LauncherOptions},
    Win32::{Foundation::HWND, System::WinRT::*, UI::Shell::IInitializeWithWindow},
    core::{HSTRING, Interface, Result as WinResult},
};

const CAMERA: &str = "Microsoft.WindowsCamera_8wekyb3d8bbwe";
const PICKER: &str = "microsoft.windows.camera.picker:";

struct Output {
    path: tempfile::TempPath,
    token: HSTRING,
}
impl Output {
    fn new(extension: &str) -> WinResult<Self> {
        let path = tempfile::Builder::new()
            .suffix(extension)
            .tempfile()?
            .into_temp_path();
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.join()?;
        Ok(Self {
            token: Share::AddFile(&file)?,
            path,
        })
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        // Best effort. A redeemed token may already have been revoked.
        let _ = Share::RemoveFile(&self.token);
    }
}

struct Request {
    photo: Output,
    video: Output,
    properties: ValueSet,
}
impl Request {
    fn new() -> WinResult<Self> {
        let photo = Output::new(".jpg")?;
        let video = Output::new(".mp4")?;
        let properties = ValueSet::new()?;
        for (name, value) in [
            ("MediaType", &HSTRING::from("photoOrVideo")),
            ("PhotoFileToken", &photo.token),
            ("VideoFileToken", &video.token),
        ] {
            properties.Insert(&name.into(), &PropertyValue::CreateString(value)?)?;
        }
        for name in ["AllowCropping", "AllowTrimming"] {
            properties.Insert(&name.into(), &PropertyValue::CreateBoolean(true)?)?;
        }
        // JPEG, MP4, native resolution, no forced crop size or recording duration.
        for name in [
            "PhotoFormat",
            "MaxResolution",
            "PhotoCropWidth",
            "PhotoCropHeight",
            "PhotoCropARWidth",
            "PhotoCropARHeight",
            "VideoFormat",
            "MaxVideoResolution",
            "MaxDurationInSeconds",
        ] {
            properties.Insert(&name.into(), &PropertyValue::CreateInt32(0)?)?;
        }
        Ok(Self {
            photo,
            video,
            properties,
        })
    }
    fn options(owner: HWND) -> WinResult<LauncherOptions> {
        let options = LauncherOptions::new()?;
        unsafe {
            options.cast::<IInitializeWithWindow>()?.Initialize(owner)?;
        }
        options.SetTargetApplicationPackageFamilyName(&CAMERA.into())?;
        options.SetDisplayApplicationPicker(false)?;
        options.SetTreatAsUntrusted(false)?;
        Ok(options)
    }
    fn selected(&self, data: &ValueSet) -> WinResult<Option<std::path::PathBuf>> {
        let key = "SelectedTokens".into();
        if !data.HasKey(&key)? {
            return Ok(None);
        }
        let token = data.Lookup(&key)?.cast::<IPropertyValue>()?.GetString()?;
        if token.is_empty() {
            return Ok(None);
        }
        // Camera can return the original token or issue a fresh grant for the result.
        for output in [&self.photo, &self.video] {
            if token == output.token {
                return Ok(Some(output.path.to_path_buf()));
            }
        }
        let file = Share::RedeemTokenForFileAsync(&token)?.join()?;
        Ok(Some(file.Path()?.to_os_string().into()))
    }
    fn launch(&self, owner: HWND) -> WinResult<Option<std::path::PathBuf>> {
        let uri = Uri::CreateUri(&PICKER.into())?;
        let options = Self::options(owner)?;
        let reply =
            Launcher::LaunchUriForResultsWithDataAsync(&uri, &options, &self.properties)?.join()?;
        if matches!(
            reply.Status()?,
            LaunchUriStatus::AppUnavailable | LaunchUriStatus::ProtocolUnavailable
        ) {
            return Err(windows::Win32::Foundation::ERROR_NOT_FOUND
                .to_hresult()
                .into());
        }
        match reply.Result() {
            Ok(data) => self.selected(&data),
            Err(e) if e.code().0 == 0 || e.code() == windows::Win32::Foundation::E_POINTER => {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }
}

pub(crate) struct Apartment;
impl Apartment {
    pub(crate) fn init() -> WinResult<Self> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

pub fn capture(owner: isize) -> Result<Option<Prepared>, String> {
    let _apartment = Apartment::init().map_err(|_| "Could not initialize Windows Camera")?;
    let request =
        Request::new().map_err(|e| format!("Couldn’t prepare camera files ({})", e.code()))?;
    match request.launch(HWND(owner as _)) {
        Ok(Some(path)) => crate::prepare::prepare(path).map(Some),
        Ok(None) => Ok(None),
        Err(e) if e.code().0 as u32 == 0x800704c7 => Ok(None),
        Err(e) if e.code() == windows::Win32::Foundation::ERROR_NOT_FOUND.to_hresult() => {
            Err("Install Windows Camera or choose Photos and videos.".into())
        }
        Err(e) => Err(format!(
            "Couldn’t open Windows Camera ({}). Try Photos and videos.",
            e.code()
        )),
    }
}

#[cfg(test)]
#[test]
#[ignore = "Requires Windows Camera. Tests the file grants and picker registration without capture."]
fn desktop_camera_handoff_without_capture() -> WinResult<()> {
    use windows::{
        System::{LaunchQuerySupportStatus, LaunchQuerySupportType},
        Win32::UI::WindowsAndMessaging::*,
        core::w,
    };
    let _apt = Apartment::init()?;
    let owner = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("STATIC"),
            w!("Test"),
            WS_OVERLAPPED,
            0,
            0,
            240,
            240,
            None,
            None,
            None,
            None,
        )?
    };
    let options = Request::options(owner);
    unsafe {
        DestroyWindow(owner)?;
    }
    assert_eq!(options?.TargetApplicationPackageFamilyName()?, CAMERA);
    let supported = Launcher::QueryUriSupportWithPackageFamilyNameAsync(
        &Uri::CreateUri(&PICKER.into())?,
        LaunchQuerySupportType::UriForResults,
        &CAMERA.into(),
    )?
    .join()?;
    assert_eq!(supported, LaunchQuerySupportStatus::Available);
    let req = Request::new()?;
    let reply = ValueSet::new()?;
    assert_eq!(req.selected(&reply)?, None);
    let paths = [req.photo.path.to_path_buf(), req.video.path.to_path_buf()];
    for (i, key) in ["PhotoFileToken", "VideoFileToken"].iter().enumerate() {
        let token = req
            .properties
            .Lookup(&(*key).into())?
            .cast::<IPropertyValue>()?
            .GetString()?;
        let file = Share::RedeemTokenForFileAsync(&token)?.join()?;
        let returned = Share::AddFile(&file)?;
        reply.Insert(
            &"SelectedTokens".into(),
            &PropertyValue::CreateString(&returned)?,
        )?;
        assert_eq!(req.selected(&reply)?.unwrap(), paths[i]);
    }
    drop(req);
    assert!(paths.iter().all(|p| !p.exists()));
    Ok(())
}
