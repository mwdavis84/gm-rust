use super::*;
use chat_service::MessageKind as Kind;

impl Entry {
    pub fn notice_group(&self) -> Option<&'static str> {
        use chat_service::{GroupUpdate as Update, Section};
        Some(match &self.kind {
            Kind::Joined => "people joined the group",
            Kind::Removed => "people were removed",
            Kind::Left => "people left the group",
            Kind::Update(Update::Role) => "role changes",
            Kind::Update(Update::Details) => "group changes",
            Kind::Update(Update::Like) => "like icon changes",
            Kind::Update(Update::Topic) => "topic updates",
            Kind::Update(Update::Pin(_)) => "pin updates",
            Kind::PlanNotice(key) if key.0 == Section::Polls => "poll updates",
            _ => return None,
        })
    }
    pub fn can_reply(&self) -> bool {
        self.kind == Kind::Normal
    }
    pub fn invalidate(&mut self) {
        self.version += 1;
        self.height.set([None, None]);
    }
    fn erase(&mut self) {
        self.kind = Kind::Deleted;
        self.edited = None;
        self.other_attachment = false;
        self.body = "Message deleted".into();
        self.place = None;
        self.media = None;
        self.extra_images.clear();
        self.links.clear();
        self.voice_notes.clear();
        self.urls.clear();
        self.mentions.clear();
        self.reactions.clear();
        self.reply = None;
        self.invalidate();
    }
}
impl Chat {
    pub fn last_visible(&self) -> Option<&Entry> {
        self.entries.iter().rev().find(|e| e.span != 0)
    }
    pub fn can_delete(&self) -> bool {
        self.details
            .as_ref()
            .is_none_or(|g| g.self_delete != Some(false))
    }
    pub fn can_post(&self, uid: &str) -> bool {
        if let Some(t) = &self.topic {
            use chat_service::TopicAccess;
            return !self.archived
                && self.details.as_ref().is_some_and(|g| {
                    g.find(uid).is_some()
                        && match t.access {
                            TopicAccess::Admins => g.admin(uid),
                            TopicAccess::Members => true,
                            TopicAccess::Unknown => false,
                        }
                });
        }
        !self.archived
            && self
                .details
                .as_ref()
                .is_none_or(|g| !g.announcement || g.admin(uid))
    }
    pub(super) fn deleted(&mut self, mid: &str) {
        if mid.is_empty() {
            return;
        }
        self.revisions.remove(mid);
        self.erased.insert(mid.to_owned());
        self.pins.deleted(mid);
        self.gallery.refresh();
        if self.reply.as_ref().is_some_and(|r| r.id == mid) {
            self.reply = None
        }
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == mid) {
            entry.erase()
        }
        if let InboxHead::Summary(Some(entry)) = &mut self.inbox_head
            && entry.id == mid
        {
            entry.erase()
        }
        self.revision += 1;
        self.snapshot += 1;
        self.quotes.insert(
            mid.into(),
            chat_service::Reply {
                id: mid.into(),
                text: "Message deleted".into(),
                ..Default::default()
            },
        );
    }
    // Keep every server ID in the deque so hidden notices still work as page
    // cursors. Only the first row in a run has a nonzero measured height.
    pub(super) fn regroup(&mut self) {
        let mut head = None;
        for j in 0..self.entries.len() {
            let e = &self.entries[j];
            if let Kind::Deletion(target) = &e.kind
                && !target.is_empty()
            {
                self.erased.insert(target.clone());
                self.pins.deleted(target);
            }
            if e.kind == Kind::Deleted {
                self.erased.insert(e.id.clone());
                self.pins.deleted(&e.id);
            }
            let collapsible = e.notice_group().is_some();
            if let Some(start) = head
                && (!collapsible
                    || e.notice_group() != self.entries[j - 1].notice_group()
                    || (matches!(e.kind, Kind::PlanNotice(_))
                        && e.kind != self.entries[j - 1].kind)
                    || e.day != self.entries[j - 1].day)
            {
                self.set_span(start, j - start);
                head = None;
            }
            if collapsible {
                if head.is_none() {
                    head = Some(j)
                } else {
                    self.set_span(j, 0)
                }
            } else {
                self.set_span(
                    j,
                    usize::from(!matches!(
                        self.entries[j].kind,
                        Kind::Deletion(_) | Kind::Edit(_)
                    )),
                )
            }
        }
        if let Some(start) = head {
            self.set_span(start, self.entries.len() - start)
        }
        self.apply_revisions();
        if self.erased.is_empty() {
            return;
        }
        if self
            .reply
            .as_ref()
            .is_some_and(|r| self.erased.contains(&r.id))
        {
            self.reply = None
        }
        for entry in &mut self.entries {
            if entry.kind != Kind::Deleted && self.erased.contains(&entry.id) {
                entry.erase()
            }
            if let Some(r) = &mut entry.reply
                && self.erased.contains(&r.id)
            {
                self.quotes.insert(
                    r.id.clone(),
                    chat_service::Reply {
                        id: r.id.clone(),
                        text: "Message deleted".into(),
                        ..Default::default()
                    },
                );
                r.text = "Message deleted".into();
                r.attachment = false;
                r.sender.clear();
                entry.invalidate();
            }
        }
    }
    fn set_span(&mut self, index: usize, n: usize) {
        let e = &mut self.entries[index];
        if e.span != n {
            e.span = n;
            e.invalidate()
        }
    }
    pub(super) fn toggle_events(&mut self, mid: &str) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == mid && e.span > 1) {
            e.expanded = !e.expanded;
            e.invalidate();
            self.revision += 1
        }
    }
}
