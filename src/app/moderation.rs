use super::*;
use chat_service::{GroupChange, Member, MemberAction};
use desktop::Panel;
use std::time::Instant;

// Keep the exact membership the moderator reviewed, including its membership ID.
pub enum Review {
    Delete(String, Option<Member>),
    Remove(Member),
}

impl App {
    pub fn deletable(&self, i: usize, mid: &str) -> Option<&Entry> {
        let c = self.chats.get(i)?;
        if c.archived || mid.is_empty() {
            return None;
        }
        let e = c.entries.iter().find(|e| e.id == mid && e.can_reply())?;
        if !e.mine
            && (!self.active.caps.group_moderation
                || !c.group
                || matches!(e.author.as_str(), "" | "system" | "0"))
        {
            return None;
        }
        c.details
            .as_ref()
            .map_or(e.mine, |g| g.allows_deletion(&self.active.me.id, &e.author))
            .then_some(e)
    }

    // A topic has its own messages, but removals apply to the entire parent group.
    pub fn removable(&self, i: usize, uid: &str) -> Option<(usize, &Member)> {
        let c = self.chats.get(i)?;
        if !self.active.caps.group_moderation || c.archived || !c.group || uid.is_empty() {
            return None;
        }
        let group = match &c.topic {
            Some(t) => self.chats.iter().position(|p| p.id == t.parent)?,
            None => i,
        };
        let parent = &self.chats[group];
        let g = c.details.as_ref()?;
        let me = &self.active.me.id;
        let target = g.find(uid)?;
        (!parent.archived
            && !parent.admin_busy
            && g.admin(me)
            && g.allows(me, MemberAction::Remove, target))
        .then_some((group, target))
    }

    pub(super) fn review_delete(&mut self, id: Id, i: usize, mid: String, kick: bool) {
        if !self.showing(id, i) {
            return;
        }
        self.fx.menu = None;
        let Some(entry) = self.deletable(i, &mid) else {
            return;
        };
        let member = if kick {
            let Some((_, member)) = self.removable(i, &entry.author) else {
                return;
            };
            Some(member.clone())
        } else {
            None
        };
        self.desktop.panel = Some((
            id,
            Panel::Moderate(i, Box::new(Review::Delete(mid, member))),
            Instant::now(),
        ));
    }

    pub(super) fn review_removal(&mut self, id: Id, i: usize, uid: String) {
        if self.showing(id, i)
            && matches!(&self.desktop.panel, Some((w, Panel::Profile(u) | Panel::Detailed(u, ..), _)) if *w == id && u.id == uid)
            && let Some((_, member)) = self.removable(i, &uid)
        {
            self.desktop.panel = Some((
                id,
                Panel::Moderate(i, Box::new(Review::Remove(member.clone()))),
                Instant::now(),
            ));
        }
    }

    pub fn can_confirm_moderation(&self, i: usize, review: &Review) -> bool {
        let c = &self.chats[i];
        let current = |m: &Member| {
            self.removable(i, &m.user.id)
                .is_some_and(|(_, target)| target == m)
        };
        match review {
            Review::Remove(m) => current(m),
            Review::Delete(mid, kick) => {
                !c.writing
                    && !c.loading
                    && self.deletable(i, mid).is_some_and(|e| {
                        kick.as_ref()
                            .is_none_or(|m| m.user.id == e.author && current(m))
                    })
            }
        }
    }

    pub(super) fn confirm_moderation(&mut self) -> Task<Msg> {
        let Some((id, Panel::Moderate(i, review), _)) = &self.desktop.panel else {
            return Task::none();
        };
        if !self.showing(*id, *i) || !self.can_confirm_moderation(*i, review) {
            return Task::none();
        }
        let Some((_, Panel::Moderate(i, review), _)) = self.desktop.panel.take() else {
            return Task::none();
        };
        match *review {
            Review::Remove(m) => self.remove_member(i, m, false),
            Review::Delete(mid, kick) => {
                let c = &mut self.chats[i];
                c.writing = true;
                c.notice.clear();
                let key = c.id.clone();
                let epoch = self.epoch;
                let service = self.active.service.clone();
                Task::future(async move {
                    let result = service.delete(&key, &mid).await;
                    Msg::Desk(Command::Deleted(epoch, i, mid, kick.map(Box::new), result))
                })
            }
        }
    }

    pub(super) fn deletion_finished(
        &mut self,
        i: usize,
        mid: String,
        kick: Option<Box<Member>>,
        result: Result<(), String>,
    ) -> Task<Msg> {
        let c = &mut self.chats[i];
        c.writing = false;
        if let Err(err) = result {
            c.notice = if kick.is_some() {
                format!("{err} Removal was skipped.")
            } else {
                err
            };
            return Task::none();
        }
        c.deleted(&mid);
        c.regroup();
        if let Some(m) = kick {
            return self.remove_member(i, *m, true);
        }
        Task::none()
    }

    fn remove_member(&mut self, i: usize, m: Member, combined: bool) -> Task<Msg> {
        let Some((group, _)) = self
            .removable(i, &m.user.id)
            .filter(|(_, current)| **current == m)
        else {
            self.chats[i].notice =
                "Message deleted. Removal skipped because the group changed or is busy.".into();
            return Task::none();
        };
        let parent = &mut self.chats[group];
        parent.admin_busy = true;
        let key = parent.id.clone();
        let epoch = self.epoch;
        let service = self.active.service.clone();
        Task::perform(
            async move {
                service
                    .change_group(&key, GroupChange::Member(MemberAction::Remove, m))
                    .await
            },
            move |r| Msg::Desk(Command::Removed(epoch, i, group, combined, r)),
        )
    }

    pub(super) fn removal_finished(
        &mut self,
        i: usize,
        group: usize,
        combined: bool,
        result: Result<(), String>,
    ) -> Task<Msg> {
        self.desktop.shared.clear();
        let parent = &mut self.chats[group];
        parent.admin_busy = false;
        parent.members = None;
        parent.details = None;
        parent.topic_dirty = parent.loading_members;
        self.chats[i].notice = match (combined, result) {
            (true, Err(e)) => format!("Message deleted. Couldn’t confirm removal. {e}"),
            (false, Err(e)) => e,
            (true, Ok(())) => "Message deleted and member removed.".into(),
            (false, Ok(())) => "Member removed from the group.".into(),
        };
        Task::batch([
            self.invalidate_topics(group),
            self.roster(group),
            self.refresh_requests(),
        ])
    }
}
