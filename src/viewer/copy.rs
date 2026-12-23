//! Copy the original attachment, never the thumbnail or the current playback frame.
use super::*;
use std::sync::{Mutex, Weak};
use tempfile::TempPath;

#[derive(Clone)]
pub enum Source {
    Attachment(Media),
    Video(Arc<TempPath>),
}
impl Source {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Video(_) | Self::Attachment(Media::Clip(..) | Media::Video { .. }) => {
                "Copy video"
            }
            _ => "Copy image",
        }
    }
}
impl Layers {
    pub fn viewer_source(&self, id: Id) -> Option<Source> {
        #[cfg(windows)]
        if let Some(p) = self.player.as_ref().filter(|p| p.window == id) {
            return p
                .file
                .clone()
                .filter(|_| p.voice.is_none() && self.editing.is_none())
                .map(Source::Video);
        }
        self.images
            .get(&id)
            .map(|v| Source::Attachment(v.image.clone()))
    }
}

// Linux needs an active clipboard owner. File lists on all platforms need
// their backing file even after closing the viewer or evicting a cached video.
struct Owner {
    _clipboard: arboard::Clipboard,
    file: Option<Arc<TempPath>>,
}
#[derive(Default, Clone)]
pub struct Clipboard(Arc<Mutex<Option<Owner>>>);
impl Clipboard {
    pub fn file(&self) -> Option<Arc<TempPath>> {
        self.0.lock().ok()?.as_ref()?.file.clone()
    }
}
#[derive(Default)]
pub struct State {
    pub clipboard: Clipboard,
    pub status: Option<(Id, String)>,
    pending: Option<Arc<()>>,
    serial: u64,
}
impl State {
    pub fn cancel(&mut self) {
        self.pending = None;
        self.status = None;
        self.serial += 1;
    }
}

impl App {
    pub(super) fn copy_action(&mut self, action: Action) -> Task<Msg> {
        let epoch = self.epoch;
        match action {
            Action::Menu(id, at) if self.layers.viewer_source(id).is_some() => {
                self.fx.menu = Some((id, at, crate::app::activity::Menu::Viewer));
                return crate::ui::tab::traverse(id, false);
            }
            Action::Copy(id, mut source) => {
                self.fx.menu = None;
                if let Source::Attachment(Media::Video { url, .. }) = &source
                    && let Some(file) = self.layers.videos.get(url)
                {
                    source = Source::Video(file.clone());
                }
                let state = &mut self.layers.copy;
                state.cancel();
                let serial = state.serial;
                let token = Arc::new(());
                let request = Arc::downgrade(&token);
                state.pending = Some(token);
                state.status = Some((id, "Copying…".into()));
                let clipboard = state.clipboard.clone();
                let service = self.active.service.clone();
                return Task::perform(copy(service, source, clipboard, request), move |result| {
                    Msg::View(Action::Copied(epoch, serial, result))
                });
            }
            Action::Copied(e, serial, result)
                if e == epoch && serial == self.layers.copy.serial =>
            {
                let state = &mut self.layers.copy;
                state.pending = None;
                if let Some((_, message)) = &mut state.status {
                    let seconds = if result.is_ok() { 2 } else { 5 };
                    *message = result.err().unwrap_or_else(|| "Copied to clipboard".into());
                    return Task::perform(
                        tokio::time::sleep(std::time::Duration::from_secs(seconds)),
                        move |_| Msg::View(Action::ClearCopy(epoch, serial)),
                    );
                }
            }
            Action::ClearCopy(e, serial) if e == epoch && serial == self.layers.copy.serial => {
                self.layers.copy.status = None;
            }
            _ => {}
        }
        Task::none()
    }
}

enum Payload {
    Pixels(image::RgbaImage),
    File(Arc<TempPath>),
}
fn image_payload(data: Bytes, ext: &str) -> Result<Payload, String> {
    if data.len() > chat_service::MAX_IMAGE_BYTES {
        return Err("Image too large to copy.".into());
    }
    if ext == "svg" {
        // Only bundled illustrations use this format.
        use resvg::{tiny_skia, usvg};
        let tree = usvg::Tree::from_data(&data, &Default::default())
            .map_err(|_| "Invalid illustration.")?;
        let size = tree.size().to_int_size();
        let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height())
            .ok_or("Invalid illustration size.")?;
        resvg::render(
            &tree,
            tiny_skia::Transform::identity(),
            &mut pixmap.as_mut(),
        );
        return Ok(Payload::Pixels(image::RgbaImage::from_fn(
            size.width(),
            size.height(),
            |x, y| {
                let p = pixmap.pixel(x, y).unwrap().demultiply();
                image::Rgba([p.red(), p.green(), p.blue(), p.alpha()])
            },
        )));
    }
    if crate::photo::animation(&data, crate::media::image_limits())?.is_some() {
        return media_file(&data, &format!(".{ext}")).map(Payload::File);
    }
    let input = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .map_err(|_| "Unknown image format.")?;
    let image = crate::media::still_image(input).ok_or("Couldn’t decode the image.")?;
    Ok(Payload::Pixels(image.into_rgba8()))
}

async fn prepare(service: Service, source: Source) -> Result<Payload, String> {
    match source {
        Source::Attachment(media @ (Media::Video { .. } | Media::Clip(..))) => {
            prepare_video(service, media).await.map(Payload::File)
        }
        Source::Video(path) => Ok(Payload::File(path)),
        Source::Attachment(image) => {
            let (data, ext) = original(service, image).await?;
            tokio::task::spawn_blocking(move || image_payload(data, ext))
                .await
                .map_err(|_| "Couldn’t prepare image.")?
        }
    }
}

async fn copy(
    service: Service,
    source: Source,
    clipboard: Clipboard,
    request: Weak<()>,
) -> Result<(), String> {
    let payload = prepare(service, source).await?;
    tokio::task::spawn_blocking(move || {
        // Serialize writes, and discard a slow download after another copy or sign-out.
        let mut owner = clipboard.0.lock().map_err(|_| "Clipboard unavailable.")?;
        if request.strong_count() > 0 {
            *owner = Some(write(payload).map_err(|_| "Couldn’t copy to the clipboard.")?);
        }
        Ok(())
    })
    .await
    .map_err(|_| "Couldn’t copy media.")?
}

fn write(payload: Payload) -> Result<Owner, arboard::Error> {
    let mut clipboard = arboard::Clipboard::new()?;
    let file = match payload {
        Payload::Pixels(image) => {
            clipboard.set_image(arboard::ImageData {
                width: image.width() as usize,
                height: image.height() as usize,
                bytes: image.into_raw().into(),
            })?;
            None
        }
        Payload::File(path) => {
            // arboard's Windows file_list adds CF_HDROP alongside existing formats.
            #[cfg(windows)]
            clipboard.clear()?;
            clipboard.set().file_list(&[&**path])?;
            Some(path)
        }
    };
    Ok(Owner {
        _clipboard: clipboard,
        file,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Frame, Rgba, RgbaImage, codecs::gif::GifEncoder};

    fn animation() -> Bytes {
        let mut bytes = vec![];
        {
            let mut encoder = GifEncoder::new(&mut bytes);
            for color in [[255, 0, 0, 255], [0, 255, 0, 255]] {
                encoder
                    .encode_frame(Frame::new(RgbaImage::from_pixel(2, 1, Rgba(color))))
                    .unwrap();
            }
        }
        bytes.into()
    }

    #[tokio::test]
    async fn copies_original_pixels_and_preserves_animated_files_and_clips() {
        let service: Service = Arc::new(local_service::LocalService::default());
        let pixels = RgbaImage::from_pixel(1400, 2, Rgba([10, 20, 30, 40]));
        let mut png = std::io::Cursor::new(Vec::new());
        pixels.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let still = Media::Encoded("photo".into(), png.into_inner().into());
        let Payload::Pixels(copied) = prepare(service.clone(), Source::Attachment(still))
            .await
            .unwrap()
        else {
            panic!("expected pixels");
        };
        assert_eq!(copied, pixels);
        let gif = animation();
        let video = Bytes::from_static(b"\0\0\0\x18ftypmp42");
        for (media, expected, ext) in [
            (
                Media::Encoded("opaque-key".into(), gif.clone()),
                gif.clone(),
                "gif",
            ),
            (
                Media::Clip(video.clone(), Some(("poster".into(), gif))),
                video,
                "mp4",
            ),
        ] {
            let Payload::File(path) = prepare(service.clone(), Source::Attachment(media))
                .await
                .unwrap()
            else {
                panic!("expected a file");
            };
            assert_eq!(path.extension().unwrap(), ext);
            assert_eq!(std::fs::read(&**path).unwrap(), expected);
            let name = path.to_path_buf();
            drop(path);
            assert!(!name.exists());
        }
        assert!(image_payload(Bytes::from_static(b"bad"), "png").is_err());
        assert!(video_file(Bytes::from_static(b"bad")).is_err());
    }

    #[test]
    #[ignore = "replaces the system clipboard"]
    fn clipboard_round_trip() {
        let pixels = RgbaImage::from_pixel(2, 2, Rgba([10, 20, 30, 255]));
        let _still = write(Payload::Pixels(pixels.clone())).unwrap();
        let mut reader = arboard::Clipboard::new().unwrap();
        assert_eq!(reader.get_image().unwrap().bytes.as_ref(), pixels.as_raw());
        let bytes = animation();
        let owner = write(image_payload(bytes.clone(), "gif").unwrap()).unwrap();
        assert!(reader.get_image().is_err());
        let paste = crate::compose::clipboard(owner.file.clone()).unwrap();
        assert!(
            matches!(paste, crate::compose::Paste::Image(crate::prepare::Prepared::Ready(Media::Encoded(_, data))) if data == bytes)
        );
    }
}
