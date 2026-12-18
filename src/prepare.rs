//! Stage files on worker threads. Only approved edits become draft attachments.
use crate::compose;
use chat_service::{Bytes, FileSource, MAX_FILE_BYTES, MAX_IMAGE_BYTES, Media, valid_document};
use std::{
    io::{Cursor, Read},
    path::PathBuf,
};

#[derive(Clone)]
pub enum Prepared {
    Ready(Media),
    Review(Review),
}
#[derive(Clone)]
pub enum Review {
    Image {
        bytes: Bytes,
        width: u32,
        height: u32,
    },
    Movie(crate::export::Cut),
}
impl Review {
    pub fn finish(&self) -> Result<Media, String> {
        match self {
            Self::Image {
                bytes,
                width,
                height,
            } => compress_photo(bytes, *width, *height),
            Self::Movie(cut) => cut.finish(),
        }
    }
}
pub fn prepare(path: PathBuf) -> Result<Prepared, String> {
    let meta = path.metadata().map_err(|_| "Couldn’t open attachment.")?;
    if !meta.is_file() || meta.len() == 0 {
        return Err("Choose a non-empty file.".into());
    }
    let name = path
        .file_name()
        .ok_or("Missing file name.")?
        .to_string_lossy()
        .into_owned();
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let image = matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif");
    let max = match ext.as_str() {
        "mp4" => {
            #[cfg(windows)]
            return crate::export::Cut::read(&path).map(|cut| Prepared::Review(Review::Movie(cut)));
            #[cfg(not(windows))]
            {
                if let Some(exe) = crate::export::encoder()
                    && let Ok(cut) = crate::export::Cut::portable(&path, exe)
                {
                    return Ok(Prepared::Review(Review::Movie(cut)));
                }
                return compose::attachment(path).map(Prepared::Ready);
            }
        }
        _ if image => 256 * 1024 * 1024,
        _ => MAX_FILE_BYTES,
    };
    if !valid_document(&name) {
        return Err("GroupMe doesn’t allow this file type.".into());
    }
    let mut data = vec![];
    if meta.len() <= max as u64 {
        std::fs::File::open(&path)
            .and_then(|f| f.take(max as u64 + 1).read_to_end(&mut data))
            .map_err(|_| "Couldn’t read attachment.")?;
    }
    if data.is_empty() || data.len() > max {
        return Err(if !image {
            "Files must be 50 MiB or smaller."
        } else {
            "Image exceeds the 256 MiB editing limit."
        }
        .into());
    }
    if !image {
        return Ok(Prepared::Ready(Media::File {
            name,
            size: data.len() as u64,
            source: FileSource::Local(data.into()),
        }));
    }
    photo(data)
}
pub fn photo(data: Vec<u8>) -> Result<Prepared, String> {
    let (width, height) = image::ImageReader::new(Cursor::new(&data))
        .with_guessed_format()
        .map_err(|_| "Unknown image format.")?
        .into_dimensions()
        .map_err(|_| "Invalid image.")?;
    if data.len() > MAX_IMAGE_BYTES
        || width > 10000
        || height > 10000
        || u64::from(width) * u64::from(height) > 30_000_000
    {
        return Ok(Prepared::Review(Review::Image {
            bytes: data.into(),
            width,
            height,
        }));
    }
    compose::encoded(data).map(Prepared::Ready)
}
fn compress_photo(data: &[u8], width: u32, height: u32) -> Result<Media, String> {
    use image::{
        AnimationDecoder, ImageDecoder,
        codecs::{
            gif::{GifDecoder, GifEncoder, Repeat},
            webp::WebPDecoder,
        },
    };
    let limit = width.max(height);
    let mut target = (limit.saturating_mul(3) / 4).clamp(1, 4096);
    if u64::from(width) * u64::from(height) > 100_000_000 {
        return Err("Image is too large to edit safely.".into());
    }
    let animated_webp = data.starts_with(b"RIFF")
        && WebPDecoder::new(Cursor::new(data)).is_ok_and(|d| d.has_animation());
    if data.starts_with(b"GIF8") || animated_webp {
        for _ in 0..6 {
            let frames = if animated_webp {
                WebPDecoder::new(Cursor::new(data))
                    .map_err(|_| "Invalid WebP.")?
                    .into_frames()
            } else {
                GifDecoder::new(Cursor::new(data))
                    .map_err(|_| "Invalid GIF.")?
                    .into_frames()
            };
            let mut output = Vec::new();
            let mut encoder = GifEncoder::new_with_speed(&mut output, 15);
            encoder
                .set_repeat(Repeat::Infinite)
                .map_err(|_| "Couldn’t encode animation.")?;
            for frame in frames {
                let f = frame.map_err(|_| "Invalid animation frame.")?;
                let delay = f.delay();
                let small = image::DynamicImage::from(f.into_buffer()).thumbnail(target, target);
                encoder
                    .encode_frame(image::Frame::from_parts(small.into_rgba8(), 0, 0, delay))
                    .map_err(|_| "Couldn’t resize animation.")?;
            }
            drop(encoder);
            if output.len() <= MAX_IMAGE_BYTES {
                return compose::encoded(output);
            }
            target = (target / 2).max(1);
        }
        return Err("The animation is still too large.".into());
    }
    let mut decoder = image::ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|_| "Invalid picture.")?
        .into_decoder()
        .map_err(|_| "Couldn’t decode picture.")?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut original =
        image::DynamicImage::from_decoder(decoder).map_err(|_| "Couldn’t decode picture.")?;
    original.apply_orientation(orientation);
    for _ in 0..6 {
        let small = original.thumbnail(target, target);
        let mut output = Cursor::new(Vec::new());
        let format = if original.color().has_alpha() {
            image::ImageFormat::Png
        } else {
            image::ImageFormat::Jpeg
        };
        small
            .write_to(&mut output, format)
            .map_err(|_| "Couldn’t compress image.")?;
        let data = output.into_inner();
        if data.len() <= MAX_IMAGE_BYTES {
            return compose::encoded(data);
        }
        target = (target / 2).max(1);
    }
    Err("Couldn’t fit image in 25 MiB.".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_name_data_and_limits() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("minutes.txt");
        std::fs::write(&path, b"agenda").unwrap();
        assert!(
            matches!(prepare(path.clone()),Ok(Prepared::Ready(Media::File{name,size:6,source:FileSource::Local(data)})) if name=="minutes.txt"&& data=="agenda")
        );
        std::fs::File::create(&path)
            .unwrap()
            .set_len((MAX_FILE_BYTES + 1) as u64)
            .unwrap();
        assert!(prepare(path).is_err());
        assert!(!valid_document("report.Ps1"));
        assert!(!valid_document("../escape"));
        assert!(!valid_document("notes.pdf.EXE. "));
    }
    #[test]
    fn oversized_byte_count_requires_review() {
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(12, 12)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let mut bytes = png.into_inner();
        bytes.resize(MAX_IMAGE_BYTES + 1, 0);
        let Prepared::Review(ask) = photo(bytes).unwrap() else {
            panic!()
        };
        let Media::Encoded(_, result) = ask.finish().unwrap() else {
            panic!()
        };
        assert!(image::load_from_memory(&result).unwrap().width() < 12);
    }
}
