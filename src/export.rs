//! Portable exports from a staged MP4. Only the worker touches the encoder or files.
use chat_service::{MAX_IMAGE_BYTES, MAX_VIDEO_BYTES, Media};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Original,
    Gif,
    Mp4,
    Still,
}
#[derive(Clone, Copy)]
pub struct Options {
    pub format: Format,
    pub edge: u32,
    pub fps: u32,
    pub turns: u8,
    pub square: bool,
    pub muted: bool,
    pub speed: u32,
    pub high: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            format: Format::Original,
            edge: 480,
            fps: 10,
            turns: 0,
            square: false,
            muted: false,
            speed: 100,
            high: false,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Format,
    Edge,
    Rate,
    Speed,
    Rotation,
}
#[derive(Clone)]
pub struct Cut {
    pub menu: Option<Field>,
    pub path: Arc<tempfile::TempPath>,
    pub size: u64,
    pub duration: u64,
    pub width: u32,
    pub height: u32,
    pub start: u64,
    pub end: u64,
    pub compress: bool,
    pub options: Options,
    pub encoder: Option<PathBuf>,
    pub poster_ms: u64,
    pub cancelled: Arc<AtomicBool>,
}
pub fn encoder() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("CRABME_FFMPEG") {
        let path = PathBuf::from(path);
        return (path.is_absolute() && path.is_file()).then_some(path);
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| {
            dir.join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            })
        })
        .find(|p| p.is_file())
}
fn input(exe: &Path, path: &Path, ms: u64, len: u64) -> Command {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .args([
            "-hide_banner",
            "-nostdin",
            "-y",
            "-protocol_whitelist",
            "file",
            "-f",
            "mov",
            "-ss",
            &seconds(ms),
            "-t",
            &seconds(len),
            "-i",
        ])
        .arg(path);
    cmd
}
fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1000, ms % 1000)
}
fn temp(ext: &str) -> Result<tempfile::TempPath, String> {
    tempfile::Builder::new()
        .suffix(ext)
        .tempfile()
        .map(|f| f.into_temp_path())
        .map_err(|_| "Cannot create temporary media.".into())
}
impl Cut {
    pub fn changed(&self) -> bool {
        self.start != 0 || self.end != self.duration
    }
    pub fn oversized(&self) -> bool {
        self.size > MAX_VIDEO_BYTES as u64
    }
    pub fn dimensions(&self) -> (u32, u32) {
        let o = self.options;
        let (mut w, mut h) = (self.width, self.height);
        if o.square {
            w = w.min(h);
            h = w;
        }
        if o.turns % 2 == 1 {
            std::mem::swap(&mut w, &mut h);
        }
        let edge = w.max(h).max(1);
        let scale = |n: u32| {
            ((u64::from(n) * u64::from(o.edge.min(edge)) / u64::from(edge)) as u32 & !1).max(2)
        };
        (scale(w), scale(h))
    }
    pub fn poster_time(&self) -> u64 {
        // Leave enough input after the seek for the decoder to reach a picture.
        self.poster_ms
            .clamp(self.start, self.end.saturating_sub(100).max(self.start))
    }
    pub fn frames(&self) -> u64 {
        let o = self.options;
        (self
            .end
            .saturating_sub(self.start)
            .saturating_mul(o.fps as u64))
        .div_ceil(10 * o.speed as u64)
    }
    pub fn stop(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn stopped(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
    pub fn finish(&self) -> Result<Media, String> {
        if self.start >= self.end || self.end > self.duration {
            return Err("Select a valid time range.".into());
        }
        if self.options.format == Format::Original {
            #[cfg(windows)]
            return self.native();
            #[cfg(not(windows))]
            return crate::compose::attachment(self.path.to_path_buf());
        }
        let o = self.options;
        let exe = self.encoder.as_ref().ok_or("Install FFmpeg to export.")?;
        let gif = o.format == Format::Gif;
        let still = o.format == Format::Still;
        if gif && !(2..=500).contains(&self.frames()) {
            return Err("Select 2 to 500 GIF frames. Adjust the range or frame rate.".into());
        }
        let out = temp(if gif {
            ".gif"
        } else if still {
            ".jpg"
        } else {
            ".mp4"
        })?;
        let start = if still {
            self.poster_time()
        } else {
            self.start
        };
        let mut cmd = input(exe, &self.path, start, self.end - start);
        cmd.args([
            "-loglevel",
            "error",
            "-map",
            "0:v:0",
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
        ]);
        // FFmpeg autorotates before filtering. Fit the displayed frame, including phone videos.
        let edge = self.options.edge;
        let mut filters = vec![format!("setpts=(PTS-STARTPTS)*100/{}", o.speed)];
        if gif {
            filters.push(format!("fps={}:round=up", o.fps));
        }
        if o.square {
            filters.push("crop=min(iw\\,ih):min(iw\\,ih)".into());
        }
        for _ in 0..o.turns {
            filters.push("transpose=clock".into());
        }
        let factor = format!("min(1,{edge}/max(iw,ih))");
        filters.push(format!("scale='max(2,trunc(iw*{factor}/2)*2)':'max(2,trunc(ih*{factor}/2)*2)':flags=lanczos,setsar=1"));
        if gif {
            filters.push("split[a][b];[a]palettegen=stats_mode=single[p];[b][p]paletteuse=new=1:dither=bayer".into());
            cmd.args(["-an", "-loop", "0", "-frames:v", &self.frames().to_string()]);
        } else if still {
            cmd.args(["-an", "-frames:v", "1", "-q:v", "2", "-update", "1"]);
        } else {
            if o.muted {
                cmd.arg("-an");
            } else {
                cmd.args([
                    "-map",
                    "0:a:0?",
                    "-af",
                    &format!("atempo={}", o.speed as f32 / 100.),
                    "-c:a",
                    "aac",
                ]);
            }
            cmd.args([
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-preset",
                "veryfast",
                "-crf",
                if o.high { "18" } else { "26" },
                "-fps_mode",
                "vfr",
                "-movflags",
                "+faststart",
            ]);
        }
        cmd.args(["-vf", &filters.join(",")]).arg(&out);
        let limit = if gif || still {
            MAX_IMAGE_BYTES
        } else {
            MAX_VIDEO_BYTES
        } as u64;
        if self.stopped() {
            return Err("Export cancelled.".into());
        }
        let mut child = cmd.spawn().map_err(|_| "Could not start FFmpeg.")?;
        loop {
            let too_big = out.metadata().is_ok_and(|m| m.len() > limit);
            if self.stopped() || too_big {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if too_big {
                    "Export too large. Reduce size or duration."
                } else {
                    "Export cancelled."
                }
                .into());
            }
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(None) => std::thread::sleep(Duration::from_millis(40)),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Encoder unavailable.".into());
                }
                _ => return Err("Export failed. Check FFmpeg codecs and free disk space.".into()),
            }
        }
        if self.stopped() {
            return Err("Export cancelled.".into());
        }
        let media = crate::compose::attachment(out.to_path_buf())?;
        if gif {
            let Media::Encoded(_, bytes) = &media else {
                return Err("Invalid GIF.".into());
            };
            use image::AnimationDecoder;
            let frames = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes))
                .map_err(|_| "Invalid GIF.")?
                .into_frames();
            let mut count = 0u64;
            for frame in frames {
                if self.stopped() {
                    return Err("Export cancelled.".into());
                }
                frame.map_err(|_| "Incomplete GIF.")?;
                count += 1;
            }
            if count < 2 || count.abs_diff(self.frames()) > 1 {
                return Err("Incomplete animation. Adjust the trim range.".into());
            }
        }
        Ok(media)
    }
}

#[cfg(any(not(windows), test))]
impl Cut {
    pub fn portable(source: &Path, exe: PathBuf) -> Result<Self, String> {
        let path = temp(".mp4")?;
        let size = std::fs::copy(source, &path).map_err(|_| "Could not stage the MP4.")?;
        let output = input(&exe, &path, 0, 1000)
            .stderr(Stdio::piped())
            .output()
            .map_err(|_| "Cannot inspect video.")?;
        let report = String::from_utf8_lossy(&output.stderr);
        let (duration, width, height) =
            probe(&report).ok_or("Cannot determine MP4 dimensions or duration.")?;
        Ok(Self {
            path: Arc::new(path),
            duration,
            width,
            height,
            size,
            start: 0,
            end: duration,
            compress: false,
            options: Options::default(),
            encoder: Some(exe),
            poster_ms: 0,
            cancelled: Default::default(),
            menu: None,
        })
    }
}
#[cfg(any(not(windows), test))]
fn probe(report: &str) -> Option<(u64, u32, u32)> {
    let mut clock = report
        .split_once("Duration: ")?
        .1
        .split_once(',')?
        .0
        .split(':');
    let total = clock.next()?.parse::<u32>().ok()? as f64 * 3600.
        + clock.next()?.parse::<u32>().ok()? as f64 * 60.
        + clock.next()?.parse::<f64>().ok()?;
    let duration = (total * 1000.).round() as u64;
    let (w, h) = report
        .lines()
        .find(|s| s.contains("Video:"))?
        .split_whitespace()
        .find_map(|s| {
            let (w, h) = s.trim_end_matches(',').split_once('x')?;
            Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
        })?;
    let rotation = report
        .lines()
        .find_map(|s| {
            s.split_once("rotation of ")?
                .1
                .split_whitespace()
                .next()?
                .parse::<f32>()
                .ok()
        })
        .unwrap_or(0.);
    let (w, h) = if (rotation / 90.).round() as i32 % 2 != 0 {
        (h, w)
    } else {
        (w, h)
    };
    (duration > 0 && w > 0 && h > 0).then_some((duration, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::AnimationDecoder;
    #[test]
    fn timing_crop_and_limits() {
        let mut c = Cut {
            path: Arc::new(temp(".mp4").unwrap()),
            size: 1,
            width: 1280,
            height: 720,
            duration: 60000,
            start: 1000,
            end: 3500,
            compress: false,
            options: Options {
                format: Format::Gif,
                ..Default::default()
            },
            encoder: Some(PathBuf::new()),
            poster_ms: 0,
            cancelled: Default::default(),
            menu: None,
        };
        assert_eq!(
            probe(
                "Duration: 00:00:06.03, start: 0\nVideo: h264, 1280x720 [SAR 1:1]\n displaymatrix: rotation of -90.00 degrees"
            ),
            Some((6030, 720, 1280))
        );
        assert_eq!(c.frames(), 25);
        assert_eq!(c.dimensions(), (480, 270));
        c.options.turns = 1;
        c.options.speed = 200;
        assert_eq!(c.frames(), 13);
        assert_eq!(c.dimensions(), (270, 480));
        c.options.square = true;
        assert_eq!(c.dimensions(), (480, 480));
        c.options.speed = 50;
        c.end = c.duration;
        assert!(c.finish().err().unwrap().contains("500"));
        c.end = 3000;
        c.stop();
        assert!(c.finish().err().unwrap().contains("cancelled"));
        assert_eq!(
            probe("Duration: 00:00:06.03, start: 0\nVideo: h264, 1280x720 [SAR 1:1]"),
            Some((6030, 1280, 720))
        );
    }
    #[test]
    #[ignore = "Requires FFmpeg and scripts/make-video-fixture.ps1"]
    fn synthetic_exports() {
        let path = Path::new("target/color-sample.mp4");
        let original = std::fs::read(path).unwrap();
        let mut c = Cut::portable(path, encoder().unwrap()).unwrap();
        c.start = 1000;
        c.end = 3500;
        c.options.format = Format::Gif;
        let Media::Encoded(_, data) = c.finish().unwrap() else {
            panic!()
        };
        assert!(data.len() < MAX_IMAGE_BYTES);
        std::fs::write("target/54-result.gif", &data).unwrap();
        let decoded = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&data))
            .unwrap()
            .into_frames()
            .collect_frames()
            .unwrap();
        assert_eq!(decoded.len(), 25);
        for (i, f) in decoded.iter().enumerate() {
            assert_eq!(f.buffer().dimensions(), (480, 270));
            assert_eq!(f.delay().numer_denom_ms(), (100, 1));
            let px = f.buffer().get_pixel(120, 120);
            if i < 9 {
                assert!(px[2] > 180);
            } else if i > 11 {
                assert!(px[1] > 90);
            }
        }
        c.options.format = Format::Still;
        c.poster_ms = c.end - 1;
        c.options.square = true;
        let Media::Encoded(_, data) = c.finish().unwrap() else {
            panic!()
        };
        let poster = image::load_from_memory(&data).unwrap().into_rgb8();
        assert_eq!(poster.dimensions(), (480, 480));
        assert!(poster.get_pixel(120, 120)[1] > 90);
        c.options = Options {
            format: Format::Mp4,
            muted: true,
            turns: 1,
            speed: 200,
            high: true,
            ..Default::default()
        };
        let Media::Clip(bytes, _) = c.finish().unwrap() else {
            panic!()
        };
        let out = temp(".mp4").unwrap();
        std::fs::write(&out, bytes).unwrap();
        let movie = Cut::portable(&out, encoder().unwrap()).unwrap();
        assert_eq!((movie.width, movie.height), (270, 480));
        assert!(movie.duration.abs_diff(1250) < 150);
        assert_eq!(original, std::fs::read(path).unwrap());
    }
}
