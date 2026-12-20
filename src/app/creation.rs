//! One in-flight group creation per account, even when its dialog is closed.
use super::*;
use desktop::Panel;
use std::time::Instant;

#[derive(Clone, Default)]
pub struct Form {
    pub name: String,
    pub topic: String,
    pub customize: bool,
    pub access: chat_service::GroupAccess,
    pub type_menu: bool,
    pub photo: Option<Media>,
    pub picking: Option<Instant>,
    pub error: String,
}
impl Form {
    pub fn draft(&self) -> chat_service::NewGroup {
        chat_service::NewGroup {
            name: self.name.clone(),
            topic: self.topic.clone(),
            avatar: match &self.photo {
                Some(Media::Encoded(_, bytes)) => Some(bytes.clone()),
                _ => None,
            },
            access: self.customize.then(|| {
                let mut a = self.access.clone();
                a.question = if a.approval {
                    a.question.trim().into()
                } else {
                    String::new()
                };
                a
            }),
        }
    }
}
#[derive(Clone)]
pub enum Op {
    Open,
    Name(String),
    Topic(String),
    Pick,
    Photo(u64, Instant, Result<Option<Media>, String>),
    Remove,
    Customize,
    TypeMenu,
    OpenGroup(bool),
    Discover,
    Approve,
    Question(String),
    Submit,
    Finished(
        u64,
        Instant,
        Result<Box<chat_service::CreatedGroup>, String>,
    ),
}

impl App {
    pub(super) fn create_group(&mut self, op: Op) -> Task<Msg> {
        match op {
            Op::Open
                if self.pending.is_none()
                    && !self.busy
                    && self.active.service.supports_group_creation() =>
            {
                let form = self
                    .desktop
                    .creating
                    .as_ref()
                    .map(|(_, draft)| draft.clone())
                    .unwrap_or_default();
                self.desktop.panel = Some((self.main, Panel::CreateGroup(form), Instant::now()));
                return operation::focus("group-name");
            }

            Op::Submit
                if self.desktop.creating.is_none()
                    && self.active.service.supports_group_creation() =>
            {
                let Some((_, Panel::CreateGroup(form), _)) = &mut self.desktop.panel else {
                    return Task::none();
                };
                if form.picking.is_some() {
                    return Task::none();
                }
                let group = form.draft();
                if let Err(e) = group.validate() {
                    form.error = e;
                    return Task::none();
                }
                let service = self.active.service.clone();
                let epoch = self.epoch;
                let start = Instant::now();
                self.desktop.creating = Some((start, form.clone()));
                form.error.clear();
                return Task::perform(
                    async move { service.create_group(group).await.map(Box::new) },
                    move |r| Msg::CreateGroup(Op::Finished(epoch, start, r)),
                );
            }
            Op::Finished(epoch, start, result)
                if epoch == self.epoch
                    && self
                        .desktop
                        .creating
                        .as_ref()
                        .is_some_and(|(t, _)| *t == start) =>
            {
                self.desktop.creating = None;
                let active = matches!(self.desktop.panel, Some((_, Panel::CreateGroup(_), _)));
                let group = match result {
                    Ok(g) if !g.id.is_empty() && g.info.owner(&self.active.me.id) => g,
                    other => {
                        let error = other.err().unwrap_or_else(|| {
                            "Couldn’t verify group ownership. Refresh your chats.".into()
                        });
                        if let Some((_, Panel::CreateGroup(form), _)) = &mut self.desktop.panel {
                            form.error = error
                        } else {
                            self.status = error
                        }
                        return Task::none();
                    }
                };
                // The live inbox may already have delivered this group.
                let i = if let Some(i) = self.chats.iter().position(|c| c.id == group.id && c.group)
                {
                    i
                } else {
                    self.chats
                        .push(Chat::from_info(group.conversation(), &self.active.me.id));
                    self.chats.len() - 1
                };
                self.chats[i].created_here = Some(Local::now().timestamp());
                let roster = self.members_loaded(i, Ok(Box::new(group.info)));
                if active {
                    if !self
                        .layout()
                        .matches(&self.chats[i], self.organization.filter)
                    {
                        self.organization.filter = organization::Filter::All;
                    }
                    let choose = self.choose(i);
                    if let Some(warning) = group.warning {
                        let settings =
                            self.manage(manage::Edit::Open(self.main, i, manage::Page::Settings));
                        self.desktop.manage.error = format!("Group created. {warning}");
                        return Task::batch([roster, choose, settings]);
                    }
                    let invite =
                        self.manage(manage::Edit::Open(self.main, i, manage::Page::Invite));
                    self.desktop.manage.after_creation = true;
                    return Task::batch([roster, choose, invite]);
                }
                if let Some(warning) = group.warning {
                    self.status = format!("Group created. {warning}");
                }
                return roster;
            }
            edit if self.desktop.creating.is_none() => {
                let Some((_, Panel::CreateGroup(f), _)) = &mut self.desktop.panel else {
                    return Task::none();
                };
                if let Op::Photo(epoch, t, result) = edit {
                    if epoch == self.epoch && f.picking == Some(t) {
                        f.picking = None;
                        match result {
                            Ok(Some(photo)) => f.photo = Some(photo),
                            Err(e) => f.error = e,
                            _ => {}
                        }
                    }
                    return Task::none();
                }
                if f.picking.is_some() {
                    return Task::none();
                }
                match edit {
                    Op::Name(name) => f.name = name,
                    Op::Topic(topic) => f.topic = topic,
                    Op::Remove => f.photo = None,
                    Op::Pick => {
                        let epoch = self.epoch;
                        let t = Instant::now();
                        f.picking = Some(t);
                        f.error.clear();
                        return Task::perform(manage::pick_group_photo(), move |r| {
                            Msg::CreateGroup(Op::Photo(epoch, t, r))
                        });
                    }
                    Op::Customize => {
                        f.customize = !f.customize;
                        f.type_menu = false;
                    }
                    Op::TypeMenu if f.customize => f.type_menu = !f.type_menu,
                    Op::OpenGroup(open) if f.customize => {
                        f.access.open = open;
                        f.type_menu = false;
                    }
                    Op::Discover if f.customize => f.access.searchable = !f.access.searchable,
                    Op::Approve if f.customize => f.access.approval = !f.access.approval,
                    Op::Question(s) if f.customize && f.access.approval => f.access.question = s,
                    _ => return Task::none(),
                }
                f.error.clear();
            }
            _ => {}
        }
        Task::none()
    }
}
