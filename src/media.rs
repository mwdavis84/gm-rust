//! One bounded decode job and one playback clock per canonical resource.
//! Widgets borrow GPU handles from the pool, even across different windows.
use crate::app::Msg;
use ::image::{ImageDecoder, ImageFormat, ImageReader};
use chat_service::{Bytes, Service};
use iced::{
    ContentFit, Element, Event, Length, Rectangle, Renderer, Size, Task, Theme,
    advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer, widget::Tree},
    widget::image,
};
use std::{
    cell::RefCell,
    collections::HashMap,
    io::Cursor,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

const MIB: usize = 1024 * 1024;
const MAX_MEMORY: usize = 192 * MIB;
pub struct Frames {
    reduced_still: bool,
    frames: Vec<(u64, image::Handle)>,
    bytes: usize,
}
impl Frames {
    fn at(&self, elapsed: u64) -> (usize, u64) {
        let t = elapsed % self.frames.last().unwrap().0;
        let index = self.frames.partition_point(|(end, _)| *end <= t);
        (index, self.frames[index].0 - t)
    }
}
pub fn original_key(key: &str) -> String {
    if key.to_ascii_lowercase().contains(".gif") {
        key.to_string()
    } else {
        format!("original:{key}")
    }
}
fn pack_icon(img: ::image::DynamicImage, light: bool) -> ::image::DynamicImage {
    let (w, h) = (img.width(), img.height());
    if h < 2 || h * 2 < w * 3 {
        return img;
    }
    img.crop_imm(0, if light { h - h / 2 } else { 0 }, w, h / 2)
}
#[cfg(test)]
fn decode(data: Bytes, original: bool) -> Option<Arc<Frames>> {
    decode_part(data, original, None, true)
}
fn reserve_pixels(decoder: &mut impl ImageDecoder, mut limits: ::image::Limits) -> Option<()> {
    limits.reserve(decoder.total_bytes()).ok()?;
    decoder.set_limits(limits).ok()
}
pub(crate) fn image_limits() -> ::image::Limits {
    let mut limits = ::image::Limits::default();
    limits.max_alloc = Some(128 * 1024 * 1024);
    limits.max_image_width = Some(10000);
    limits.max_image_height = Some(10000);
    limits
}

pub(crate) fn still_image(mut input: ImageReader<Cursor<Bytes>>) -> Option<::image::DynamicImage> {
    let limits = image_limits();
    input.limits(limits.clone());
    let mut decoder = input.into_decoder().ok()?;
    reserve_pixels(&mut decoder, limits)?;
    let orientation = decoder
        .orientation()
        .unwrap_or(::image::metadata::Orientation::NoTransforms);
    let mut img = ::image::DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(orientation);
    Some(img)
}
fn decode_part(
    data: Bytes,
    original: bool,
    pack: Option<bool>,
    local: bool,
) -> Option<Arc<Frames>> {
    let input = ImageReader::new(Cursor::new(data.clone()))
        .with_guessed_format()
        .ok()?;
    let mut reduced_still = false;
    let mut frames = vec![];
    let mut bytes = 0;
    if pack.is_none()
        && (local || input.format() == Some(ImageFormat::Gif))
        && let Some(animation) = crate::photo::animation(&data, image_limits()).ok()?
    {
        let (w, h) = input.into_dimensions().ok()?;
        if w as u64 * h as u64 > 12_000_000 {
            return None;
        }
        let mut end = 0;
        let mut side = 640;
        let mut decoded: Vec<(u64, ::image::RgbaImage)> = vec![];
        let resize = |pixels: &::image::RgbaImage, side: u32| {
            let scale = side as f32 / w.max(h) as f32;
            ::image::imageops::resize(
                pixels,
                ((w as f32 * scale) as u32).max(1),
                ((h as f32 * scale) as u32).max(1),
                ::image::imageops::FilterType::Triangle,
            )
        };
        for frame in animation.take(500) {
            let frame = frame.ok()?;
            let (n, d) = frame.delay().numer_denom_ms();
            let ms = n / d.max(1);
            end += if ms < 11 { 100 } else { ms as u64 };
            let mut pixels = frame.into_buffer();
            if w.max(h) > side {
                pixels = resize(&pixels, side);
            }
            // Preserve timing and the entire loop by reducing resolution when
            // the decoded frames would otherwise exceed the per-GIF budget.
            if bytes + pixels.len() > 32 * MIB {
                side = (side.min(w.max(h)) / 2).max(1);
                bytes = 0;
                for (_, previous) in &mut decoded {
                    *previous = resize(previous, side);
                    bytes += previous.len();
                }
                pixels = resize(&pixels, side);
            }
            bytes += pixels.len();
            decoded.push((end, pixels));
        }
        frames.extend(decoded.into_iter().map(|(end, pixels)| {
            (
                end,
                image::Handle::from_rgba(pixels.width(), pixels.height(), pixels.into_raw()),
            )
        }));
    } else {
        let mut img = still_image(input)?;
        if let Some(light) = pack {
            img = pack_icon(img, light)
        }
        let pixels = if !original && img.width().max(img.height()) > 1200 {
            reduced_still = true;
            img.thumbnail(1200, 1200)
        } else {
            img
        }
        .into_rgba8();
        bytes = pixels.len();
        frames.push((
            1,
            image::Handle::from_rgba(pixels.width(), pixels.height(), pixels.into_raw()),
        ));
    }
    if frames.is_empty() {
        return None;
    }
    Some(Arc::new(Frames {
        frames,
        bytes,
        reduced_still,
    }))
}

struct Slot {
    frames: Option<Arc<Frames>>,
    pending: bool,
    started: Instant,
    due: Instant,
    used: Instant,
    index: usize,
}
#[derive(Default, Clone)]
pub struct Pool(Rc<RefCell<HashMap<String, Slot>>>);
impl Pool {
    // If the exact URL is already in the pool, reuse its frame clock and
    // GPU handles. Only a downscaled still needs another decode.
    pub fn viewer_key(&self, key: &str) -> String {
        if self.0.borrow().get(key).is_some_and(|slot| {
            slot.pending || slot.frames.as_ref().is_some_and(|f| !f.reduced_still)
        }) {
            key.to_owned()
        } else {
            original_key(key)
        }
    }
    pub fn load(epoch: u64, service: Service, key: String, data: Option<Bytes>) -> Task<Msg> {
        let original = key.starts_with("original:");
        let (url, pack) = if let Some(url) = key.strip_prefix("pack-light:") {
            (url, Some(true))
        } else if let Some(url) = key.strip_prefix("pack-dark:") {
            (url, Some(false))
        } else {
            (key.strip_prefix("original:").unwrap_or(&key), None)
        };
        let url = url.to_owned();
        Task::perform(
            async move {
                let local = data.is_some();
                let bytes = match data {
                    Some(b) => b,
                    None => service.image(&url).await.ok()?,
                };
                static DECODERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
                let _permit = DECODERS.acquire().await.ok()?;
                tokio::task::spawn_blocking(move || decode_part(bytes, original, pack, local))
                    .await
                    .ok()?
            },
            move |frames| Msg::Fetched(epoch, key.clone(), frames),
        )
    }
    pub fn finish(&self, key: &str, frames: Option<Arc<Frames>>) {
        let mut items = self.0.borrow_mut();
        if let Some(s) = items.get_mut(key) {
            s.pending = false;
            s.started = Instant::now();
            s.used = s.started;
            s.due = s.started;
            s.frames = frames;
        }
        let mut bytes = items
            .values()
            .filter_map(|s| s.frames.as_ref())
            .map(|f| f.bytes)
            .sum::<usize>();
        while items.len() > 512 || bytes > MAX_MEMORY {
            let Some(old) = items
                .iter()
                .filter(|(_, s)| !s.pending)
                .min_by_key(|(_, s)| s.used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(f) = items.remove(&old).unwrap().frames {
                bytes -= f.bytes
            }
        }
    }
    pub fn status(&self, key: &str) -> Option<&'static str> {
        let map = self.0.borrow();
        match map.get(key) {
            Some(slot) if slot.frames.is_some() => None,
            Some(slot) if !slot.pending => Some("Unable to load this image."),
            _ => Some("Loading original…"),
        }
    }
    pub fn faded(&self, key: String, size: f32, alpha: f32) -> Element<'static, Msg> {
        Element::new(Surface {
            pool: self.clone(),
            key,
            encoded: None,
            size: Size::new(size, size),
            round: false,
            alpha,
        })
    }
    pub fn view(
        &self,
        key: String,
        encoded: Option<Bytes>,
        w: f32,
        h: f32,
        round: bool,
    ) -> Element<'static, Msg> {
        Element::new(Surface {
            alpha: 1.,
            pool: self.clone(),
            key,
            encoded,
            size: Size::new(w, h),
            round,
        })
    }
}
struct Surface {
    alpha: f32,
    pool: Pool,
    key: String,
    encoded: Option<Bytes>,
    size: Size,
    round: bool,
}
impl Surface {
    fn request(&self, now: Instant, shell: &mut Shell<'_, Msg>) {
        let mut map = self.pool.0.borrow_mut();
        if let Some(s) = map.get_mut(&self.key) {
            s.used = now;
            if let Some(f) = &s.frames {
                if f.frames.len() > 1 {
                    if now >= s.due {
                        let (idx, wait) =
                            f.at(now.saturating_duration_since(s.started).as_millis() as u64);
                        s.index = idx;
                        s.due = now + Duration::from_millis(wait);
                    }
                    shell.request_redraw_at(s.due);
                }
                return;
            }
            if s.pending || now.saturating_duration_since(s.started) < Duration::from_secs(60) {
                return;
            }
        }
        if map.values().filter(|s| s.pending).count() >= 6 {
            shell.request_redraw_at(now + Duration::from_millis(65));
            return;
        }
        map.insert(
            self.key.clone(),
            Slot {
                frames: None,
                pending: true,
                started: now,
                due: now,
                used: now,
                index: 0,
            },
        );
        shell.publish(Msg::Fetch(self.key.clone(), self.encoded.clone()));
    }
}
impl Widget<Msg, Theme, Renderer> for Surface {
    fn size(&self) -> Size<Length> {
        Size::new(self.size.width.into(), self.size.height.into())
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(self.size.width, self.size.height, self.size))
    }
    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let Event::Window(iced::window::Event::RedrawRequested(now)) = event else {
            return;
        };
        if !layout.bounds().intersects(viewport) {
            return;
        }
        self.request(*now, shell);
    }
    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let items = self.pool.0.borrow();
        if let Some(slot) = items.get(&self.key)
            && let Some(f) = &slot.frames
        {
            image::draw(
                renderer,
                layout,
                &f.frames[slot.index].1,
                None,
                if self.round { self.size.width / 2. } else { 5. }.into(),
                if self.round {
                    ContentFit::Cover
                } else {
                    ContentFit::Contain
                },
                Default::default(),
                Default::default(),
                self.alpha,
                1.,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ::image::{Delay, Frame, RgbaImage, codecs::gif::GifEncoder};
    #[test]
    fn still_decode_reserves_output_before_allocating() {
        let mut decoder = ::image::codecs::png::PngDecoder::new(Cursor::new(include_bytes!(
            "../assets/branding/app-icon-128.png"
        )))
        .unwrap();
        let mut limits = ::image::Limits::default();
        limits.max_alloc = Some(1024);
        assert!(reserve_pixels(&mut decoder, limits).is_none());
    }
    #[test]
    fn pack_sprites_select_contrasting_half() {
        let sprite =
            ::image::DynamicImage::ImageLuma8(::image::GrayImage::from_fn(16, 32, |_, y| {
                ::image::Luma([if y < 16 { 0 } else { 255 }])
            }));
        for light in [true, false] {
            let icon = pack_icon(sprite.clone(), light).into_luma8();
            assert_eq!(icon.dimensions(), (16, 16));
            assert!(icon.iter().all(|&px| px == if light { 255 } else { 0 }));
        }
    }
    #[test]
    fn original_decodes_independently_of_thumbnail_limit() {
        let mut bytes = Cursor::new(Vec::new());
        RgbaImage::new(1600, 16)
            .write_to(&mut bytes, ImageFormat::Png)
            .unwrap();
        let raw = Bytes::from(bytes.into_inner());
        let small = decode(raw.clone(), false).unwrap();
        let full = decode(raw, true).unwrap();
        assert!(small.reduced_still && !full.reduced_still);
        assert_eq!(full.bytes, 1600 * 16 * 4);
        assert!(small.bytes < full.bytes);
    }
    #[test]
    fn duplicated_avatar_views_share_one_job_and_frame_clock() {
        let mut gif = vec![];
        {
            let mut encoder = GifEncoder::new(&mut gif);
            for ms in [60, 140] {
                encoder
                    .encode_frame(Frame::from_parts(
                        RgbaImage::new(3, 2),
                        0,
                        0,
                        Delay::from_numer_denom_ms(ms, 1),
                    ))
                    .unwrap();
            }
        }
        let frames = decode(gif.into(), false).unwrap();
        assert_eq!(frames.at(20), (0, 40));
        assert_eq!(frames.at(60), (1, 140));
        assert_eq!(frames.at(223), (0, 37));
        let pool = Pool::default();
        let display = |size| Surface {
            alpha: 1.,
            key: "a".into(),
            pool: pool.clone(),
            encoded: None,
            size: Size::new(size, size),
            round: true,
        };
        let mut events = vec![];
        let now = Instant::now();
        for i in 0..50 {
            display(i as f32 + 20.).request(now, &mut Shell::new(&mut events));
        }
        assert_eq!(events.len(), 1);
        pool.finish("a", Some(frames.clone()));
        assert_eq!(pool.viewer_key("a"), "a");
        let start = pool.0.borrow()["a"].started;
        for _ in 0..50 {
            display(32.).request(
                start + Duration::from_millis(80),
                &mut Shell::new(&mut events),
            );
        }
        assert_eq!(events.len(), 1);
        let map = pool.0.borrow();
        let slot = &map["a"];
        assert_eq!(slot.index, 1);
        assert!(Arc::ptr_eq(&frames, slot.frames.as_ref().unwrap()));
    }
}
