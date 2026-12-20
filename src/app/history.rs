use super::*;

impl App {
    pub(super) fn refresh(&mut self, i: usize) -> Task<Msg> {
        let c = &mut self.chats[i];
        if c.archived || c.loading || c.writing {
            return Task::none();
        }
        c.loading = true;
        c.notice.clear();
        let id = c.id.clone();
        let service = self.active.service.clone();
        let epoch = self.epoch;
        let cached = if !c.loaded {
            let s = service.clone();
            let key = id.clone();
            Task::perform(async move { s.cached_history(&key).await }, move |v| {
                Msg::Cached(epoch, i, v.unwrap_or_default())
            })
        } else {
            Task::none()
        };
        cached.chain(Task::perform(
            async move { service.history(&id).await },
            move |rows| Msg::History(epoch, i, rows),
        ))
    }

    pub(super) fn cached_history(&mut self, i: usize, rows: Vec<Message>) -> Task<Msg> {
        let c = &mut self.chats[i];
        if !c.archived && !c.loaded && c.loading && c.arrivals.is_empty() {
            let rows = c.history_revisions(rows);
            c.revision += 1;
            c.loaded = true;
            c.snapshot += 1;
            c.inbox_head = InboxHead::Summary(c.entries.pop_back().map(Box::new));
            c.entries = rows
                .into_iter()
                .map(|m| Entry::from_message(m, &self.active.me.id))
                .collect();
            c.regroup();
        }
        Task::none()
    }
    pub(super) fn history_loaded(
        &mut self,
        i: usize,
        result: Result<Vec<Message>, String>,
    ) -> Task<Msg> {
        let c = &mut self.chats[i];
        c.loading = false;
        if c.archived {
            return Task::none();
        }
        match result {
            Ok(mut rows) => {
                for m in &rows {
                    c.acknowledge(m, &self.active.me.id);
                }
                if let Some(f) = &mut c.failure {
                    f.checked = true;
                }
                c.inbox_head = InboxHead::Timeline;
                let tombstones = c
                    .entries
                    .iter()
                    .filter(|m| m.kind == chat_service::MessageKind::Deleted)
                    .cloned()
                    .collect::<Vec<_>>();
                let old_head = c.entries.back().map(|e| e.id.clone());
                let was_loaded = c.loaded;
                let count = rows.len();
                for m in c.arrivals.drain(..) {
                    if !rows.iter().any(|e| e.id == m.id) {
                        rows.push(m)
                    }
                }
                let rows = c.history_revisions(rows);
                let overlap = rows
                    .first()
                    .and_then(|r| c.entries.iter().position(|e| e.id == r.id));
                if !c.loaded || overlap.is_none() || count < PAGE {
                    c.more = count >= PAGE;
                    c.entries.clear();
                } else {
                    c.entries.truncate(overlap.unwrap_or_default());
                }
                if c.updated.is_none() {
                    c.more = count >= PAGE;
                }
                c.page_error = false;
                c.updated = Some(std::time::Instant::now());
                c.snapshot += 1;
                c.revision += 1;
                c.loaded = true;
                c.known = c.entries.iter().map(|m| m.id.clone()).collect();
                for m in rows {
                    if c.known.insert(m.id.clone()) {
                        c.entries
                            .push_back(Entry::from_message(m, &self.active.me.id));
                    }
                }
                for tombstone in tombstones {
                    if !c.known.contains(&tombstone.id)
                        && (!c.more
                            || c.entries
                                .front()
                                .is_some_and(|first| first.timestamp <= tombstone.timestamp))
                    {
                        let position = c
                            .entries
                            .partition_point(|entry| entry.timestamp <= tombstone.timestamp);
                        c.known.insert(tombstone.id.clone());
                        c.entries.insert(position, tombstone);
                    }
                }
                if cfg!(debug_assertions)
                    && std::env::args().any(|s| s == "--local")
                    && std::env::args().any(|s| s == "--preview")
                    && std::env::args().any(|s| s == "--notices")
                {
                    use chat_service::{GroupUpdate as U, MessageKind as K};
                    let target = c.entries.iter().rev().nth(6).map(|e| e.id.clone());
                    for (e, (kind, label)) in c.entries.iter_mut().rev().take(5).zip([
                        (U::Pin(target), "Maya pinned the trail map"),
                        (U::Role, "Alex made Sam an admin"),
                        (U::Role, "Maya made Alex an admin"),
                        (U::Topic, "Sam changed the topic to Weekend hikes"),
                        (U::Topic, "Sam created Trail reports"),
                    ]) {
                        e.kind = K::Update(kind);
                        e.body = label.into();
                        e.expanded = true;
                    }
                }
                c.regroup();
                self.organization
                    .layout_mut(&self.active.me.id)
                    .check(&c.id, c.latest());
                if was_loaded && c.entries.back().map(|m| &m.id) != old_head.as_ref() {
                    c.tail += 1;
                }
                let n = c.entries.len();
                if cfg!(debug_assertions)
                    && std::env::args().any(|s| s == "--preview")
                    && let Some(task) = self.preview_history(i)
                {
                    return task;
                }
                Task::batch([
                    self.read(i),
                    self.seek(i),
                    self.request_details(i, n.saturating_sub(count)..n),
                ])
            }
            Err(e) => {
                if let Some(f) = &mut c.failure {
                    f.checked = false;
                }
                c.arrivals.clear();
                c.notice = e;
                self.seek(i)
            }
        }
    }
    pub(super) fn older(&mut self, epoch: u64, i: usize) -> Task<Msg> {
        let c = &mut self.chats[i];
        if c.paging || c.loading || !c.more || c.entries.is_empty() {
            return Task::none();
        }
        c.paging = true;
        c.page_error = false;
        let cursor = c.entries[0].id.clone();
        let key = cursor.clone();
        let id = c.id.clone();
        let svc = self.active.service.clone();
        Task::perform(async move { svc.older(&id, &key).await }, move |r| {
            Msg::Page(epoch, i, cursor.clone(), r)
        })
    }
    pub(super) fn page_loaded(
        &mut self,
        i: usize,
        cursor: String,
        r: Result<Vec<Message>, String>,
    ) -> Task<Msg> {
        let c = &mut self.chats[i];
        c.paging = false;
        if c.entries.front().is_none_or(|e| e.id != cursor) {
            return self.seek(i);
        }
        match r {
            Ok(rows) => {
                let count = rows.len();
                let previous = c.entries.len();
                for m in &rows {
                    c.acknowledge(m, &self.active.me.id);
                }
                for m in c.history_revisions(rows).into_iter().rev() {
                    if c.known.insert(m.id.clone()) {
                        c.entries
                            .push_front(Entry::from_message(m, &self.active.me.id));
                    }
                }
                c.regroup();
                c.more = count >= PAGE && c.entries.len() > previous;
                c.revision += 1;
                c.snapshot += 1;
                Task::batch([self.seek(i), self.request_details(i, 0..count)])
            }
            Err(_) => {
                c.page_error = true;
                self.seek(i)
            }
        }
    }
}
