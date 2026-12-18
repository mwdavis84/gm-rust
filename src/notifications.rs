//! The application decides when a conversation is read. One worker serializes
//! native calls so a slow delivery cannot finish after its dismissal.
use crate::branding;
use chat_service::Bytes;
use std::{
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
};
use tokio::sync::oneshot;

// Keep raw account, chat and message identifiers out of notification metadata.
// Windows accepts a 16-character group and tag.
pub fn key(value: impl Hash) -> String {
    let mut hash = std::hash::DefaultHasher::new();
    value.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

#[derive(Clone)]
pub struct Notice {
    pub silent: bool,
    pub show_avatar: bool,
    pub group: String,
    #[cfg(windows)]
    pub tag: String,
    pub title: String,
    pub preview: String,
    pub photo: Option<Bytes>,
}
pub trait Notifier: Send {
    fn sign_out(&mut self) -> Result<(), String>;
    fn show(&mut self, notice: Notice) -> Result<(), String>;
    fn clear(&mut self, groups: &[String]) -> Result<(), String>;
}
pub use platform::Native;

pub enum Request {
    Show(Notice),
    SignOut,
    Clear(Vec<String>),
}
type Completion = oneshot::Sender<Result<(), String>>;
pub struct Queue {
    tx: mpsc::Sender<(u64, Request, Completion)>,
    generation: Arc<AtomicU64>,
}
impl Queue {
    pub fn new(mut native: impl Notifier + 'static) -> Self {
        let (tx, rx) = mpsc::channel::<(u64, Request, Completion)>();
        let generation = Arc::new(AtomicU64::new(0));
        let current = generation.clone();
        std::thread::spawn(move || {
            for (serial, request, done) in rx {
                let result = match request {
                    Request::SignOut => native.sign_out(),
                    Request::Show(_) if serial != current.load(Ordering::Acquire) => Ok(()),
                    Request::Show(notice) => native.show(notice),
                    Request::Clear(groups) => native.clear(&groups),
                };
                let _ = done.send(result);
            }
        });
        Self { tx, generation }
    }
    pub fn submit(&self, request: Request) -> impl Future<Output = Result<(), String>> + use<> {
        let (done, received) = oneshot::channel();
        // Invalidate queued previews immediately, even behind a blocked native call.
        if matches!(request, Request::SignOut) {
            self.generation.fetch_add(1, Ordering::AcqRel);
        }
        let _ = self
            .tx
            .send((self.generation.load(Ordering::Acquire), request, done));
        async move {
            received
                .await
                .unwrap_or_else(|_| Err("Notification worker stopped".into()))
        }
    }
}

#[tokio::test]
async fn sign_out_skips_queued_previews_behind_a_blocked_delivery() {
    struct Slow {
        started: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
        calls: Arc<AtomicU64>,
    }
    impl Notifier for Slow {
        fn show(&mut self, _: Notice) -> Result<(), String> {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                self.started.send(()).unwrap();
                self.release
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
            }
            Ok(())
        }
        fn sign_out(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn clear(&mut self, _: &[String]) -> Result<(), String> {
            Ok(())
        }
    }
    let calls = Arc::new(AtomicU64::new(0));
    let (started, waiting) = mpsc::channel();
    let (resume, release) = mpsc::channel();
    let queue = Queue::new(Slow {
        started,
        release,
        calls: calls.clone(),
    });
    let show = || {
        queue.submit(Request::Show(Notice {
            group: "fixture".into(),
            #[cfg(windows)]
            tag: "test".into(),
            title: "Test".into(),
            preview: "Example".into(),
            silent: true,
            show_avatar: false,
            photo: None,
        }))
    };
    let first = show();
    waiting
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let stale = show();
    let cleanup = queue.submit(Request::SignOut);
    resume.send(()).unwrap();
    first.await.unwrap();
    stale.await.unwrap();
    cleanup.await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    show().await.unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

pub fn snippet(text: &str) -> String {
    let display = crate::compose::Display::new(text);
    let words = display
        .shown
        .replace('\u{2003}', "◆")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if words.chars().count() > 118 {
        format!("{}…", words.chars().take(117).collect::<String>())
    } else {
        words
    }
}

fn avatar_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(branding::NAME)
        .join("notifications")
}
fn clear_thumbnails(root: &Path) -> Result<(), String> {
    let files = match std::fs::read_dir(root) {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("Could not open notification thumbnails".into()),
    };
    let mut result = Ok(());
    for file in files {
        let Ok(file) = file else {
            result = Err("Could not read notification thumbnails".into());
            continue;
        };
        let path = file.path();
        if path.extension().is_some_and(|s| s == "png")
            && path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            && std::fs::remove_file(path).is_err()
        {
            result = Err("Could not remove a notification thumbnail".into());
        }
    }
    result
}
#[test]
fn thumbnail_cleanup_only_removes_generated_images() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "1234567890abcdef.png",
        "unrelated.png",
        "1234567890abcdef.txt",
    ] {
        std::fs::write(dir.path().join(name), b"fixture").unwrap();
    }
    clear_thumbnails(dir.path()).unwrap();
    assert!(!dir.path().join("1234567890abcdef.png").exists());
    assert!(dir.path().join("unrelated.png").exists());
    assert!(dir.path().join("1234567890abcdef.txt").exists());
}
fn avatar(n: &Notice) -> Option<PathBuf> {
    if !n.show_avatar {
        return None;
    }
    let root = avatar_dir();
    std::fs::create_dir_all(&root).ok()?;
    let mut key = std::hash::DefaultHasher::new();
    if let Some(data) = &n.photo {
        data.hash(&mut key)
    } else {
        n.title.hash(&mut key)
    }
    let hash = key.finish();
    let path = root.join(format!("{hash:016x}.png"));
    if path.exists() {
        return Some(path);
    }
    let image = n
        .photo
        .as_ref()
        .and_then(|bytes| {
            let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                .with_guessed_format()
                .ok()?;
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(40 * 1024 * 1024);
            limits.max_image_width = Some(4096);
            limits.max_image_height = Some(4096);
            reader.limits(limits);
            Some(
                reader
                    .decode()
                    .ok()?
                    .resize_to_fill(96, 96, image::imageops::FilterType::Triangle)
                    .into_rgba8(),
            )
        })
        .unwrap_or_else(|| {
            image::RgbaImage::from_fn(96, 96, |x, y| {
                let dx = x as i32 - 48;
                let y = y as i32;
                if dx * dx + (y - 34).pow(2) < 16 * 16
                    || (y > 54 && dx * dx + (y - 89).pow(2) < 33 * 33)
                {
                    image::Rgba([255, 255, 255, 255])
                } else {
                    image::Rgba([30, 100 + (hash % 70) as u8, 178, 255])
                }
            })
        });
    image.save(&path).ok()?;
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            let file = entry.path();
            if file.extension().is_some_and(|ext| ext == "png")
                && entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() > 86400 * 7))
            {
                let _ = std::fs::remove_file(file);
            }
        }
    }
    Some(path)
}

#[cfg(windows)]
mod platform {
    use super::*;
    use branding::APP_ID as APP;
    use windows::{
        Data::Xml::Dom::XmlDocument,
        UI::Notifications::{
            NotificationSetting, ToastNotification, ToastNotificationManager as Manager,
        },
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        core::HSTRING,
    };
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    fn escape(s: &str) -> String {
        s.chars()
            .filter(|c| !c.is_control())
            .collect::<String>()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    }
    fn template(n: &Notice, path: Option<&Path>) -> String {
        let logo = path
            .and_then(|p| url::Url::from_file_path(p).ok())
            .map(|u| {
                format!(
                    r#"<image placement="appLogoOverride" hint-crop="circle" src="{}"/>"#,
                    escape(u.as_str())
                )
            })
            .unwrap_or_default();
        let sound = if n.silent {
            r#"<audio silent="true"/>"#
        } else {
            ""
        };
        format!(
            r#"<toast>{sound}<visual><binding template="ToastGeneric">{logo}<text hint-style="base" hint-maxLines="1">{}</text><text hint-maxLines="2">{}</text></binding></visual></toast>"#,
            escape(&n.title),
            escape(&n.preview)
        )
    }

    struct Apartment;
    impl Apartment {
        fn enter() -> windows::core::Result<Self> {
            // Native notifications run on a blocking worker with a paired WinRT lifetime.
            unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
            Ok(Self)
        }
    }
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { RoUninitialize() }
        }
    }

    fn deliver(n: &Notice, path: Option<&Path>) -> Result<(), String> {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(format!(r"Software\Classes\AppUserModelId\{APP}"))
            .map_err(|_| "Could not register notifications")?
            .0;
        key.set_value("DisplayName", &branding::NAME)
            .map_err(|_| "Could not name notification sender")?;
        if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
            let icon = PathBuf::from(dir).join(branding::NAME).join("app-icon.png");
            if icon.is_file()
                || std::fs::write(&icon, include_bytes!("../assets/branding/app-icon-128.png"))
                    .is_ok()
            {
                let _ = key.set_value("IconUri", &icon.as_os_str());
            }
        }
        let app = HSTRING::from(APP);
        let notifier =
            Manager::CreateToastNotifierWithId(&app).map_err(|e| format!("Create {e}"))?;
        if let Ok(setting) = notifier.Setting()
            && setting != NotificationSetting::Enabled
        {
            return Err(format!(
                "Windows notifications are disabled for {}",
                branding::NAME
            ));
        }
        let doc = XmlDocument::new().map_err(|e| e.to_string())?;
        doc.LoadXml(&HSTRING::from(template(n, path)))
            .map_err(|e| e.to_string())?;
        let toast = ToastNotification::CreateToastNotification(&doc).map_err(|e| e.to_string())?;
        toast
            .SetTag(&n.tag.as_str().into())
            .map_err(|e| e.to_string())?;
        toast
            .SetGroup(&n.group.as_str().into())
            .map_err(|e| e.to_string())?;
        notifier.Show(&toast).map_err(|e| format!("Show {e}"))
    }
    #[derive(Default)]
    pub struct Native {}
    impl Notifier for Native {
        fn sign_out(&mut self) -> Result<(), String> {
            let thumbnails = clear_thumbnails(&avatar_dir());
            let _apt = Apartment::enter().map_err(|e| e.to_string())?;
            Manager::History()
                .and_then(|h| h.ClearWithId(&HSTRING::from(APP)))
                .map_err(|e| e.to_string())?;
            thumbnails
        }
        fn show(&mut self, n: Notice) -> Result<(), String> {
            let _apt = Apartment::enter().map_err(|e| e.to_string())?;
            deliver(&n, avatar(&n).as_deref())
        }
        fn clear(&mut self, groups: &[String]) -> Result<(), String> {
            let _apt = Apartment::enter().map_err(|e| e.to_string())?;
            let history = Manager::History().map_err(|e| e.to_string())?;
            let app = HSTRING::from(APP);
            for group in groups {
                history
                    .RemoveGroupWithId(&group.as_str().into(), &app)
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        }
    }
    #[test]
    fn escapes_chat_text_and_limits_the_preview() {
        let xml = template(
            &Notice {
                silent: true,
                show_avatar: false,
                group: key("test"),
                tag: key("example"),
                title: "A & B".into(),
                preview: "<img/>".into(),
                photo: None,
            },
            None,
        );
        assert!(
            xml.contains(r#"<audio silent="true"/>"#)
                && xml.contains("A &amp; B")
                && xml.contains("&lt;img/&gt;")
                && xml.contains("hint-maxLines=\"2\"")
        );
    }
    #[test]
    #[ignore = "Displays three synthetic Windows notifications and verifies selective dismissal"]
    fn windows_toast_roundtrip() {
        let _apt = Apartment::enter().unwrap();
        let mut native = Native::default();
        let group = key(("test", std::process::id()));
        let other = key(("other", std::process::id()));
        let n = Notice {
            silent: false,
            show_avatar: true,
            group: group.clone(),
            tag: key("first"),
            title: "Blue Ridge Crew".into(),
            preview: "Maya: This is a local notification test.".into(),
            photo: None,
        };
        let app = HSTRING::from(APP);
        let history = Manager::History().unwrap();
        let wait_for = |expected: (usize, usize)| {
            for _ in 0..40 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                let list = history.GetHistoryWithId(&app).unwrap();
                let mut found = (0, 0);
                for i in 0..list.Size().unwrap() {
                    let toast = list.GetAt(i).unwrap();
                    let name = toast.Group().unwrap().to_string_lossy();
                    if name == group {
                        found.0 += 1;
                        let xml = toast.Content().unwrap().GetXml().unwrap().to_string_lossy();
                        assert!(
                            xml.contains(&n.title)
                                && xml.contains(&n.preview)
                                && xml.contains("appLogoOverride")
                        );
                    } else if name == other {
                        found.1 += 1;
                    }
                }
                if found == expected {
                    return true;
                }
            }
            false
        };
        native.show(n.clone()).unwrap();
        native
            .show(Notice {
                tag: key("second"),
                ..n.clone()
            })
            .unwrap();
        native
            .show(Notice {
                group: other.clone(),
                ..n.clone()
            })
            .unwrap();
        let delivered = wait_for((2, 1));
        native.clear(std::slice::from_ref(&group)).unwrap();
        let isolated = wait_for((0, 1));
        native.clear(std::slice::from_ref(&other)).unwrap();
        assert!(delivered && isolated && wait_for((0, 0)));
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod platform {
    use super::*;
    #[derive(Default)]
    pub struct Native {
        handles: std::collections::HashMap<String, Vec<notify_rust::NotificationHandle>>,
        #[cfg(target_os = "macos")]
        authorized: bool,
    }
    impl Notifier for Native {
        fn sign_out(&mut self) -> Result<(), String> {
            for handles in self.handles.drain().map(|(_, v)| v) {
                for handle in handles {
                    handle.close();
                }
            }
            clear_thumbnails(&avatar_dir())
        }
        fn show(&mut self, n: Notice) -> Result<(), String> {
            #[cfg(target_os = "macos")]
            if !self.authorized {
                self.authorized =
                    notify_rust::request_auth_blocking().map_err(|e| e.to_string())?;
                if !self.authorized {
                    return Err("Notifications are disabled in System Settings".into());
                }
            }
            let path = avatar(&n);
            let mut notification = notify_rust::Notification::new();
            notification
                .appname(branding::NAME)
                .icon(branding::NAME)
                .summary(&n.title)
                .body(&n.preview);
            if let Some(src) = path.as_deref().and_then(Path::to_str) {
                notification.image_path(src);
            }
            #[cfg(target_os = "linux")]
            if n.silent {
                notification.hint(notify_rust::Hint::SuppressSound(true));
            }
            #[cfg(target_os = "macos")]
            if !n.silent {
                notification.sound_name("default");
            }
            let handle = notification.show().map_err(|e| e.to_string())?;
            self.handles.entry(n.group).or_default().push(handle);
            Ok(())
        }
        fn clear(&mut self, groups: &[String]) -> Result<(), String> {
            for group in groups {
                for handle in self.handles.remove(group).into_iter().flatten() {
                    handle.close();
                }
            }
            Ok(())
        }
    }
}
