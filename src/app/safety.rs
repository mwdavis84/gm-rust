//! Account blocks are separate from group moderation and membership.
use super::*;
use desktop::Panel;
use std::time::Instant;

pub const REPORT: &str =
    "https://support.microsoft.com/en-us/groupme/how-do-i-report-abuse-in-groupme";
#[derive(Clone)]
pub struct Status {
    pub list: Vec<String>,
    pub between: Option<bool>,
}
pub struct Dialog {
    pub person: Option<User>,
    pub status: Option<Result<Status, String>>,
    pub confirm: bool,
}
impl Dialog {
    pub fn blocked(&self) -> Option<bool> {
        let uid = &self.person.as_ref()?.id;
        Some(self.status.as_ref()?.as_ref().ok()?.list.contains(uid))
    }
}
#[derive(Clone)]
pub enum Op {
    Open(Id, Option<User>),
    Loaded(u64, Instant, Result<Status, String>),
    Review(bool),
    Apply,
    Saved(u64, Instant, Result<(), String>),
    Report,
}
impl App {
    pub(super) fn safety(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        let epoch = self.epoch;
        let service = self.active.service.clone();
        match op {
            Report => {
                self.fx.menu = None;
                return self.update(Msg::Url(REPORT.into()));
            }
            Open(id, person) if service.supports_blocks() && self.desktop.block_write.is_none() => {
                if person
                    .as_ref()
                    .is_some_and(|u| u.id.is_empty() || u.id == self.active.me.id)
                {
                    return Task::none();
                }
                let uid = person.as_ref().map(|u| u.id.clone());
                let start = Instant::now();
                self.desktop.panel = Some((
                    id,
                    Panel::Safety(Box::new(Dialog {
                        person,
                        status: None,
                        confirm: false,
                    })),
                    start,
                ));
                return Task::perform(
                    async move {
                        let list = service.blocked_users().await?;
                        let between = if let Some(uid) = uid {
                            service.block_between(&uid).await.ok()
                        } else {
                            None
                        };
                        Ok(Status { list, between })
                    },
                    move |r| Msg::Safety(Loaded(epoch, start, r)),
                );
            }
            Loaded(e, start, r) if epoch == e => {
                if let Some((_, Panel::Safety(f), opened)) = &mut self.desktop.panel
                    && *opened == start
                {
                    f.status = Some(r);
                }
            }
            Review(confirm) if self.desktop.block_write.is_none() => {
                if let Some((_, Panel::Safety(f), _)) = &mut self.desktop.panel
                    && f.blocked().is_some()
                {
                    f.confirm = confirm;
                }
            }
            Apply if self.desktop.block_write.is_none() => {
                if let Some((_, Panel::Safety(f), opened)) = &mut self.desktop.panel
                    && f.confirm
                    && let Some(blocked) = f.blocked()
                    && let Some(user) = &f.person
                {
                    let uid = user.id.clone();
                    let start = *opened;
                    f.confirm = false;
                    self.desktop.block_write = Some(start);
                    return Task::perform(
                        async move { service.set_blocked(&uid, !blocked).await },
                        move |r| Msg::Safety(Saved(epoch, start, r)),
                    );
                }
            }
            Saved(e, start, r) if e == epoch && self.desktop.block_write == Some(start) => {
                self.desktop.block_write = None;
                if let Some((id, Panel::Safety(f), opened)) = &mut self.desktop.panel
                    && *opened == start
                {
                    if let Err(err) = r {
                        f.status = Some(Err(err));
                    } else {
                        let op = Open(*id, f.person.clone());
                        return self.safety(op);
                    }
                } else if let Err(err) = r {
                    self.status = err;
                }
            }
            _ => {}
        }
        Task::none()
    }
}
