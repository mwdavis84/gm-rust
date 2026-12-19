use super::*;

impl App {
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
        if draft.body.trim().is_empty() && draft.images.is_empty() && draft.place.is_none() {
            return Task::none();
        }
        c.writing = true;
        let progress = chat_service::Progress::new(draft.images.len());
        let me = &self.active.me;
        let entry = Entry::from_message(
            Message {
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
        c.reply = None;
        c.draft.clear();
        c.attachments.clear();
        c.pin = None;
        c.mentions.clear();
        c.query = None;
        c.caret.set(None);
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
        let confirmed = c.pending.take().is_none();
        c.revision += 1;
        if confirmed {
            return Task::none();
        }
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
                    if c.reply.is_none() {
                        c.reply = draft.reply;
                    }
                    if c.draft.is_empty() {
                        c.draft = draft.body;
                    } else {
                        let prefix = draft.body.len() + 1;
                        for m in &mut c.mentions {
                            m.range = m.range.start + prefix..m.range.end + prefix;
                        }
                        c.draft = format!("{} {}", draft.body, c.draft);
                    }
                    let mut restored = draft.mentions;
                    restored.append(&mut c.mentions);
                    c.mentions = restored;
                    c.caret.set(None);
                    c.query = None;
                    c.pin = draft.place;
                    let mut merged = draft.images;
                    merged.append(&mut c.attachments);
                    debug_assert!(merged.len() <= MAX_IMAGES);
                    c.attachments = merged;
                }
                c.notice = e;
            }
        }
        Task::none()
    }
}
