use super::*;
use desktop::Panel;
use iced::widget::image::Handle;
use std::time::Instant;

// Keep even malformed private URLs out of automatic previews.
pub fn sensitive(s: &str) -> bool {
    url::Url::parse(s).is_ok_and(|u| {
        u.host_str()
            .is_some_and(|h| matches!(h.trim_end_matches('.'), "groupme.com" | "www.groupme.com"))
            && u.path().to_ascii_lowercase().starts_with("/join_group")
    })
}

#[derive(Clone)]
pub struct Link {
    pub group: String,
    pub url: String,
}
impl Link {
    pub(super) fn token(&self) -> &str {
        self.url.rsplit('/').next().unwrap_or_default()
    }
    pub fn parse(s: &str) -> Option<Self> {
        let (scheme, rest) = s.trim().split_once("://")?;
        let (host, path) = rest.split_once('/')?;
        let path = if scheme.eq_ignore_ascii_case("https")
            && host.eq_ignore_ascii_case("groupme.com")
        {
            path.strip_prefix("join_group/")?
        } else if scheme.eq_ignore_ascii_case("crabme") && host.eq_ignore_ascii_case("join_group") {
            path
        } else {
            return None;
        };
        let (group, key) = path.strip_suffix('/').unwrap_or(path).split_once('/')?;
        if group.starts_with('0')
            || group.parse::<u64>().is_err()
            || !group.bytes().all(|c| c.is_ascii_digit())
            || !(1..=128).contains(&key.len())
            || !key
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return None;
        }
        Some(Self {
            group: group.into(),
            url: format!("https://groupme.com/join_group/{group}/{key}"),
        })
    }
}

#[derive(Default)]
pub struct Dialog {
    pub input: String,
    pub link: Option<Link>,
    pub sharing: Option<usize>,
    pub qr: Option<Handle>,
    #[cfg(windows)]
    pub system_link: Option<Arc<String>>,
    pub notice: &'static str,
    pub waiting: bool,
    pub missing: bool,
    pub busy: bool,
}

#[derive(Clone)]
pub enum Op {
    Open(Option<Link>),
    Input(String),
    Review,
    Scan,
    Share(usize),
    Ready(
        u64,
        Instant,
        Result<Option<(Link, Option<Handle>)>, &'static str>,
    ),
    Visit,
    Create,
    Chat,
    Checked(u64, Instant, bool, Result<Option<Box<Conversation>>, ()>),
    Refresh,
    #[cfg(windows)]
    System,
    Failed(u64, Instant),
}

fn encode(url: &str) -> Option<image::GrayImage> {
    let code = qrcode::QrCode::new(url).ok()?;
    let n = code.width();
    let size = (n + 8) as u32 * 6;
    Some(image::GrayImage::from_fn(size, size, |x, y| {
        let (x, y) = ((x / 6) as usize, (y / 6) as usize);
        let black = (4..n + 4).contains(&x)
            && (4..n + 4).contains(&y)
            && code[(x - 4, y - 4)] == qrcode::Color::Dark;
        image::Luma([if black { 0 } else { 255 }])
    }))
}

fn decode(bytes: &[u8]) -> Option<Link> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?.into_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(image);
    let grids = prepared.detect_grids();
    let [grid] = grids.as_slice() else {
        return None;
    };
    Link::parse(&grid.decode().ok()?.1)
}

async fn scan() -> Result<Option<(Link, Option<Handle>)>, &'static str> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .add_filter("QR image", &["png", "jpg", "jpeg", "webp"])
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    tokio::task::spawn_blocking(move || {
        use std::io::Read;
        let mut bytes = vec![];
        let limit = 10 * 1024 * 1024;
        std::fs::File::open(file.path())
            .ok()?
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() as u64 > limit {
            return None;
        }
        decode(&bytes)
    })
    .await
    .ok()
    .flatten()
    .map(|link| Some((link, None)))
    .ok_or("Choose a small image with one GroupMe invitation QR code.")
}

impl App {
    pub(super) fn open_startup_invite(&mut self) -> Task<Msg> {
        if !self.welcome
            && let Some(link) = self.startup_invite.take()
        {
            return self.invite(Op::Open(Some(link)));
        }
        Task::none()
    }

    pub fn invited_chat(&self, link: &Link) -> Option<usize> {
        self.chats
            .iter()
            .position(|c| c.group && !c.archived && c.id == link.group)
    }

    pub(super) fn invite(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        let epoch = self.epoch;
        let started = Instant::now();
        let panel = |d| Some((self.main, Panel::Invite(Box::new(d)), started));
        match op {
            Open(link) => {
                self.desktop.panel = panel(Dialog {
                    link,
                    ..Default::default()
                });
                return window::gain_focus(self.main);
            }
            Share(i) => {
                let Some(c) = self.chats.get(i).filter(|c| c.group && !c.archived) else {
                    return Task::none();
                };
                let id = c.id.clone();
                let service = self.active.service.clone();
                let me = self.active.me.id.clone();
                self.desktop.panel = panel(Dialog {
                    sharing: Some(i),
                    busy: true,
                    ..Default::default()
                });
                return Task::batch([
                    window::gain_focus(self.main),
                    Task::perform(
                        async move {
                            let info = service
                                .group_info(&id)
                                .await
                                .map_err(|_| "Could not refresh this group.")?;
                            let disabled = "Sharing is disabled or no invitation is available.";
                            let link = info
                                .share_url
                                .as_deref()
                                .and_then(Link::parse)
                                .filter(|l| info.find(&me).is_some() && l.group == id)
                                .ok_or(disabled)?;
                            let url = link.url.clone();
                            let qr = tokio::task::spawn_blocking(move || {
                                let rgba =
                                    image::DynamicImage::ImageLuma8(encode(&url)?).into_rgba8();
                                Some(Handle::from_rgba(
                                    rgba.width(),
                                    rgba.height(),
                                    rgba.into_raw(),
                                ))
                            })
                            .await
                            .ok()
                            .flatten();
                            Ok(Some((link, qr)))
                        },
                        move |r| Msg::Invite(Ready(epoch, started, r)),
                    ),
                ]);
            }
            _ => {}
        }
        let Some((_, Panel::Invite(d), stamp)) = &mut self.desktop.panel else {
            return Task::none();
        };
        let started = *stamp;
        match op {
            Input(s) if !d.busy && d.sharing.is_none() => {
                d.input = s;
                d.notice = "";
                d.link = None;
                d.waiting = false;
            }
            Review if !d.busy && d.sharing.is_none() => {
                d.link = Link::parse(&d.input);
                d.input.clear();
                d.notice = if d.link.is_none() {
                    "Enter a valid GroupMe invitation link."
                } else {
                    ""
                };
            }
            Scan if !d.busy && d.sharing.is_none() => {
                d.busy = true;
                d.notice = "";
                d.link = None;
                d.input.clear();
                return Task::perform(scan(), move |r| Msg::Invite(Ready(epoch, started, r)));
            }
            Ready(e, t, result) if e == epoch && t == started && d.busy => {
                d.busy = false;
                match result {
                    Ok(Some((link, qr))) => {
                        d.link = Some(link);
                        d.qr = qr;
                    }
                    Ok(None) => {}
                    Err(err) => d.notice = err,
                }
            }
            Refresh | Chat if !d.busy => {
                let Some(link) = &d.link else {
                    return self.sync_list();
                };
                let group = link.group.clone();
                let me = self.active.me.id.clone();
                let service = self.active.service.clone();
                let open = matches!(op, Chat);
                d.busy = true;
                d.notice = "";
                return Task::perform(
                    async move {
                        let rows = service.refresh_conversations().await.map_err(|_| ())?;
                        let Some(row) = rows
                            .into_iter()
                            .find(|c| c.id == group && matches!(c.kind, Kind::Group { .. }))
                        else {
                            return Ok(None);
                        };
                        let details = service.group_info(&group).await.map_err(|_| ())?;
                        Ok(details.find(&me).map(|_| Box::new(row)))
                    },
                    move |r| Msg::Invite(Checked(epoch, started, open, r)),
                );
            }
            Checked(e, t, open, result) if e == epoch && t == started && d.busy => {
                d.busy = false;
                d.missing = true;
                match result {
                    Ok(Some(row)) => {
                        d.waiting = false;
                        d.missing = false;
                        let idx = if let Some(i) =
                            self.chats.iter().position(|c| c.group && c.id == row.id)
                        {
                            if self.chats[i].archived {
                                self.chats[i] = super::Chat::from_info(*row, &self.active.me.id);
                            }
                            i
                        } else {
                            self.chats
                                .push(super::Chat::from_info(*row, &self.active.me.id));
                            self.chats.len() - 1
                        };
                        if open {
                            return self.choose(idx);
                        }
                    }
                    Ok(None) => d.notice = "No active membership found.",
                    Err(()) => d.notice = "Couldn’t verify membership. Try refreshing.",
                }
            }
            Visit | Create if d.sharing.is_none() => {
                let url = if matches!(op, Create) {
                    "https://web.groupme.com/".to_string()
                } else if let Some(link) = &d.link {
                    link.url.clone()
                } else {
                    return Task::none();
                };
                d.waiting = true;
                d.notice = "";
                return Task::perform(
                    tokio::task::spawn_blocking(move || open::that(url)),
                    move |r| {
                        if matches!(r, Ok(Ok(()))) {
                            Msg::Done
                        } else {
                            Msg::Invite(Failed(epoch, started))
                        }
                    },
                );
            }
            #[cfg(windows)]
            System if d.sharing.is_some() => {
                if let Some(link) = &d.link {
                    let strong = Arc::new(link.url.clone());
                    let url = Arc::downgrade(&strong);
                    d.system_link = Some(strong);
                    return window::run(self.main, move |window| {
                        if let Ok(raw_window_handle::RawWindowHandle::Win32(handle)) =
                            window.window_handle().map(|h| h.as_raw())
                            && crate::share::show(handle, url.clone()).is_ok()
                        {
                            Msg::Done
                        } else {
                            Msg::Invite(Failed(epoch, started))
                        }
                    });
                }
            }
            Failed(e, t) if e == epoch && t == started => {
                d.waiting = false;
                d.notice = "Couldn’t open the system action. Try again.";
            }
            _ => {}
        }
        Task::none()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invitations_allow_only_canonical_groups() {
        for s in [
            "https://groupme.com@evil.example/join_group/1/key",
            "https://groupme.com.bad/join_group/1/key",
            "https://groupme.com:443/join_group/1/key",
            "http://groupme.com/join_group/1/key",
            "https://groupme.com/join_group/1/key?target=evil",
            "https://groupme.com/join_group/1/key%2Fextra",
            "https://groupme.com/join_group/1/key/extra",
            "https://groupme.com/join_group/1/",
            "https://groupme.com/join_group/../key",
            "https://groupme.com/profile/1/key",
            "crabme://oauth/callback?code=private",
        ] {
            assert!(Link::parse(s).is_none());
        }
        let link = Link::parse("crabme://join_group/42/ab-c_d").unwrap();
        assert_eq!(link.url, "https://groupme.com/join_group/42/ab-c_d");
        assert!(crate::ui::urls(&link.url).is_empty());
        assert!(crate::ui::urls(&format!("{}?source=x", link.url)).is_empty());
    }

    #[test]
    fn invitation_qr_round_trip_and_untrusted_payload() {
        for (url, valid) in [
            ("https://groupme.com/join_group/42/fixture", true),
            ("https://example.org/", false),
        ] {
            let mut data = std::io::Cursor::new(vec![]);
            encode(url)
                .unwrap()
                .write_to(&mut data, image::ImageFormat::Png)
                .unwrap();
            assert_eq!(
                decode(data.get_ref()).as_ref().map(|l| l.url.as_str()),
                valid.then_some(url)
            );
        }
        assert!(decode(b"bad image").is_none());
    }
}
