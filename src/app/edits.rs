use super::*;
use chat_service::MessageKind as K;

impl Entry {
    pub(super) fn revise(&mut self, update: &Message) {
        if self.kind != K::Normal || self.edited >= update.edited {
            return;
        }
        self.edited = update.edited;
        self.body.clone_from(&update.body);
        self.urls = crate::ui::urls(&self.body);
        self.mentions.clone_from(&update.mentions);
        self.links.clone_from(&update.links);
        // Caption-only revisions may omit the original media and reply.
        if update.media.is_some() {
            self.media.clone_from(&update.media);
            self.extra_images.clone_from(&update.extra_images);
        }
        if update.place.is_some() {
            self.place.clone_from(&update.place);
        }
        self.invalidate();
    }
}

impl Chat {
    fn remember_edit(&mut self, m: Message) -> Option<String> {
        let target = match &m.kind {
            K::Edit(mid) => mid,
            K::Normal => &m.id,
            _ => return None,
        };
        if target.is_empty()
            || self.erased.contains(target)
            || m.edited.is_none()
            || self
                .revisions
                .get(target)
                .is_some_and(|prev| prev.edited >= m.edited)
        {
            return None;
        }
        let mid = target.clone();
        self.revisions.insert(mid.clone(), m);
        Some(mid)
    }

    pub(super) fn receive_edit(&mut self, m: Message) {
        let Some(mid) = self.remember_edit(m) else {
            return;
        };
        let update = &self.revisions[&mid];
        for entry in &mut self.entries {
            if entry.id == mid {
                entry.revise(update);
            } else if entry.reply.as_ref().is_some_and(|r| r.id == mid) {
                entry.invalidate();
            }
        }
        if let InboxHead::Summary(Some(e)) = &mut self.inbox_head
            && e.id == mid
        {
            e.revise(update);
        }
        self.quotes.remove(&mid);
        self.revision += 1;
    }

    // Collect revisions before building entries, independent of page order.
    // Keep a zero-height cursor only when a full page starts with an edit.
    pub(super) fn history_revisions(&mut self, mut rows: Vec<Message>) -> Vec<Message> {
        let full = rows.len() >= PAGE;
        let mut first = true;
        rows.retain_mut(|m| {
            let cursor = std::mem::take(&mut first) && full;
            if m.edited.is_some() {
                self.remember_edit(m.clone());
            }
            if matches!(m.kind, K::Edit(_)) {
                if cursor {
                    m.tombstone();
                    m.kind = K::Edit(String::new());
                }
                return cursor;
            }
            true
        });
        rows
    }

    pub(super) fn apply_latest_revision(&mut self) {
        if let Some(e) = self.entries.back_mut()
            && let Some(m) = self.revisions.get(&e.id)
        {
            e.revise(m);
        }
    }

    pub(super) fn apply_revisions(&mut self) {
        self.revisions.retain(|mid, _| !self.erased.contains(mid));
        if !self.revisions.is_empty() {
            for e in &mut self.entries {
                if let Some(m) = self.revisions.get(&e.id) {
                    e.revise(m);
                }
            }
        }
    }
}

pub struct Correction {
    pub mid: Option<String>,
    pub edit: chat_service::MessageEdit,
    pub caret: compose::Caret,
    pub saving: bool,
    pub error: String,
}

#[derive(Clone)]
pub enum Op {
    Open(Id, Option<String>),
    Input(String),
    Save(Id),
    Cancel(Id),
    Saved(u64, Id, String, Result<Box<Message>, String>),
}

impl App {
    pub fn can_correct(&self, i: usize, mid: &str) -> bool {
        let c = &self.chats[i];
        let me = &self.active.me.id;
        self.active.caps.send
            && self.active.service.supports_edits(!c.group)
            && c.topic.is_none()
            && c.can_post(me)
            && c.entries.iter().any(|e| {
                e.id == mid
                    && e.mine
                    && e.can_reply()
                    && !e.other_attachment
                    && chat_service::edit_allowed(
                        e.timestamp,
                        chrono::Utc::now().timestamp(),
                        c.group
                            && c.details
                                .as_ref()
                                .is_some_and(|g| g.announcement && g.admin(me)),
                    )
            })
    }

    pub(super) fn correct(&mut self, i: usize, op: Op) -> Task<Msg> {
        if let Op::Saved(epoch, ..) = &op
            && *epoch != self.epoch
        {
            return Task::none();
        }
        let c = &mut self.chats[i];
        match op {
            Op::Open(id, mid) if !c.writing && c.correction.is_none() => {
                self.fx.menu = None;
                let (body, mentions) = if let Some(mid) = &mid {
                    if !self.can_correct(i, mid) {
                        return Task::none();
                    }
                    let e = self.chats[i].entries.iter().find(|e| &e.id == mid).unwrap();
                    (e.body.clone(), e.mentions.clone())
                } else if let Some(f) = &c.failure
                    && !f.discarding
                    && !f.progress.uncertain()
                {
                    (f.draft.body.clone(), f.draft.mentions.clone())
                } else {
                    return Task::none();
                };
                self.chats[i].correction = Some(Correction {
                    mid,
                    edit: chat_service::MessageEdit {
                        original: body.clone(),
                        body,
                        mentions,
                    },
                    caret: Default::default(),
                    saving: false,
                    error: String::new(),
                });
                return operation::focus(format!("correct-{id:?}"));
            }
            Op::Input(value) => {
                if let Some(form) = &mut c.correction
                    && !form.saving
                {
                    track_edit(&form.edit.body, &value, &mut form.edit.mentions);
                    form.edit.body = value;
                    form.error.clear();
                }
            }
            Op::Cancel(id) if c.correction.as_ref().is_some_and(|f| !f.saving) => {
                c.correction = None;
                return focus_at(i, id != self.main, compose::Display::new(&c.draft).len());
            }
            Op::Save(id) if !c.writing => {
                let Some(form) = &mut c.correction else {
                    return Task::none();
                };
                if form.saving {
                    return Task::none();
                }
                if chat_service::message_len(&form.edit.body) > chat_service::MESSAGE_LIMIT
                    || form.edit.body.trim().is_empty()
                        && (form.mid.is_some()
                            || c.failure.as_ref().is_none_or(|f| {
                                f.draft.images.is_empty() && f.draft.place.is_none()
                            }))
                {
                    form.error = "Enter up to 1,000 characters.".into();
                    return Task::none();
                }
                let Some(mid) = form.mid.clone() else {
                    if let Some(f) = &mut c.failure {
                        f.draft.body.clone_from(&form.edit.body);
                        f.draft.mentions.clone_from(&form.edit.mentions);
                    }
                    return self.correct(i, Op::Cancel(id));
                };
                let edit = form.edit.clone();
                if !self.can_correct(i, &mid)
                    || !self.chats[i]
                        .entries
                        .iter()
                        .any(|m| m.id == mid && m.body == edit.original)
                {
                    self.chats[i].correction.as_mut().unwrap().error =
                        "Message changed or the edit window closed.".into();
                    return Task::none();
                }
                if edit.body == edit.original {
                    return self.correct(i, Op::Cancel(id));
                }
                let c = &mut self.chats[i];
                c.correction.as_mut().unwrap().saving = true;
                c.writing = true;
                let service = self.active.service.clone();
                let key = c.id.clone();
                let epoch = self.epoch;
                let target = mid.clone();
                return Task::perform(
                    async move { service.edit_message(&key, &target, edit).await },
                    move |r| Msg::Correct(i, Op::Saved(epoch, id, mid.clone(), r.map(Box::new))),
                );
            }
            Op::Saved(_, id, mid, result) => {
                let Some(form) = &mut c.correction else {
                    return Task::none();
                };
                if !form.saving || form.mid.as_ref() != Some(&mid) {
                    return Task::none();
                }
                c.writing = false;
                form.saving = false;
                match result {
                    Ok(m)
                        if m.id == mid
                            && m.author.id == self.active.me.id
                            && m.edited.is_some() =>
                    {
                        c.receive_edit(*m);
                        c.correction = None;
                        if self.showing(id, i) {
                            return focus_at(
                                i,
                                id != self.main,
                                compose::Display::new(&self.chats[i].draft).len(),
                            );
                        }
                    }
                    Ok(_) => form.error = "Could not confirm this edit.".into(),
                    Err(e) => form.error = e,
                }
            }
            _ => {}
        }
        Task::none()
    }
}
