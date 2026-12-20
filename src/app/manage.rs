use super::desktop::Panel;
use super::*;
use chat_service::{Admission, GroupChange, JoinRequest, Member};
use std::time::Instant;

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Page {
    #[default]
    People,
    Former,
    Banned,
    Invite,
    Admission,
    Requests,
    Settings,
    Details,
    Personal,
    Transfer,
    Actions,
}
impl Page {
    pub fn access(self) -> bool {
        matches!(self, Self::Admission | Self::Requests)
    }
    pub fn inactive(self) -> bool {
        matches!(self, Self::Former | Self::Banned)
    }
    pub fn roster(self) -> bool {
        self == Self::People || self.inactive()
    }
}
#[derive(Clone, Copy)]
pub enum Field {
    Name,
    Topic,
    Nickname,
    Search,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Selector {
    Visibility,
    Joining,
}
#[derive(Default)]
pub struct Management {
    pub selector: Option<Selector>,
    pub page: Page,
    pub policy: Option<(Admission, Admission)>,
    pub requests: Vec<JoinRequest>,
    pub chosen: Vec<JoinRequest>,
    pub name: Option<String>,
    pub topic: Option<String>,
    pub nickname: Option<String>,
    pub photo: Option<Media>,
    pub query: String,
    pub selected: Vec<User>,
    pub target: Option<Member>,
    pub people: Option<Vec<User>>,
    pub former: Option<Vec<Member>>,
    pub loading_former: bool,
    pub confirm: Option<GroupChange>,
    pub error: String,
    pub loading: bool,
    pub generation: u64,
}
impl Management {
    pub(super) fn restrict_to_current(&mut self) {
        if self.page.inactive() || self.loading_former || self.former.is_some() {
            *self = Self {
                generation: self.generation.wrapping_add(1),
                query: std::mem::take(&mut self.query),
                ..Default::default()
            };
        }
    }
    pub fn change(&self, g: &chat_service::GroupInfo, uid: &str) -> Option<GroupChange> {
        let avatar = self.photo.as_ref().and_then(|m| {
            if let Media::Encoded(_, b) = m {
                Some(b.clone())
            } else {
                None
            }
        });
        let diff = |v: &Option<String>, old: &str| {
            v.as_deref()
                .map(str::trim)
                .filter(|t| *t != old)
                .map(str::to_owned)
        };
        match self.page {
            Page::Details => Some(GroupChange::Details {
                name: diff(&self.name, &g.name),
                topic: diff(&self.topic, &g.topic),
                avatar,
            }),
            Page::Personal => Some(GroupChange::Personal {
                nickname: diff(&self.nickname, &g.find(uid)?.user.name),
                avatar,
            }),
            Page::Invite => Some(GroupChange::Add(self.selected.clone())),
            _ => None,
        }
    }
}
#[derive(Clone)]
pub enum Edit {
    Open(Id, usize, Page),
    Go(Page),
    Policy(Admission, Admission),
    Expand(Selector),
    RequestsLoaded(u64, u64, Result<Vec<JoinRequest>, String>),
    Choose(JoinRequest),
    Input(Field, String),
    Pick,
    ClearPhoto,
    Photo(u64, u64, Result<Option<Media>, String>),
    Loaded(u64, u64, Result<Vec<User>, String>),
    Inactive(u64, u64, Result<Vec<Member>, String>),
    Toggle(User),
    Actions(Member),
    Review(Box<GroupChange>),
    Cancel,
    Approve,
    Saved(u64, u64, usize, bool, Result<(), String>),
}
impl App {
    fn manage_page(&mut self, id: Id, i: usize, page: Page, opening: bool) -> Task<Msg> {
        let c = &self.chats[i];
        let elevated = c
            .details
            .as_ref()
            .is_some_and(|g| g.admin(&self.active.me.id));
        let retry =
            !opening && page.access() && self.desktop.manage.page == page && c.members.is_none();
        // A summary can link to a group before its first roster load.
        // Both the roster and pending list independently verify admin access.
        let from_summary =
            opening && page == Page::Requests && self.desktop.requests.count(&c.id) > 0;
        if (page.inactive() || page.access()) && !elevated && !retry && !from_summary {
            return Task::none();
        }
        if page == Page::Invite
            && !c
                .details
                .as_ref()
                .is_some_and(|g| g.manage(&self.active.me.id))
        {
            return Task::none();
        }
        if page == Page::Transfer
            && !c
                .details
                .as_ref()
                .is_some_and(|g| g.owner(&self.active.me.id))
        {
            return Task::none();
        }
        let epoch = self.epoch;
        let form = &mut self.desktop.manage;
        let switching = !opening && form.page.roster() && page.roster();
        if switching {
            // All three tabs share the search field and a single inactive-member
            // request. Its result is still valid if another tab is selected.
            if page == form.page && form.error.is_empty() {
                return Task::none();
            }
            form.page = page;
            form.error.clear();
        } else {
            *form = Management {
                page,
                generation: form.generation.wrapping_add(1),
                former: if opening { None } else { form.former.take() },
                people: if opening { None } else { form.people.take() },
                ..Default::default()
            };
        }
        if opening {
            self.desktop.panel = Some((id, Panel::Members(i), Instant::now()));
        }
        let serial = form.generation;
        if page.access() {
            let key = c.id.clone();
            let svc = self.active.service.clone();
            let pending = if page == Page::Requests {
                form.loading = true;
                Task::perform(async move { svc.join_requests(&key).await }, move |r| {
                    Msg::Manage(Edit::RequestsLoaded(epoch, serial, r))
                })
            } else {
                Task::none()
            };
            self.chats[i].members = None;
            return Task::batch([pending, self.roster(i)]);
        }
        if page == Page::Invite && form.people.is_none() {
            form.loading = true;
            let svc = self.active.service.clone();
            return Task::perform(async move { svc.contacts().await }, move |r| {
                Msg::Manage(Edit::Loaded(epoch, serial, r))
            });
        }
        let fallback =
            if opening && page == Page::People && elevated && self.desktop.requests.unavailable {
                let svc = self.active.service.clone();
                let key = c.id.clone();
                Task::perform(
                    async move { svc.join_requests(&key).await.map(|v| (key, v.len())) },
                    move |r| match r {
                        Ok((key, n)) => Msg::Requests(requests::Op::Group(epoch, serial, key, n)),
                        Err(_) => Msg::Done,
                    },
                )
            } else {
                Task::none()
            };
        let load = if page.inactive() && form.former.is_none() && !form.loading_former {
            form.loading_former = true;
            let svc = self.active.service.clone();
            let key = c.id.clone();
            Task::perform(async move { svc.former(&key).await }, move |r| {
                Msg::Manage(Edit::Inactive(epoch, serial, r))
            })
        } else if switching {
            Task::none()
        } else {
            self.roster(i)
        };
        let load = Task::batch([load, fallback]);
        if switching {
            Task::batch([
                load,
                operation::scroll_to("people", AbsoluteOffset { x: 0., y: 0. }),
            ])
        } else {
            load
        }
    }
    pub(super) fn manage(&mut self, edit: Edit) -> Task<Msg> {
        use Edit::*;
        let epoch = self.epoch;
        if let Open(id, i, page) = edit {
            if self.showing(id, i)
                && self
                    .chats
                    .get(i)
                    .is_some_and(|c| c.group && c.topic.is_none() && !c.archived)
            {
                self.fx.hover = None;
                return self.manage_page(id, i, page, true);
            }
            return Task::none();
        }
        if let Saved(e, serial, i, depart, result) = edit {
            if e != epoch {
                return Task::none();
            }
            let active = self.desktop.manage.generation == serial
                && matches!(self.desktop.panel,Some((_,Panel::Members(j),_)) if j==i);
            let c = &mut self.chats[i];
            c.admin_busy = false;
            self.desktop.shared.clear();
            c.members = None;
            c.details = None;
            if let Err(err) = result {
                if active {
                    let f = &mut self.desktop.manage;
                    if f.page.access() {
                        f.chosen.clear();
                        f.requests.clear();
                        f.policy = None;
                    }
                    f.error = err;
                    f.former = None;
                    f.selected.clear()
                } else {
                    c.notice = err
                }
                return self.roster(i);
            }
            if active && self.desktop.manage.page.access() {
                let f = &mut self.desktop.manage;
                f.policy = None;
                f.requests.clear();
                f.chosen.clear();
                if f.page == Page::Requests {
                    f.loading = true;
                    let svc = self.active.service.clone();
                    let key = c.id.clone();
                    let pending =
                        Task::perform(async move { svc.join_requests(&key).await }, move |r| {
                            Msg::Manage(Edit::RequestsLoaded(epoch, serial, r))
                        });
                    return Task::batch([self.roster(i), pending]);
                }
                return self.roster(i);
            }
            if active {
                self.desktop.panel = None;
            }
            if depart {
                self.desktop.requests.record(&c.id, 0);
                c.archived = true;
                c.revisions.clear();
                c.failure = None;
                c.correction = None;
                c.entries.clear();
                c.known.clear();
                c.attachments.clear();
                c.pin = None;
                c.draft.clear();
                let parent = c.id.clone();
                let mut affected = vec![i];
                for (j, child) in self.chats.iter_mut().enumerate() {
                    if child.topic.as_ref().is_some_and(|t| t.parent == parent) {
                        affected.push(j);
                        child.archived = true;
                        child.revisions.clear();
                        child.failure = None;
                        child.correction = None;
                        child.details = None;
                        child.draft.clear();
                        child.attachments.clear();
                        child.entries.clear();
                        child.known.clear();
                    }
                }
                if self.chats[self.current].archived {
                    self.desktop.open = false;
                    self.desktop.transition = None;
                    self.fx.clear(self.main);
                    self.layers.remove(self.main);
                    self.picker = None;
                }
                let close: Vec<_> = self
                    .windows
                    .iter()
                    .filter_map(|(id, j)| self.chats[*j].archived.then_some(window::close(*id)))
                    .collect();
                return Task::batch([
                    Task::batch(close),
                    self.dismiss_notices(affected.into_iter()),
                ]);
            }
            return Task::batch([
                self.invalidate_topics(i),
                self.roster(i),
                self.refresh_requests(),
            ]);
        }
        let Some((id, Panel::Members(i), _)) = &self.desktop.panel else {
            return Task::none();
        };
        let (id, i) = (*id, *i);
        let c = &mut self.chats[i];
        if c.admin_busy {
            return Task::none();
        }
        let f = &mut self.desktop.manage;
        let serial = f.generation;
        if f.page.access()
            && (c.loading_members || c.members.is_none())
            && matches!(
                edit,
                Approve | Review(_) | Choose(_) | Policy(..) | Expand(_)
            )
        {
            return Task::none();
        }
        match edit {
            Go(page) if f.confirm.is_none() || (f.page.access() && c.members.is_none()) => {
                return self.manage_page(id, i, page, false);
            }
            Expand(field) if f.page == Page::Admission && f.confirm.is_none() => {
                f.selector = (f.selector != Some(field)).then_some(field)
            }
            Policy(before, after) if f.page == Page::Admission => {
                f.selector = None;
                f.policy = Some((before, after))
            }
            RequestsLoaded(e, n, result)
                if epoch == e && serial == n && f.page == Page::Requests =>
            {
                f.loading = false;
                match result {
                    Ok(list) => {
                        if c.details
                            .as_ref()
                            .is_none_or(|g| g.admin(&self.active.me.id))
                        {
                            self.desktop.requests.record(&c.id, list.len());
                        }
                        f.requests = list
                    }
                    Err(e) => f.error = e,
                }
            }
            Choose(r) if f.page == Page::Requests && f.requests.contains(&r) => {
                if let Some(pos) = f.chosen.iter().position(|item| item == &r) {
                    f.chosen.remove(pos);
                } else {
                    f.chosen.push(r)
                }
            }
            Input(field, text) => match field {
                Field::Name => f.name = Some(text),
                Field::Topic => f.topic = Some(text),
                Field::Nickname => f.nickname = Some(text),
                Field::Search => {
                    f.query = text;
                    return operation::scroll_to("people", AbsoluteOffset { x: 0., y: 0. });
                }
            },
            Toggle(user) => {
                if let Some(n) = f.selected.iter().position(|u| u.id == user.id) {
                    f.selected.remove(n);
                } else {
                    f.selected.push(user)
                }
            }
            Actions(m) => {
                f.target = Some(m);
                f.page = Page::Actions;
            }
            Pick => {
                f.loading = true;
                f.error.clear();
                return Task::perform(
                    async {
                        let Some(file) = rfd::AsyncFileDialog::new()
                            .add_filter("Group picture", crate::photo::FORMATS)
                            .pick_file()
                            .await
                        else {
                            return Ok(None);
                        };
                        tokio::task::spawn_blocking(move || compose::file(file.path().to_owned()))
                            .await
                            .map_err(|_| "Could not read photo")?
                            .map(Some)
                    },
                    move |r| Msg::Manage(Photo(epoch, serial, r)),
                );
            }
            ClearPhoto => f.photo = None,
            Photo(e, n, r) if epoch == e && serial == n => {
                f.loading = false;
                match r {
                    Ok(Some(m)) => f.photo = Some(m),
                    Err(e) => f.error = e,
                    _ => {}
                }
            }
            Loaded(e, n, r) if epoch == e && serial == n => {
                f.loading = false;
                match r {
                    Ok(v) => f.people = Some(v),
                    Err(e) => f.error = e,
                }
            }
            Inactive(e, n, r) if epoch == e && serial == n => {
                f.loading_former = false;
                match r {
                    Ok(v) => f.former = Some(v),
                    Err(e) if f.page.inactive() => f.error = e,
                    Err(_) => {}
                }
            }
            Cancel => f.confirm = None,
            Review(change) => {
                f.selector = None;
                if let Some(g) = &c.details {
                    match g.validate_with_requests(
                        &self.active.me.id,
                        &change,
                        (f.page == Page::Requests && self.active.service.supports_join_decisions())
                            .then_some(f.requests.as_slice()),
                    ) {
                        Ok(()) => {
                            f.error.clear();
                            f.confirm = Some(*change)
                        }
                        Err(e) => f.error = e,
                    }
                }
            }
            Approve => {
                let Some(change) = f.confirm.take() else {
                    return Task::none();
                };
                let Some(g) = &c.details else {
                    return Task::none();
                };
                if let Err(e) = g.validate_with_requests(
                    &self.active.me.id,
                    &change,
                    (f.page == Page::Requests && self.active.service.supports_join_decisions())
                        .then_some(f.requests.as_slice()),
                ) {
                    f.error = e;
                    return Task::none();
                }
                c.admin_busy = true;
                let depart = matches!(change, GroupChange::Leave | GroupChange::Delete);
                let service = self.active.service.clone();
                let key = c.id.clone();
                return Task::perform(
                    async move { service.change_group(&key, change).await },
                    move |r| Msg::Manage(Saved(epoch, serial, i, depart, r)),
                );
            }
            _ => {}
        }
        Task::none()
    }
}
