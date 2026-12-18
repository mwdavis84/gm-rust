//! Per-device UI preferences. No account data or credentials.
use iced::{Point, Size, window};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub dark: Option<bool>,
    pub appearance: crate::app::appearance::Options,
    size: Option<[f32; 2]>,
    position: Option<[f32; 2]>,
    maximized: bool,
    scale: Option<f32>,
}

pub(crate) fn path() -> Option<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        env("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|p| p.join("Library/Application Support"))
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|p| p.join(".config")))
    }?;
    Some(base.join(crate::branding::NAME).join("preferences.json"))
}

fn valid_size([w, h]: [f32; 2]) -> bool {
    (370.0..=32768.).contains(&w) && (480.0..=32768.).contains(&h)
}

fn valid_position([x, y]: [f32; 2]) -> bool {
    x.abs() < 32000. && y.abs() < 32000.
}

fn reachable([x, y]: [f32; 2], scale: f32) -> bool {
    if !valid_position([x, y]) {
        return false;
    }
    #[cfg(windows)]
    {
        use windows::Win32::{
            Foundation::POINT,
            Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint},
        };
        // Keep a usable piece of the title bar on a connected monitor.
        let anchor = POINT {
            x: ((x + 96.) * scale).round() as i32,
            y: ((y + 22.) * scale).round() as i32,
        };
        !unsafe { MonitorFromPoint(anchor, MONITOR_DEFAULTTONULL) }.is_invalid()
    }
    #[cfg(not(windows))]
    {
        let _ = scale;
        true
    }
}

impl Preferences {
    pub fn load(settings: &mut window::Settings) -> Option<Self> {
        if cfg!(test)
            || std::env::args().any(|a| {
                matches!(
                    a.as_str(),
                    "--preview" | "--bench-ui" | "--narrow" | "--wide" | "--compact" | "--light"
                )
            })
        {
            return None;
        }
        let mut prefs = Self::read(&path()?);
        if let Some([w, h]) = prefs.size.filter(|s| valid_size(*s)) {
            settings.size = Size::new(w, h);
        }
        if let Some(pos) = prefs.position {
            if reachable(pos, prefs.scale.unwrap_or(1.)) {
                settings.position = window::Position::Specific(Point::new(pos[0], pos[1]));
            } else {
                prefs.position = None;
            }
        }
        settings.maximized = prefs.maximized;
        Some(prefs)
    }

    fn read(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn record(
        &mut self,
        size: Option<Size>,
        point: Option<Point>,
        maximized: bool,
        scale: Option<f32>,
    ) {
        if size.is_some_and(|s| s.width <= 0. || s.height <= 0.)
            || point.is_some_and(|p| !valid_position([p.x, p.y]))
        {
            return;
        }
        self.maximized = maximized;
        if maximized {
            return;
        }
        if let Some(s) = size
            && valid_size([s.width, s.height])
        {
            self.size = Some([s.width, s.height]);
        }
        if let Some(p) = point {
            self.position = Some([p.x, p.y]);
            self.scale = scale;
        }
    }

    pub fn save(&self) {
        if let Some(file) = path()
            && let Err(e) = self.write(&file)
        {
            eprintln!("Could not save preferences: {e}");
        }
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        write_json(path, self)
    }
}

pub(crate) fn write_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let parent = path.parent().unwrap();
    fs::create_dir_all(parent)?;
    let file = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(file.as_file(), value)?;
    file.persist(path)?;
    Ok(())
}

#[test]
fn preferences_preserve_normal_bounds_and_recover_from_invalid_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preferences.json");
    fs::write(&path, b"invalid").unwrap();
    let mut p = Preferences::read(&path);
    assert_eq!(p, Preferences::default());
    p.dark = Some(false);
    p.record(
        Some(Size::new(828., 640.)),
        Some(Point::new(-900., 40.)),
        false,
        Some(1.5),
    );
    p.record(
        Some(Size::new(1920., 1080.)),
        Some(Point::ORIGIN),
        true,
        None,
    );
    p.record(
        Some(Size::ZERO),
        Some(Point::new(-32000., -32000.)),
        false,
        None,
    );
    assert_eq!(p.position, Some([-900., 40.]));
    assert_eq!(p.size, Some([828., 640.]));
    assert!(p.maximized);
    p.write(&path).unwrap();
    assert_eq!(Preferences::read(&path), p);
}
