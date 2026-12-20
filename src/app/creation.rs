//! One in-flight group creation per account, even when its dialog is closed.
use super::*;
use desktop::Panel;
use std::time::Instant;

#[derive(Default)]
pub struct Form {
    pub name: String,
    pub error: String,
}
#[derive(Clone)]
pub enum Op {
    Open,
    Name(String),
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
                let form = Form {
                    name: self
                        .desktop
                        .creating
                        .as_ref()
                        .map(|(_, name)| name.clone())
                        .unwrap_or_default(),
                    ..Default::default()
                };
                self.desktop.panel = Some((self.main, Panel::CreateGroup(form), Instant::now()));
                return operation::focus("group-name");
            }
            Op::Name(value) if self.desktop.creating.is_none() => {
                if let Some((_, Panel::CreateGroup(form), _)) = &mut self.desktop.panel {
                    form.name = value;
                    form.error.clear();
                }
            }
            Op::Submit
                if self.desktop.creating.is_none()
                    && self.active.service.supports_group_creation() =>
            {
                let Some((_, Panel::CreateGroup(form), _)) = &mut self.desktop.panel else {
                    return Task::none();
                };
                let name = match chat_service::group_name(&form.name) {
                    Ok(name) => name.to_owned(),
                    Err(e) => {
                        form.error = e;
                        return Task::none();
                    }
                };
                let service = self.active.service.clone();
                let epoch = self.epoch;
                let start = Instant::now();
                self.desktop.creating = Some((start, name.clone()));
                form.error.clear();
                return Task::perform(
                    async move { service.create_group(&name).await.map(Box::new) },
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
                    return Task::batch([roster, self.choose(i)]);
                }
                return roster;
            }
            _ => {}
        }
        Task::none()
    }
}
