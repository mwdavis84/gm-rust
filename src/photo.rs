//! An edit recipe is replayed from the immutable source on a worker.
//! Only flattened pixels are encoded. No original chunks or EXIF thumbnails survive.
use chat_service::{Bytes, MAX_IMAGE_BYTES, Media};
use image::{DynamicImage, ImageDecoder, Rgba, RgbaImage, imageops};
use resvg::{tiny_skia, usvg};
use std::{
    io::Cursor,
    sync::{Arc, OnceLock},
};

#[cfg(windows)]
pub const FORMATS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "heic", "heif", "avif"];
#[cfg(not(windows))]
pub const FORMATS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif"];

pub fn import(data: Vec<u8>, ext: &str) -> Result<Vec<u8>, String> {
    if !matches!(ext, "heic" | "heif" | "avif") {
        return Ok(data);
    }
    #[cfg(windows)]
    {
        let pixels=native_decode(&data).map_err(|_|"Cannot convert this still photo. Check the Windows image codec or choose JPEG or PNG.")?;
        let opaque = pixels.pixels().all(|p| p[3] == 255);
        encode(pixels, opaque)
    }
    #[cfg(not(windows))]
    Err("Convert HEIF or AVIF to JPEG or PNG before attaching on this platform.".into())
}

#[cfg(windows)]
fn native_decode(data: &[u8]) -> windows::core::Result<RgbaImage> {
    use windows::{
        Graphics::Imaging::*,
        Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
        core::Error,
    };
    let _apartment = crate::camera::Apartment::init()?;
    let stream = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&stream)?;
    writer.WriteBytes(data)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    stream.Seek(0)?;
    let d = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (w, h) = (d.OrientedPixelWidth()?, d.OrientedPixelHeight()?);
    if d.FrameCount()? != 1 || w.min(h) == 0 || w as u64 * h as u64 > 100_000_000 {
        return Err(Error::empty());
    }
    let bytes = d
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Straight,
            &BitmapTransform::new()?,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::ColorManageToSRgb,
        )?
        .join()?
        .DetachPixelData()?;
    RgbaImage::from_raw(w, h, bytes.to_vec()).ok_or_else(Error::empty)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Crop,
    Pen,
    Highlight,
    Arrow,
    Box,
    Oval,
    Text,
    Sticker,
    Blur,
    Redact,
}
impl Tool {
    pub const ALL: [Self; 10] = [
        Self::Crop,
        Self::Pen,
        Self::Highlight,
        Self::Arrow,
        Self::Box,
        Self::Oval,
        Self::Text,
        Self::Sticker,
        Self::Blur,
        Self::Redact,
    ];
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sticker {
    Crab,
    Star,
    Heart,
}
#[derive(Clone)]
pub struct Mark {
    pub tool: Tool,
    pub points: Vec<(f32, f32)>,
    pub label: String,
    pub sticker: Sticker,
    pub color: u32,
    pub size: u8,
    pub aspect: Option<f32>,
}
#[derive(Clone)]
pub enum Edit {
    Mark(Mark),
    Rotate,
    Flip,
    Straighten(i8),
    Resize(u32),
}
impl Mark {
    fn bounds(&self, w: u32, h: u32) -> (u32, u32, u32, u32) {
        let (a, b) = self.points[0];
        let (c, d) = *self.points.last().unwrap();
        let x = (a.min(c) * w as f32) as u32;
        let y = (b.min(d) * h as f32) as u32;
        let x = x.min(w - 1);
        let y = y.min(h - 1);
        let mut width = ((a.max(c) * w as f32).ceil() as u32)
            .saturating_sub(x)
            .clamp(1, w - x);
        let mut height = ((b.max(d) * h as f32).ceil() as u32)
            .saturating_sub(y)
            .clamp(1, h - y);
        if self.tool == Tool::Crop
            && let Some(r) = self.aspect
        {
            width = width.min(((height as f32 * r).round() as u32).max(1));
            height = height.min(((width as f32 / r).round() as u32).max(1));
        }
        (x, y, width, height)
    }
    pub fn svg(&self, w: u32, h: u32) -> String {
        use Tool::*;
        let color = format!("#{:06x}", self.color);
        let size = (w.min(h) as f32 * self.size as f32 / 500.).max(1.);
        let pt = |(x, y): (f32, f32)| (x * w as f32, y * h as f32);
        let (a, b) = pt(self.points[0]);
        let (c, d) = pt(*self.points.last().unwrap());
        let (x, y, width, height) = self.bounds(w, h);
        let shape = match self.tool {
            Pen | Highlight => {
                let points = self
                    .points
                    .iter()
                    .map(|&p| {
                        let (x, y) = pt(p);
                        format!("{x},{y} ")
                    })
                    .collect::<String>();
                let (stroke, opacity) = if self.tool == Highlight {
                    (size * 5., 0.42)
                } else {
                    (size, 1.)
                };
                format!(
                    r#"<polyline points="{points}{c},{d}" stroke-width="{stroke}" opacity="{opacity}"/>"#
                )
            }
            Arrow => {
                let angle = (d - b).atan2(c - a);
                let wing = |delta: f32| {
                    format!(
                        "{},{}",
                        c - size * 5. * (angle + delta).cos(),
                        d - size * 5. * (angle + delta).sin()
                    )
                };
                format!(
                    r#"<path d="M{a},{b} L{c},{d} M{} L{c},{d} L{}"/>"#,
                    wing(0.55),
                    wing(-0.55)
                )
            }
            Oval => format!(
                r#"<ellipse cx="{}" cy="{}" rx="{}" ry="{}"/>"#,
                (a + c) / 2.,
                (b + d) / 2.,
                width as f32 / 2.,
                height as f32 / 2.
            ),
            Text => {
                let label = self
                    .label
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                format!(
                    r#"<text x="{a}" y="{b}" fill="{color}" stroke="none" font-family="Arial, DejaVu Sans, Helvetica, sans-serif" font-size="{}" font-weight="bold">{label}</text>"#,
                    size * 6.
                )
            }
            Tool::Sticker => {
                let path = match self.sticker {
                    self::Sticker::Heart => "M0 9 L-8 1 C-15 -8 -4 -14 0 -7 C4 -14 15 -8 8 1 Z",
                    _ => "M0 -10 L3 -3 L10 -3 L5 2 L6 10 L0 6 L-6 10 L-5 2 L-10 -3 L-3 -3 Z",
                };
                format!(
                    r#"<path transform="translate({a} {b}) scale({})" d="{path}" stroke="white" stroke-width="0.6" fill="{color}"/>"#,
                    size * 0.75
                )
            }
            Crop => format!(
                r##"<rect x="{x}" y="{y}" width="{width}" height="{height}" stroke="white" stroke-width="2"/><path d="M{x} {y}h{width}v{height}H{x}Z" stroke="#111" stroke-width="1" stroke-dasharray="5 5"/><path stroke="white" stroke-width="3" d="M{x} {y}h9m-9 0v9M{x} {y}m{width} 0m-9 0h9v9M{x} {y}m0 {height}m0-9v9h9M{x} {y}m{width} {height}v-9m0 9h-9"/>"##
            ),
            Redact => format!(
                r#"<rect x="{x}" y="{y}" width="{width}" height="{height}" stroke="none" fill="black"/>"#
            ),
            _ => format!(r#"<rect x="{x}" y="{y}" width="{width}" height="{height}"/>"#),
        };
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><g stroke="{color}" stroke-width="{size}" stroke-linecap="round" stroke-linejoin="round" fill="none">{shape}</g></svg>"#
        )
    }
    fn draw(&self, mut img: RgbaImage) -> Result<RgbaImage, String> {
        use Tool::*;
        let (w, h) = img.dimensions();
        let (x, y, width, height) = self.bounds(w, h);
        match self.tool {
            Crop => return Ok(imageops::crop_imm(&img, x, y, width, height).to_image()),
            Redact => {
                for row in y..y + height {
                    for col in x..x + width {
                        img.put_pixel(col, row, Rgba([0, 0, 0, 255]));
                    }
                }
            }
            Blur => {
                let region = imageops::crop_imm(&img, x, y, width, height).to_image();
                let small = imageops::thumbnail(&region, width.min(48), height.min(48));
                let blurred = imageops::blur(&small, 2.);
                imageops::replace(
                    &mut img,
                    &imageops::resize(&blurred, width, height, imageops::FilterType::Triangle),
                    x.into(),
                    y.into(),
                );
            }
            Sticker if self.sticker == self::Sticker::Crab => {
                let sticker =
                    image::load_from_memory(include_bytes!("../assets/branding/app-icon-512.png"))
                        .map_err(|_| "Missing sticker.")?;
                let n = (w.min(h) * self.size as u32 / 32).clamp(1, w.min(h));
                let stamp = sticker
                    .resize(n, n, imageops::FilterType::Triangle)
                    .into_rgba8();
                imageops::overlay(
                    &mut img,
                    &stamp,
                    x as i64 - n as i64 / 2,
                    y as i64 - n as i64 / 2,
                );
            }
            _ => {
                let mut opts = usvg::Options::default();
                if self.tool == Text {
                    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
                    opts.fontdb = FONTS
                        .get_or_init(|| {
                            let mut db = usvg::fontdb::Database::new();
                            db.load_system_fonts();
                            Arc::new(db)
                        })
                        .clone();
                }
                let tree = usvg::Tree::from_str(&self.svg(w, h), &opts)
                    .map_err(|_| "Cannot draw this annotation.")?;
                let mut layer = tiny_skia::Pixmap::new(w, h).ok_or("Image too large.")?;
                resvg::render(&tree, tiny_skia::Transform::identity(), &mut layer.as_mut());
                let mut visible = false;
                for (p, q) in img.pixels_mut().zip(layer.pixels()) {
                    if q.alpha() != 0 {
                        use image::Pixel;
                        let v = q.demultiply();
                        p.blend(&Rgba([v.red(), v.green(), v.blue(), v.alpha()]));
                        visible = true;
                    }
                }
                if !visible {
                    return Err("No visible mark. Undo and try again inside the picture.".into());
                }
            }
        }
        Ok(img)
    }
}
fn transform(mut pixels: RgbaImage, edits: &[Edit]) -> Result<RgbaImage, String> {
    for edit in edits {
        let (w, h) = pixels.dimensions();
        pixels = match edit {
            Edit::Mark(mark) => mark.draw(pixels)?,
            Edit::Rotate => imageops::rotate90(&pixels),
            Edit::Flip => imageops::flip_horizontal(&pixels),
            Edit::Straighten(angle) => {
                // Zoom just enough to keep all four corners within the original.
                let (sin, cos) = (*angle as f32).to_radians().sin_cos();
                let zoom = cos + sin.abs() * w.max(h) as f32 / w.min(h) as f32;
                let (cx, cy) = ((w - 1) as f32 / 2., (h - 1) as f32 / 2.);
                RgbaImage::from_fn(w, h, |x, y| {
                    let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                    let sx = (cx + (dx * cos + dy * sin) / zoom).clamp(0., (w - 1) as f32);
                    let sy = (cy + (-dx * sin + dy * cos) / zoom).clamp(0., (h - 1) as f32);
                    imageops::interpolate_bilinear(&pixels, sx, sy).unwrap_or(Rgba([0; 4]))
                })
            }
            Edit::Resize(longest) => {
                let scale = *longest as f32 / w.max(h) as f32;
                if scale >= 1. {
                    pixels
                } else {
                    imageops::resize(
                        &pixels,
                        ((w as f32 * scale).round() as u32).max(1),
                        ((h as f32 * scale).round() as u32).max(1),
                        imageops::FilterType::Triangle,
                    )
                }
            }
        }
    }
    Ok(pixels)
}

#[derive(Clone)]
pub struct Output {
    pub media: Media,
    pub width: u32,
    pub height: u32,
    pub animated: bool,
}
fn encode(pixels: RgbaImage, jpeg: bool) -> Result<Vec<u8>, String> {
    let mut data = Cursor::new(Vec::new());
    let image = DynamicImage::from(pixels);
    if jpeg {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 92)
            .encode_image(&image.into_rgb8())
            .map_err(|_| "Unable to encode JPEG.")?;
    } else {
        image
            .write_to(&mut data, image::ImageFormat::Png)
            .map_err(|_| "Unable to encode PNG.")?;
    }
    Ok(data.into_inner())
}
pub fn animation(
    source: &[u8],
    limits: image::Limits,
) -> Result<Option<image::Frames<'_>>, String> {
    use image::{
        AnimationDecoder,
        codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder},
    };
    let cursor = || Cursor::new(source);
    let frames = if source.starts_with(b"GIF8") {
        let mut d = GifDecoder::new(cursor()).map_err(|_| "Invalid GIF.")?;
        d.set_limits(limits).map_err(|_| "GIF too large.")?;
        Some(d.into_frames())
    } else if source.starts_with(b"RIFF") {
        let mut d = WebPDecoder::new(cursor()).map_err(|_| "Invalid WebP.")?;
        d.set_limits(limits).map_err(|_| "WebP too large.")?;
        d.has_animation().then(|| d.into_frames())
    } else if source.starts_with(b"\x89PNG") {
        let d = PngDecoder::with_limits(cursor(), limits).map_err(|_| "Invalid PNG.")?;
        if d.is_apng().map_err(|_| "Invalid animation.")? {
            Some(d.apng().map_err(|_| "Invalid APNG.")?.into_frames())
        } else {
            None
        }
    } else {
        None
    };
    Ok(frames)
}
pub fn render(source: &Bytes, edits: &[Edit], keep: bool) -> Result<Output, String> {
    use image::codecs::gif::{GifEncoder, Repeat};
    let cursor = || Cursor::new(&source[..]);
    let mut decoder = image::ImageReader::new(cursor())
        .with_guessed_format()
        .map_err(|_| "Unknown format.")?
        .into_decoder()
        .map_err(|_| "Cannot read photo.")?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > 30_000_000 || w.max(h) > 10000 || w.min(h) == 0 {
        return Err("Resize this photo before editing.".into());
    }
    let frames = animation(source, image::Limits::default())?;
    if frames.is_some() && w as u64 * h as u64 > 12_000_000 {
        return Err("Animation exceeds the 12 megapixel preview limit.".into());
    }
    let animated = frames.is_some();
    let (data, width, height) = if keep && edits.is_empty() {
        use image::metadata::Orientation::*;
        let sideways = matches!(
            decoder.orientation(),
            Ok(Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
        );
        if sideways {
            (source.to_vec(), h, w)
        } else {
            (source.to_vec(), w, h)
        }
    } else if let Some(frames) = frames {
        let mut bytes = Vec::new();
        struct Limited<'a>(&'a mut Vec<u8>);
        impl std::io::Write for Limited<'_> {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                if self.0.len() + buf.len() > MAX_IMAGE_BYTES {
                    return Err(std::io::Error::other("GIF too large"));
                }
                self.0.extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut encoder = GifEncoder::new_with_speed(Limited(&mut bytes), 15);
        encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|_| "Cannot encode GIF.")?;
        let mut dims = None;
        for (i, frame) in frames.enumerate() {
            if i >= 500 || (i as u64 + 1) * w as u64 * h as u64 > 100_000_000 {
                return Err("Animation too large to edit. Keep the original.".into());
            }
            let f = frame.map_err(|_| "Invalid animation frame.")?;
            let delay = f.delay();
            let pixels = transform(f.into_buffer(), edits)?;
            dims = Some(pixels.dimensions());
            encoder
                .encode_frame(image::Frame::from_parts(pixels, 0, 0, delay))
                .map_err(|_| "Cannot write frame.")?;
        }
        drop(encoder);
        let (w, h) = dims.ok_or("No frames.")?;
        (bytes, w, h)
    } else {
        let orientation = decoder.orientation().map_err(|_| "Invalid orientation.")?;
        let mut image = DynamicImage::from_decoder(decoder).map_err(|_| "Cannot decode photo.")?;
        image.apply_orientation(orientation);
        let pixels = transform(image.into_rgba8(), edits)?;
        let (w, h) = pixels.dimensions();
        (
            encode(
                pixels,
                source.starts_with(b"\xff\xd8")
                    && !edits.iter().any(|e| {
                        matches!(
                            e,
                            Edit::Mark(Mark {
                                tool: Tool::Redact,
                                ..
                            })
                        )
                    }),
            )?,
            w,
            h,
        )
    };
    if data.len() > MAX_IMAGE_BYTES {
        return Err("Over 25 MiB. Resize before applying.".into());
    }
    Ok(Output {
        media: crate::compose::encoded(data)?,
        width,
        height,
        animated,
    })
}

#[cfg(test)]
mod tests;
