//! Keep the Windows decoder and audio clock on a worker thread. A native child
//! window can be obscured by Iced's swap chain, so composite the latest decoded
//! frame in the same Iced scene as the controls. Never queue frames behind UI work.
use iced::widget::image::Handle;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler, Uri},
    Graphics::DirectX::Direct3D11::IDirect3DSurface,
    Media::{Core::MediaSource, Playback::*},
    Win32::{
        Foundation::{E_FAIL, HMODULE},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{Common::*, IDXGISurface},
        },
        System::WinRT::{Direct3D11::CreateDirect3D11SurfaceFromDXGISurface, *},
    },
    core::{HSTRING, IInspectable, Interface, Result},
};

// Iced 0.14 defers texture uploads of 2 MiB or more. A moving video would
// replace such a handle before its upload completed. Each band shares the
// same backing bytes and can be displayed synchronously, even in a pop-out.
#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub bands: Vec<(u32, Handle)>,
}
impl Frame {
    fn new(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        let pixels = chat_service::Bytes::from(pixels);
        let stride = width as usize * 4;
        let rows = (2 * 1024 * 1024 - 1) / stride;
        let bands = (0..height as usize)
            .step_by(rows)
            .map(|start| {
                let end = (start + rows).min(height as usize);
                let h = (end - start) as u32;
                (
                    h,
                    Handle::from_rgba(width, h, pixels.slice(start * stride..end * stride)),
                )
            })
            .collect();
        Self {
            width,
            height,
            bands,
        }
    }
}
#[derive(Clone, Default)]
pub struct Status {
    pub frame: Option<Frame>,
    // The UI overwrites this single slot instead of queueing every drag event.
    preview: Option<Preview>,
    pub seeking: bool,
    pub playing: bool,
    pub ended: bool,
    pub opened: bool,
    pub muted: bool,
    pub elapsed: u64,
    pub length: u64,
    pub error: Option<String>,
}
#[derive(Clone, Copy)]
struct Preview {
    start: u64,
    end: u64,
    position: u64,
}
#[derive(Clone, Copy)]
pub enum Control {
    Toggle,
    Wake,
    Mute,
    Seek(u64),
    Range(u64, u64),
    Speed(u16),
}
pub struct Voice {
    pub peaks: Vec<u8>,
    pub duration: u64,
    pub speed: u16,
    pub menu: bool,
}
pub struct Player {
    pub voice: Option<Voice>,
    pub window: iced::window::Id,
    pub serial: u64,
    pub dragging: Option<u64>,
    pub file: Option<Arc<tempfile::TempPath>>,
    pub state: Arc<Mutex<Status>>,
    tx: Option<mpsc::Sender<Control>>,
}
impl Player {
    pub fn new(window: iced::window::Id, serial: u64) -> Self {
        Self {
            window,
            serial,
            dragging: None,
            voice: None,
            file: None,
            state: Default::default(),
            tx: None,
        }
    }
    pub fn send(&self, control: Control) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(control);
        }
    }
    pub fn scrub(&self, start: u64, end: u64, position: u64) {
        let mut state = self.state.lock().unwrap();
        let position = position.clamp(start, end);
        state.elapsed = position;
        state.playing = false;
        state.seeking = true;
        if state
            .preview
            .replace(Preview {
                start,
                end,
                position,
            })
            .is_none()
        {
            self.send(Control::Wake);
        }
    }
    pub fn start(&mut self, file: Arc<tempfile::TempPath>) {
        let (tx, rx) = mpsc::channel();
        self.tx = Some(tx);
        self.file = Some(file.clone());
        let state = self.state.clone();
        let voice = self.voice.as_ref().map(|v| v.duration);
        std::thread::spawn(move || {
            if let Err(e) = run(&file, rx, &state, voice) {
                state.lock().unwrap().error = Some(if voice.is_some() {
                    "Windows couldn’t play this voice note.".into()
                } else {
                    format!("Windows couldn’t play this video ({})", e.code())
                });
            }
        });
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}
struct Engine(MediaPlayer);
impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}

struct Surface {
    context: ID3D11DeviceContext,
    render: ID3D11Texture2D,
    staging: ID3D11Texture2D,
    target: IDirect3DSurface,
    width: u32,
    height: u32,
}
impl Surface {
    fn new(width: u32, height: u32) -> Result<Self> {
        // Bound the readback even for 4K clips, and preserve portrait aspect ratios.
        let scale = 1280. / width.max(height).max(1280) as f64;
        let width = ((width as f64 * scale).round() as u32).max(2) & !1;
        let height = ((height as f64 * scale).round() as u32).max(2) & !1;
        let mut device = None;
        let mut context = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.ok_or(E_FAIL)?;
            let context = context.ok_or(E_FAIL)?;
            let _ = context
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            let mut desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                ..Default::default()
            };
            let mut render = None;
            device.CreateTexture2D(&desc, None, Some(&mut render))?;
            let render = render.ok_or(E_FAIL)?;
            let target =
                CreateDirect3D11SurfaceFromDXGISurface(&render.cast::<IDXGISurface>()?)?.cast()?;
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut staging = None;
            device.CreateTexture2D(&desc, None, Some(&mut staging))?;
            Ok(Self {
                context,
                render,
                staging: staging.ok_or(E_FAIL)?,
                target,
                width,
                height,
            })
        }
    }
    fn copy(&self, player: &MediaPlayer) -> Result<Frame> {
        player.CopyFrameToVideoSurface(&self.target)?;
        let stride = self.width as usize * 4;
        let mut pixels = Vec::with_capacity(stride * self.height as usize);
        unsafe {
            self.context.CopyResource(&self.staging, &self.render);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            // RowPitch may include padding. Copy only the visible BGRA pixels
            // while the staging resource is mapped on its owning thread.
            for y in 0..self.height as usize {
                let src = map.pData.cast::<u8>().add(y * map.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(src, stride));
            }
            self.context.Unmap(&self.staging, 0);
        }
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Ok(Frame::new(self.width, self.height, pixels))
    }
}

fn run(
    file: &std::path::Path,
    rx: mpsc::Receiver<Control>,
    state: &Mutex<Status>,
    voice: Option<u64>,
) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let _apt = Apartment;
    let path = url::Url::from_file_path(file).map_err(|_| E_FAIL)?;
    let source = MediaSource::CreateFromUri(&Uri::CreateUri(&HSTRING::from(path.as_str()))?)?;
    let engine = Engine(MediaPlayer::new()?);
    let player = &engine.0;
    let session = player.PlaybackSession()?;
    let pending = Arc::new(AtomicBool::new(false));
    let frame = pending.clone();
    player.VideoFrameAvailable(&TypedEventHandler::<MediaPlayer, IInspectable>::new(
        move |_, _| {
            frame.store(true, Ordering::Release);
            Ok(())
        },
    ))?;
    let failed = Arc::new(AtomicBool::new(false));
    let failure = failed.clone();
    player.MediaFailed(
        &TypedEventHandler::<MediaPlayer, MediaPlayerFailedEventArgs>::new(move |_, _| {
            failure.store(true, Ordering::Release);
            Ok(())
        }),
    )?;
    let ended = Arc::new(AtomicBool::new(false));
    if voice.is_some() {
        let done = ended.clone();
        player.MediaEnded(&TypedEventHandler::<MediaPlayer, IInspectable>::new(
            move |_, _| {
                done.store(true, Ordering::Release);
                Ok(())
            },
        ))?;
    } else {
        player.SetIsVideoFrameServerEnabled(true)?;
    }
    player.SetSource(&source)?;
    player.Play()?;
    let mut range: Option<(u64, u64)> = None;
    let seek_done = Arc::new(AtomicBool::new(false));
    let completed = seek_done.clone();
    session.SeekCompleted(
        &TypedEventHandler::<MediaPlaybackSession, IInspectable>::new(move |_, _| {
            completed.store(true, Ordering::Release);
            Ok(())
        }),
    )?;
    let mut seeking: Option<Instant> = None;
    let mut still = None;
    let mut resume = false;
    let mut opened = false;
    let mut surface = None;
    let start = Instant::now();
    loop {
        if failed.load(Ordering::Acquire) || (!opened && start.elapsed() > Duration::from_secs(10))
        {
            return Err(E_FAIL.into());
        }
        let image = if pending.swap(false, Ordering::AcqRel) {
            let w = session.NaturalVideoWidth()?;
            let h = session.NaturalVideoHeight()?;
            if w > 0 && h > 0 {
                if surface.is_none() {
                    surface = Some(Surface::new(w, h)?);
                }
                Some(surface.as_ref().unwrap().copy(player)?)
            } else {
                None
            }
        } else {
            None
        };
        let playback = session.PlaybackState()?;
        let playing = playback == MediaPlaybackState::Playing;
        opened |= if voice.is_some() {
            playing || playback == MediaPlaybackState::Paused || ended.load(Ordering::Acquire)
        } else {
            surface.is_some()
        };
        let muted = player.IsMuted()?;
        let elapsed = session.Position()?.duration.max(0) as u64 / 10000;
        let native = session.NaturalDuration()?.duration.max(0) as u64 / 10000;
        let length = match voice {
            Some(fallback) if native == 0 || native > 86_400_000 => fallback,
            _ => native,
        };
        let finished = ended.load(Ordering::Acquire);
        // Keep at most one native seek in flight. Some codecs omit the event
        // on a no-op seek, so allow the next target through after a timeout.
        if seeking.is_some_and(|t| {
            seek_done.swap(false, Ordering::AcqRel) || t.elapsed() >= Duration::from_millis(180)
        }) {
            seeking = None;
        }
        let next = {
            let mut status = state.lock().unwrap();
            if image.is_some() {
                status.frame = image;
            }
            status.opened = opened;
            status.ended = finished;
            status.muted = muted;
            status.length = length;
            status.seeking = seeking.is_some() || status.preview.is_some();
            if status.preview.is_none() {
                status.playing = !finished && playing && still.is_none();
                status.elapsed = if finished {
                    length
                } else {
                    still.unwrap_or(elapsed)
                };
            }
            // Duration can arrive while Windows is still opening the source.
            // Wait for its first frame so autoplay cannot override a scrub.
            if seeking.is_none() && length > 0 && status.frame.is_some() {
                status.preview.take()
            } else {
                None
            }
        };
        if let Some(Preview {
            start,
            end,
            position,
        }) = next
        {
            range = Some((start, end));
            player.Pause()?;
            // The end point is exclusive. Preview the last included frame.
            let target = if position == end {
                end.saturating_sub(33).max(start)
            } else {
                position
            };
            still = Some(position);
            if elapsed.abs_diff(target) > 1 {
                seek_done.store(false, Ordering::Release);
                seeking = Some(Instant::now());
                session.SetPosition(TimeSpan {
                    duration: target.min(length) as i64 * 10000,
                })?;
            }
        } else if resume && seeking.is_none() && length > 0 {
            if let Some((start, end)) = range
                && !(start..end).contains(&still.unwrap_or(elapsed))
            {
                session.SetPosition(TimeSpan {
                    duration: start as i64 * 10000,
                })?;
            }
            player.Play()?;
            still = None;
            resume = false;
        } else if still.is_some() && playing {
            player.Pause()?;
        } else if let Some((_, end)) = range
            && playing
            && elapsed >= end
        {
            player.Pause()?;
            still = Some(end);
        }
        let delay = if seeking.is_some() || resume {
            8
        } else if playing {
            15
        } else {
            50
        };
        match rx.recv_timeout(Duration::from_millis(delay)) {
            Ok(Control::Wake) => {}
            Ok(Control::Range(start, end)) => range = Some((start, end)),
            Ok(Control::Speed(rate)) => session.SetPlaybackRate(f64::from(rate) / 100.)?,
            Ok(Control::Toggle) if ended.swap(false, Ordering::AcqRel) => {
                session.SetPosition(TimeSpan { duration: 0 })?;
                player.Play()?;
            }
            Ok(Control::Toggle) if playing && still.is_none() => player.Pause()?,
            Ok(Control::Toggle) if voice.is_some() => player.Play()?,
            Ok(Control::Toggle) => resume = true,
            Ok(Control::Mute) => player.SetIsMuted(!muted)?,
            Ok(Control::Seek(ms)) => {
                ended.store(false, Ordering::Release);
                session.SetPosition(TimeSpan {
                    duration: ms.min(length) as i64 * 10000,
                })?;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "Run scripts/make-video-fixture.ps1 first"]
fn plays_pauses_and_seeks() {
    let path = tempfile::Builder::new()
        .suffix(".mp4")
        .tempfile()
        .unwrap()
        .into_temp_path();
    std::fs::copy("target/color-sample.mp4", &path).expect("provide a six-second MP4 fixture");
    let mut player = Player::new(iced::window::Id::unique(), 1);
    let path = Arc::new(path);
    let released = Arc::downgrade(&path);
    player.start(path);
    let state = player.state.clone();
    let wait = |condition: &dyn Fn(&Status) -> bool| {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let s = state.lock().unwrap().clone();
            assert!(s.error.is_none(), "{:?}", s.error);
            if condition(&s) {
                break;
            }
            assert!(
                Instant::now() < until,
                "Unexpected playback state at {} ms",
                s.elapsed
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    fn color(s: &Status, channel: usize) -> bool {
        let Some(frame) = &s.frame else {
            return false;
        };
        frame.bands.iter().all(|(_, band)| {
            let Handle::Rgba {
                pixels,
                width,
                height,
                ..
            } = band
            else {
                return false;
            };
            let mid = (((height / 2) * width + width / 2) * 4) as usize;
            pixels.len() < 2 * 1024 * 1024
                && pixels[mid + channel] > 90
                && pixels[mid + (channel + 1) % 3] < 40
                && pixels[mid + (channel + 2) % 3] < 40
        })
    }
    // Scrubbing before the source opens must also cancel startup playback.
    player.scrub(0, 3500, 3500);
    wait(&|s| !s.seeking && !s.playing && s.elapsed == 3500 && color(s, 1));
    std::thread::sleep(Duration::from_millis(800));
    assert!(color(&state.lock().unwrap(), 1));
    player.scrub(0, 6000, 0);
    wait(&|s| !s.seeking && color(s, 2));
    player.send(Control::Toggle);
    wait(&|s| s.playing && s.length > 4000 && s.elapsed > 100 && color(s, 2));
    player.send(Control::Mute);
    player.send(Control::Toggle);
    wait(&|s| s.muted && !s.playing);
    player.send(Control::Seek(2500));
    wait(&|s| (2200..2800).contains(&s.elapsed) && color(s, 1));
    player.send(Control::Toggle);
    wait(&|s| s.playing && s.elapsed > 4100 && color(s, 0));
    // Rapidly drag both trim boundaries while playing. Only the last target
    // should survive, and a paused preview must not drift back to the start.
    for n in 1..=200 {
        player.scrub(n, 5800, n);
    }
    player.scrub(200, 3200, 3200);
    wait(&|s| !s.seeking && !s.playing && s.elapsed == 3200 && color(s, 1));
    player.send(Control::Toggle);
    wait(&|s| s.playing && s.elapsed < 1900 && color(s, 2));
    drop(player);
    wait(&|_| released.upgrade().is_none());
}
