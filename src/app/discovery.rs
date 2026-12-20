use super::invites::Link;
use super::*;
use chat_service::JoinStatus;
use chat_service::{Directory, DiscoveryPage, DiscoveryQuery, Listing};
use desktop::Panel;
use std::time::Instant;

#[derive(Default)]
pub struct Browser {
    pub mine: bool,
    pub invitation: Option<Link>,
    pub answer: String,
    pub ready: bool,
    pub confirming: bool,
    pub writing: bool,
    pub directory: Directory,
    pub keyword: String,
    pub lat: String,
    pub lon: String,
    pub results: Vec<Listing>,
    pub next: Option<usize>,
    pub selected: Option<usize>,
    pub busy: bool,
    pub notice: String,
    pub returning: bool,
    pub searched: bool,
    pub unconfirmed: std::collections::HashSet<String>,
    request: Option<Instant>,
    empty_pages: u8,
}
impl Browser {
    fn query(&self, offset: usize) -> Result<DiscoveryQuery, String> {
        let point = if self.directory == Directory::Nearby {
            let number = |s: &str, max: f64| {
                s.trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.abs() <= max)
                    .ok_or("Enter latitude (±90) and longitude (±180) in decimal degrees.")
            };
            Some((number(&self.lat, 90.)?, number(&self.lon, 180.)?))
        } else {
            None
        };
        Ok(DiscoveryQuery {
            point,
            keyword: self.keyword.trim().into(),
            directory: self.directory,
            offset,
        })
    }
    fn invalidate(&mut self) {
        self.results.clear();
        self.empty_pages = 0;
        self.next = None;
        self.request = None;
        self.busy = false;
        self.notice.clear();
        self.searched = false;
    }
    fn start(&mut self) -> Instant {
        let now = Instant::now();
        self.request = Some(now);
        self.busy = true;
        self.notice.clear();
        now
    }
}
#[derive(Clone)]
pub enum Op {
    Open,
    Invitation(Link),
    Mine,
    Answer(String),
    ConfirmCancel(bool),
    Submit,
    Cancel,
    Written(u64, Instant, Result<Option<JoinStatus>, String>),
    Tab(Directory),
    Keyword(String),
    Lat(String),
    Lon(String),
    Find,
    More,
    Select(usize),
    Back,
    Handoff,
    Refresh,
    Page(u64, Instant, Result<DiscoveryPage, String>),
    Detail(u64, Instant, Result<Box<Listing>, String>),
    Membership(u64, Instant, Result<Option<Box<Conversation>>, String>),
}
pub fn msg(op: Op) -> Msg {
    Msg::Discover(Box::new(op))
}

impl App {
    pub fn directory_member(&self, id: &str) -> bool {
        self.chats
            .iter()
            .any(|c| c.group && !c.archived && c.id == id)
    }
    pub(super) fn discover(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        if let Invitation(link) = op {
            let item = Listing {
                id: link.group.clone(),
                name: format!("Group {}", link.group),
                category: "Invitation",
                ..Default::default()
            };
            let browser = Browser {
                invitation: Some(link),
                results: vec![item],
                ..Default::default()
            };
            self.desktop.panel = Some((
                self.main,
                Panel::Discovery(Box::new(browser)),
                Instant::now(),
            ));
            return self.discover(Select(0));
        }
        if matches!(op, Open) {
            self.desktop.panel =
                Some((self.main, Panel::Discovery(Box::default()), Instant::now()));
            return self.discover(Tab(Directory::Popular));
        }
        let Some((_, Panel::Discovery(d), _)) = &mut self.desktop.panel else {
            return Task::none();
        };
        let epoch = self.epoch;
        let svc = self.active.service.clone();
        if d.writing && !matches!(op, Written(..)) {
            return Task::none();
        }
        match op {
            Mine => {
                **d = Browser {
                    mine: true,
                    ..Default::default()
                };
                let t = d.start();
                return Task::perform(
                    async move {
                        svc.my_join_requests()
                            .await
                            .map(|groups| DiscoveryPage { groups, next: None })
                    },
                    move |r| msg(Page(epoch, t, r)),
                );
            }
            Answer(value) if d.ready && !d.busy => d.answer = value,
            ConfirmCancel(on) if !d.busy => d.confirming = on,
            Submit | Cancel if !d.busy => {
                let Some(g) = d.selected.and_then(|i| d.results.get(i)).cloned() else {
                    return Task::none();
                };
                let cancel = matches!(op, Cancel);
                if cancel {
                    if !g.pending || !d.confirming {
                        return Task::none();
                    }
                } else if !d.ready || g.validate_answer(&d.answer).is_err() {
                    return Task::none();
                }
                let answer = d.answer.clone();
                let link = d.invitation.clone();
                d.confirming = false;
                d.writing = true;
                let t = d.start();
                return Task::perform(
                    async move {
                        if cancel {
                            svc.cancel_join(&g.id).await.map(|_| None)
                        } else {
                            svc.request_join(&g, link.as_ref().map(Link::token), &answer)
                                .await
                                .map(Some)
                        }
                    },
                    move |r| msg(Written(epoch, t, r)),
                );
            }
            Written(e, t, result) if e == epoch && d.request == Some(t) && d.writing => {
                d.busy = false;
                d.writing = false;
                d.request = None;
                let Some(i) = d.selected else {
                    return Task::none();
                };
                match result {
                    Ok(Some(JoinStatus::Pending)) => {
                        d.results[i].pending = true;
                        d.answer.clear();
                    }
                    Ok(Some(JoinStatus::Active)) => {
                        d.answer.clear();
                        d.ready = false;
                        return self.discover(Refresh);
                    }
                    Ok(None) => {
                        d.answer.clear();
                        if d.mine {
                            d.results.remove(i);
                            d.selected = None;
                        } else {
                            d.results[i].pending = false;
                        }
                        d.notice = "Request cancelled.".into();
                    }
                    Err(e) => d.notice = e,
                }
            }
            Tab(mode) => {
                **d = Browser {
                    directory: mode,
                    ..Default::default()
                };
                if matches!(mode, Directory::Popular | Directory::Trending) {
                    return self.discover(Find);
                }
            }
            Keyword(v) => {
                d.invalidate();
                d.keyword = v;
            }
            Lat(v) => {
                d.invalidate();
                d.lat = v;
            }
            Lon(v) => {
                d.invalidate();
                d.lon = v;
            }
            Find | More if !d.busy => {
                let offset = if matches!(op, More) {
                    let Some(n) = d.next else { return Task::none() };
                    n
                } else {
                    d.invalidate();
                    0
                };
                match d.query(offset) {
                    Err(e) => d.notice = e,
                    Ok(query) => {
                        let token = d.start();
                        return Task::perform(async move { svc.discover(query).await }, move |r| {
                            msg(Page(epoch, token, r))
                        });
                    }
                }
            }
            Page(e, t, r) if e == epoch && d.request == Some(t) => {
                d.request = None;
                d.busy = false;
                match r {
                    Err(s) => d.notice = s,
                    Ok(page) => {
                        d.searched = true;
                        let before = d.results.len();
                        for g in page.groups {
                            if !d.results.iter().any(|old| old.id == g.id) {
                                d.results.push(g);
                            }
                        }
                        d.empty_pages = if d.results.len() == before {
                            d.empty_pages.saturating_add(1)
                        } else {
                            0
                        };
                        d.next = page
                            .next
                            .filter(|n| *n > d.next.unwrap_or(0) && d.empty_pages < 3);
                        if cfg!(debug_assertions)
                            && !d.mine
                            && std::env::args().any(|a| a == "--preview")
                            && std::env::args().any(|a| a == "--my-requests")
                        {
                            return self.discover(Mine);
                        }
                        if cfg!(debug_assertions)
                            && std::env::args().any(|a| a == "--preview")
                            && std::env::args().any(|a| a == "--group-preview")
                        {
                            return self.discover(Select(0));
                        }
                    }
                }
            }
            Select(i) if !d.busy && i < d.results.len() => {
                d.ready = false;
                d.answer.clear();
                d.confirming = false;
                let id = d.results[i].id.clone();
                if !d.unconfirmed.contains(&id)
                    && self
                        .chats
                        .iter()
                        .any(|c| c.group && !c.archived && c.id == id)
                {
                    d.selected = Some(i);
                    return self.discover(Refresh);
                }
                d.selected = Some(i);
                if d.mine {
                    d.notice.clear();
                    return Task::none();
                }
                let link = d.invitation.clone();
                let t = d.start();
                return Task::perform(
                    async move {
                        match link {
                            Some(link) => svc.invitation_preview(&id, link.token()).await,
                            None => svc.discovery_preview(&id).await,
                        }
                        .map(Box::new)
                    },
                    move |r| msg(Detail(epoch, t, r)),
                );
            }
            Detail(e, t, r) if e == epoch && d.request == Some(t) => {
                d.request = None;
                d.busy = false;
                let Some(g) = d.selected.and_then(|i| d.results.get_mut(i)) else {
                    return Task::none();
                };
                match r {
                    Ok(info) if info.id == g.id => {
                        if !info.name.is_empty() {
                            g.name = info.name;
                        }
                        if !info.description.is_empty() {
                            g.description = info.description;
                        }
                        if info.photo.is_some() {
                            g.photo = info.photo;
                        }
                        g.count = info.count.or(g.count);
                        g.pending |= info.pending;
                        d.ready = true;
                        g.directory_id = info.directory_id.or(g.directory_id.take());
                        g.approval = info.approval;
                        g.question = info.question;
                    }
                    _ => d.notice = "Full preview unavailable. Check the group in GroupMe.".into(),
                }
            }
            Back => {
                if let Some(link) = d.invitation.take() {
                    return self.invite(invites::Op::Open(Some(link)));
                }
                d.answer.clear();
                d.ready = false;
                d.confirming = false;
                d.selected = None;
                d.busy = false;
                d.request = None;
                d.notice.clear();
                d.returning = false;
            }
            Handoff if d.selected.is_some() && !d.busy => {
                d.returning = true;
                if let Some(link) = d.invitation.take() {
                    return self
                        .invite(invites::Op::Open(Some(link)))
                        .chain(Task::done(Msg::Invite(invites::Op::Visit)));
                }
                return self.update(Msg::Url("https://web.groupme.com/".into()));
            }
            Refresh if !d.busy => {
                d.returning = false;
                let Some(id) = d.selected.map(|i| d.results[i].id.clone()) else {
                    return Task::none();
                };
                d.unconfirmed.insert(id.clone());
                let me = self.active.me.id.clone();
                let t = d.start();
                return Task::perform(
                    async move {
                        let Some(row) = svc
                            .refresh_conversations()
                            .await?
                            .into_iter()
                            .find(|c| c.id == id && matches!(c.kind, Kind::Group { .. }))
                        else {
                            return Ok(None);
                        };
                        Ok(svc.group_info(&id).await?.find(&me).map(|_| Box::new(row)))
                    },
                    move |r| msg(Membership(epoch, t, r)),
                );
            }
            Membership(e, t, r) if e == epoch && d.request == Some(t) => {
                d.request = None;
                d.busy = false;
                match r {
                    Ok(Some(c)) => {
                        let id = c.id.clone();
                        if let Some(old) = self.chats.iter_mut().find(|g| g.group && g.id == id) {
                            if old.archived {
                                *old = Chat::from_info(*c, &self.active.me.id);
                            }
                        } else {
                            self.chats.push(Chat::from_info(*c, &self.active.me.id));
                        }
                        return self.desktop_action(Command::OpenGroup(id));
                    }
                    Ok(None) => {
                        d.notice = "No active membership yet. Approval may be pending.".into()
                    }
                    Err(_) => d.notice = "Couldn’t verify membership. Please try again.".into(),
                }
            }
            _ => {}
        }
        Task::none()
    }
}
