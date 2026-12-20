use super::*;

pub struct Failure {
    pub draft: Draft,
    pub progress: chat_service::Progress,
    pub reason: String,
    pub checked: bool,
    pub discarding: bool,
}

#[derive(Clone, Copy)]
pub enum Op {
    Check,
    Retry,
    Discard,
    Cancel,
    Confirm,
}

impl Chat {
    pub(super) fn acknowledge(&mut self, m: &Message, me: &str) {
        if m.author.id != me {
            return;
        }
        if let Some(p) = &self.pending
            && p.progress.matches(m)
        {
            p.progress.resolve();
            self.pending = None;
            self.revision += 1;
        }
        if let Some(f) = &self.failure
            && f.progress.matches(m)
        {
            f.progress.resolve();
            self.failure = None;
            if self.correction.as_ref().is_some_and(|e| e.mid.is_none()) {
                self.correction = None;
            }
            self.revision += 1;
        }
    }
}

impl App {
    pub(super) fn recover(&mut self, i: usize, op: Op) -> Task<Msg> {
        let c = &mut self.chats[i];
        if c.writing || c.loading || c.archived || c.correction.is_some() {
            return Task::none();
        }
        let Some(f) = &mut c.failure else {
            return Task::none();
        };
        match op {
            Op::Check => {
                f.checked = false;
                return self.refresh(i);
            }
            Op::Discard => f.discarding = true,
            Op::Cancel => f.discarding = false,
            Op::Confirm if f.discarding => c.failure = None,
            Op::Retry
                if !f.discarding
                    && (!f.progress.uncertain() || f.checked)
                    && self.active.caps.send
                    && c.can_post(&self.active.me.id) =>
            {
                let failed = c.failure.take().unwrap();
                let progress = chat_service::Progress::new(failed.draft.images.len());
                if failed.progress.uncertain()
                    && let Some(guid) = failed.progress.guid()
                {
                    progress.set_guid(guid.to_owned());
                }
                return self.submit(i, failed.draft, progress);
            }
            _ => {}
        }
        Task::none()
    }

    pub(super) fn write(&mut self, i: usize, like: Option<(String, Icon)>) -> Task<Msg> {
        let c = &mut self.chats[i];
        if c.loading || c.writing {
            return Task::none();
        }
        let id = c.id.clone();
        let service = self.active.service.clone();
        let epoch = self.epoch;
        let draft = Draft {
            place: c.pin.clone(),
            reply: c.reply.clone(),
            body: c.draft.clone(),
            images: c.attachments.clone(),
            mentions: c.mentions.clone(),
        };
        c.notice.clear();
        if let Some((message, icon)) = like {
            let Some(m) = c.entries.iter().find(|m| m.id == message) else {
                return Task::none();
            };
            let next = (!m.reactions.iter().any(|r| r.mine && r.icon == icon)).then_some(icon);
            c.writing = true;
            let mid = message.clone();
            let value = next.clone();
            return Task::perform(
                async move { service.react(&id, &mid, value).await },
                move |res| Msg::Reacted(epoch, i, message.clone(), next.clone(), res),
            );
        }
        if c.failure.is_some()
            || c.correction.is_some()
            || chat_service::message_len(&draft.body) > chat_service::MESSAGE_LIMIT
            || draft.body.trim().is_empty() && draft.images.is_empty() && draft.place.is_none()
        {
            return Task::none();
        }
        let progress = chat_service::Progress::new(draft.images.len());
        c.reply = None;
        c.draft.clear();
        c.attachments.clear();
        c.pin = None;
        c.mentions.clear();
        c.query = None;
        c.caret.set(None);
        self.submit(i, draft, progress)
    }

    fn submit(&mut self, i: usize, draft: Draft, progress: chat_service::Progress) -> Task<Msg> {
        let c = &mut self.chats[i];
        c.writing = true;
        c.notice.clear();
        let id = c.id.clone();
        let service = self.active.service.clone();
        let epoch = self.epoch;
        let me = &self.active.me;
        let entry = Entry::from_message(
            Message {
                edited: None,
                source_guid: None,
                id: String::new(),
                body: draft.body.clone(),
                timestamp: chrono::Utc::now().timestamp(),
                author: me.clone(),
                kind: chat_service::MessageKind::Normal,
                mentions: draft.mentions.clone(),
                reply: draft.reply.clone(),
                media: draft.images.first().cloned(),
                extra_images: draft.images.iter().skip(1).cloned().collect(),
                links: vec![],
                voice_notes: vec![],
                reactions: vec![],
                place: draft.place.clone(),
                other_attachment: false,
            },
            &me.id,
        );
        c.pending = Some(Pending {
            entry,
            progress: progress.clone(),
            started: std::time::Instant::now(),
        });
        c.tail += 1;
        c.revision += 1;
        c.sending = Some(draft.clone());
        for window in std::iter::once(self.main).chain(self.windows.keys().copied()) {
            if self.showing(window, i) {
                self.desktop.seeking.remove(&window);
                self.fx.jump(window, None);
            }
        }
        Task::perform(
            async move { service.send_with_progress(&id, draft, progress).await },
            move |r| Msg::Written(epoch, i, r.map(Box::new)),
        )
    }

    pub(super) fn react(&mut self, i: usize, message: String, icon: Icon) -> Task<Msg> {
        self.fx.menu = None;
        let window = self
            .picker
            .as_ref()
            .map(|p| p.0)
            .or_else(|| {
                self.windows
                    .iter()
                    .find(|(w, j)| **j == i && !self.fx.unfocused.contains(w))
                    .map(|(w, _)| *w)
            })
            .unwrap_or(self.main);
        let c = &self.chats[i];
        if !c.writing
            && !c.loading
            && c.entries
                .iter()
                .any(|m| m.id == message && !m.reactions.iter().any(|r| r.mine && r.icon == icon))
        {
            self.fx.burst = Some((
                window,
                self.fx.point(window),
                icon.clone(),
                std::time::Instant::now(),
            ));
        }
        self.fx.hover = None;
        self.picker = None;
        self.write(i, Some((message, icon)))
    }
    pub(super) fn reaction_written(
        &mut self,
        i: usize,
        id: String,
        next: Option<Icon>,
        result: Result<(), String>,
    ) -> Task<Msg> {
        let c = &mut self.chats[i];
        c.writing = false;
        match result {
            Ok(()) => {
                if let Some(m) = c.entries.iter_mut().find(|m| m.id == id) {
                    replace_reaction(&mut m.reactions, next, &self.active.me.id);
                    m.version += 1;
                    m.height.set([None, None]);
                    c.revision += 1;
                }
            }
            Err(e) => c.notice = e,
        }
        Task::none()
    }
    pub(super) fn message_written(
        &mut self,
        i: usize,
        result: Result<Box<Message>, String>,
    ) -> Task<Msg> {
        let c = &mut self.chats[i];
        c.writing = false;
        let sent = c.sending.take();
        let pending = c.pending.take();
        c.revision += 1;
        let Some(pending) = pending else {
            return Task::none();
        };
        match result {
            Ok(m) => {
                for id in std::iter::once(self.main).chain(self.windows.keys().copied()) {
                    if self.showing(id, i) {
                        self.desktop.seeking.remove(&id);
                        self.fx.jump(id, None)
                    }
                }
                return self.arrival(i, *m);
            }
            Err(e) => {
                if let Some(draft) = sent {
                    c.failure = Some(Failure {
                        draft,
                        progress: pending.progress,
                        reason: e,
                        checked: false,
                        discarding: false,
                    });
                }
            }
        }
        Task::none()
    }
}
