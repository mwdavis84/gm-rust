//! Windows-only MP4 editing. All file and encoder work runs on blocking workers.
use chat_service::{MAX_VIDEO_BYTES, Media};
use std::{path::Path, sync::Arc};
use windows::{
    Foundation::TimeSpan,
    Media::{
        Editing::{MediaClip, MediaComposition, MediaTrimmingPreference, VideoFramePrecision},
        Transcoding::TranscodeFailureReason,
    },
    Storage::{
        StorageFile,
        Streams::{Buffer, DataReader, InputStreamOptions},
    },
    Win32::System::WinRT::*,
    core::{HSTRING, Result as WinResult},
};

struct Apartment;
impl Apartment {
    fn init() -> Result<Self, String> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
            .map_err(|_| "Couldn’t start the Windows media editor.")?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

#[derive(Clone)]
pub struct Cut {
    pub path: Arc<tempfile::TempPath>,
    pub size: u64,
    pub duration: u64,
    pub width: u32,
    pub height: u32,
    pub start: u64,
    pub end: u64,
    pub compress: bool,
}

fn storage(path: &Path) -> WinResult<StorageFile> {
    StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.join()
}
fn open(path: &Path) -> WinResult<MediaClip> {
    MediaClip::CreateFromFileAsync(&storage(path)?)?.join()
}
fn metadata(path: &Path) -> WinResult<(u64, u32, u32)> {
    let clip = open(path)?;
    let props = clip.GetVideoEncodingProperties()?;
    Ok((
        (clip.OriginalDuration()?.duration.max(0) as u64) / 10000,
        props.Width()?,
        props.Height()?,
    ))
}

fn temporary() -> Result<tempfile::TempPath, String> {
    tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile()
        .map(|f| f.into_temp_path())
        .map_err(|_| "Couldn’t create a temporary video.".into())
}

impl Cut {
    pub fn read(source: &Path) -> Result<Self, String> {
        let _apt = Apartment::init()?;
        let path = temporary()?;
        // Take a disk snapshot. The camera's grant expires once its request closes.
        let size = std::fs::copy(source, &path)
            .map_err(|_| "Couldn’t stage the video. Check free disk space.")?;
        let (duration, width, height) =
            metadata(&path).map_err(|_| "Windows could not read this MP4.")?;
        if duration == 0 || width == 0 || height == 0 {
            return Err("Choose a video with a playable picture and duration.".into());
        }
        Ok(Self {
            path: Arc::new(path),
            size,
            duration,
            width,
            height,
            start: 0,
            end: duration,
            compress: false,
        })
    }
    pub fn changed(&self) -> bool {
        self.start != 0 || self.end != self.duration
    }
    pub fn oversized(&self) -> bool {
        self.size > MAX_VIDEO_BYTES as u64
    }
    pub fn finish(&self) -> Result<Media, String> {
        let _apt = Apartment::init()?;
        if self.start >= self.end || self.end > self.duration {
            return Err("Select a valid section of the video.".into());
        }
        if !self.changed() && !self.compress {
            if self.oversized() {
                return Err("Trim this video or choose compression.".into());
            }
            return ready(&self.path);
        }
        for attempt in 0..if self.compress { 4 } else { 1 } {
            let output = temporary()?;
            let failure = self
                .render(&output, attempt)
                .map_err(|e| format!("Windows couldn’t encode the video ({}).", e.code()))?;
            if failure != TranscodeFailureReason::None {
                return Err(
                    "Windows couldn’t encode this video. Check the installed codecs.".into(),
                );
            }
            if output
                .metadata()
                .map_err(|_| "Couldn’t read encoded video.")?
                .len()
                <= MAX_VIDEO_BYTES as u64
            {
                return ready(&output);
            }
        }
        Err(
            "The edited video is still over 350 MiB. Try a shorter selection or compression."
                .into(),
        )
    }
    fn render(&self, path: &Path, attempt: i32) -> WinResult<TranscodeFailureReason> {
        let source = open(&self.path)?;
        source.SetTrimTimeFromStart(TimeSpan {
            duration: self.start as i64 * 10000,
        })?;
        source.SetTrimTimeFromEnd(TimeSpan {
            duration: (self.duration - self.end) as i64 * 10000,
        })?;
        let composition = MediaComposition::new()?;
        composition.Clips()?.Append(&source)?;
        let profile = composition.CreateDefaultEncodingProfile()?;
        let video = profile.Video()?;
        let (mut w, mut h) = (self.width, self.height);
        if self.compress {
            let secs = (self.end - self.start) as f64 / 1000.;
            let budget =
                (MAX_VIDEO_BYTES as f64 * 8. * 0.90 / secs - 192000.) * 0.72_f64.powi(attempt);
            let scale = (budget.max(0.) / (w as f64 * h as f64 * 3.))
                .sqrt()
                .min(0.75 * 0.8_f64.powi(attempt));
            w = (((w as f64 * scale) as u32) & !1).max(2);
            h = (((h as f64 * scale) as u32) & !1).max(2);
            video.SetBitrate(budget.clamp(96000., 8000000.) as u32)?;
        }
        video.SetWidth(w)?;
        video.SetHeight(h)?;
        composition
            .RenderToFileWithProfileAsync(
                &storage(path)?,
                MediaTrimmingPreference::Precise,
                &profile,
            )?
            .join()
    }
}
fn poster(path: &Path) -> WinResult<Vec<u8>> {
    let clip = open(path)?;
    let composition = MediaComposition::new()?;
    composition.Clips()?.Append(&clip)?;
    let image = composition
        .GetThumbnailAsync(
            TimeSpan::default(),
            480,
            0,
            VideoFramePrecision::NearestFrame,
        )?
        .join()?;
    let size = image.Size()?.min(8 * 1024 * 1024) as u32;
    let buffer = image
        .ReadAsync(&Buffer::Create(size)?, size, InputStreamOptions::None)?
        .join()?;
    let mut bytes = vec![0; buffer.Length()? as usize];
    DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
    Ok(bytes)
}
fn ready(path: &Path) -> Result<Media, String> {
    let preview = poster(path)
        .ok()
        .and_then(|b| match crate::compose::encoded(b).ok()? {
            Media::Encoded(key, bytes) => Some((key, bytes)),
            _ => None,
        });
    let Media::Clip(bytes, _) = crate::compose::attachment(path.to_owned())? else {
        return Err("Invalid MP4.".into());
    };
    Ok(Media::Clip(bytes, preview))
}
#[test]
#[ignore = "Requires the six-second synthetic MP4 from scripts/make-video-fixture.ps1"]
fn passthrough_and_trim_and_compress() {
    let path = Path::new("target/color-sample.mp4");
    let mut cut = Cut::read(path).unwrap();
    let Media::Clip(original, poster) = cut.finish().unwrap() else {
        panic!()
    };
    assert_eq!(original, std::fs::read(path).unwrap());
    assert!(poster.is_some(), "missing preview");
    cut.start = 1200;
    cut.end = 3700;
    for compress in [false, true] {
        cut.compress = compress;
        let Media::Clip(data, _) = cut.finish().unwrap() else {
            panic!()
        };
        let temp = temporary().unwrap();
        std::fs::write(&temp, data).unwrap();
        let output = Cut::read(&temp).unwrap();
        assert!(
            output.duration.abs_diff(2500) < 150,
            "got {}",
            output.duration
        );
        if compress {
            assert!(output.width < cut.width && output.height < cut.height);
        } else {
            assert_eq!((output.width, output.height), (cut.width, cut.height));
        }
    }
}
