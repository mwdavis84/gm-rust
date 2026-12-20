//! Message search is a snapshot. Older pages do not move the active timeline.
use super::*;
use desktop::Panel;
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub enum Field {
    Text,
    Sender,
    Date,
}
#[derive(Clone, Copy)]
pub enum Flag {
    Mention,
    Attachment,
    Link,
}
#[derive(Clone)]
pub enum Edit {
    Open(Id),
    Input(Field, String),
    Toggle(Flag),
    Scope,
    Run,
    Older,
    Cancel,
    Page(u64, u64, Result<Vec<Message>, String>),
    Jump(usize, String),
}

#[derive(Default)]
pub struct Search {
    pub chat: Option<usize>,
    pub text: String,
    pub sender: String,
    pub date: String,
    pub mention: bool,
    pub attachment: bool,
    pub link: bool,
    pub hits: Vec<Hit>,
    pub status: String,
    pub scanning: bool,
    pub more: bool,
    pub generation: u64,
    cursor: Option<String>,
    seen: HashSet<String>,
    removed: HashSet<String>,
    oldest: Option<i64>,
    count: usize,
    pages: usize,
}
pub struct Hit {
    pub chat: usize,
    pub mid: String,
    pub context: String,
    pub snippet: [String; 3],
    time: i64,
}

fn snippet(body: &str, query: &str) -> Option<[String; 3]> {
    let body = body.replace(['\n', '\r'], " ");
    if query.is_empty() {
        return Some([
            body.chars().take(110).collect(),
            String::new(),
            String::new(),
        ]);
    }
    let lower = body.to_lowercase();
    let start = lower.find(query)?;
    // Case conversion can change UTF-8 byte lengths. Map the match back to source characters.
    let mut pos = 0;
    let mut first = None;
    let mut end = body.len();
    for (i, c) in body.char_indices() {
        pos += c.to_lowercase().map(char::len_utf8).sum::<usize>();
        if pos > start && first.is_none() {
            first = Some(i);
        }
        if pos >= start + query.len() {
            end = i + c.len_utf8();
            break;
        }
    }
    let first = first?;
    let from = body[..first]
        .char_indices()
        .rev()
        .nth(21)
        .map_or(0, |(i, _)| i);
    Some([
        format!("{}{}", if from > 0 { "…" } else { "" }, &body[from..first]),
        body[first..end].chars().take(100).collect(),
        body[end..].chars().take(85).collect(),
    ])
}

impl Search {
    fn reset(&mut self) {
        self.scanning = false;
        self.more = false;
        self.cursor = None;
        self.seen.clear();
        self.removed.clear();
        self.count = 0;
        self.oldest = None;
        self.hits.clear();
        self.status.clear();
    }
    fn scan<'a>(&mut self, i: usize, chat: &Chat, entries: impl Iterator<Item = &'a Entry>) {
        let text = self.text.trim().to_lowercase();
        let sender = self.sender.trim().to_lowercase();
        let date = crate::regional::REGION.parse_day(&self.date);
        for e in entries {
            if self.chat.is_some() && !self.seen.insert(e.id.clone()) {
                continue;
            }
            self.count += 1;
            self.oldest = Some(self.oldest.unwrap_or(e.timestamp).min(e.timestamp));
            if chat.erased.contains(&e.id)
                || self.removed.contains(&e.id)
                || e.span == 0
                || matches!(
                    e.kind,
                    chat_service::MessageKind::Deleted
                        | chat_service::MessageKind::Deletion(_)
                        | chat_service::MessageKind::Edit(_)
                        | chat_service::MessageKind::Joined
                        | chat_service::MessageKind::Left
                        | chat_service::MessageKind::Removed
                )
                || self.mention && e.mentions.is_empty()
                || self.attachment
                    && e.media.is_none()
                    && e.extra_images.is_empty()
                    && !e.other_attachment
                || self.link && e.links.is_empty() && e.urls.is_empty()
                || !sender.is_empty() && !e.name.to_lowercase().contains(&sender)
                || date.is_some_and(|d| {
                    DateTime::from_timestamp(e.timestamp, 0)
                        .map(|t| t.with_timezone(&Local).date_naive())
                        != Some(d)
                })
            {
                continue;
            }
            if let Some(mut line) = snippet(&e.body, &text) {
                if e.body.trim().is_empty() {
                    line[0] = e.brief();
                }
                self.hits.push(Hit {
                    chat: i,
                    mid: e.id.clone(),
                    context: format!("{} · {} · {} {}", chat.name, e.name, e.day, e.time),
                    snippet: line,
                    time: e.timestamp,
                });
            }
        }
    }
    fn loaded(&mut self, chats: &[Chat]) {
        for (i, c) in chats.iter().enumerate() {
            if c.archived || self.chat.is_some_and(|j| j != i) {
                continue;
            }
            if let InboxHead::Summary(Some(head)) = &c.inbox_head
                && !c.entries.iter().any(|e| e.id == head.id)
            {
                self.scan(i, c, std::iter::once(head.as_ref()));
            }
            self.scan(i, c, c.entries.iter().rev());
            if self.chat.is_some() {
                self.cursor = c.entries.front().map(|e| e.id.clone());
                self.more = c.loaded && c.more && self.cursor.is_some();
            }
        }

        self.summary();
    }
    fn summary(&mut self) {
        self.hits.sort_by_key(|h| std::cmp::Reverse(h.time));
        let since = self
            .oldest
            .and_then(|t| DateTime::from_timestamp(t, 0))
            .map(|t| crate::regional::REGION.date(t.with_timezone(&Local).date_naive()))
            .unwrap_or_default();
        self.status = if self.count == 0 {
            "No messages loaded".into()
        } else {
            format!(
                "{} matches in {} messages · Oldest {}",
                self.hits.len(),
                self.count,
                since
            )
        };
    }
}

impl Chat {
    pub fn is_erased(&self, mid: &str) -> bool {
        self.erased.contains(mid)
    }
}

impl App {
    pub(super) fn search_rail(&mut self, query: String) -> Task<Msg> {
        self.search = query;
        self.desktop.expand_chats = false;
        self.desktop.rail_results = None;
        self.desktop.rail_serial += 1;
        let scroll = self.sidebar.jump(0.);
        if self.search.trim().is_empty() {
            return scroll;
        }
        let epoch = self.epoch;
        let serial = self.desktop.rail_serial;
        Task::batch([
            scroll,
            Task::perform(
                tokio::time::sleep(std::time::Duration::from_millis(180)),
                move |_| Msg::SearchLoaded(epoch, serial),
            ),
        ])
    }
    pub(super) fn search_loaded(&mut self, epoch: u64, serial: u64) {
        if epoch != self.epoch
            || serial != self.desktop.rail_serial
            || self.search.trim().is_empty()
        {
            return;
        }
        let mut results = Box::new(Search {
            text: self.search.clone(),
            generation: serial,
            ..Default::default()
        });
        results.loaded(&self.chats);
        self.desktop.rail_results = Some(results);
    }
    pub(super) fn message_search(&mut self, edit: Edit) -> Task<Msg> {
        use Edit::*;
        if let Open(id) = edit {
            if self.desktop.panel.is_some()
                || self.confirm_logout
                || self.layers.open(id)
                || self.picker.is_some()
            {
                return Task::none();
            }
            if id == self.main && !self.search.trim().is_empty() {
                let mut results = Box::new(Search {
                    text: self.search.clone(),
                    ..Default::default()
                });
                self.desktop.search_serial += 1;
                results.generation = self.desktop.search_serial;
                results.loaded(&self.chats);
                self.desktop.panel = Some((id, Panel::Search(results), std::time::Instant::now()));
                return operation::focus("message-query");
            }
            let chat = self.showing(id, self.index(id)).then(|| self.index(id));
            self.desktop.panel = Some((
                id,
                Panel::Search(Box::new(Search {
                    chat,
                    ..Default::default()
                })),
                std::time::Instant::now(),
            ));
            return operation::focus("message-query");
        }
        let Some((id, Panel::Search(s), _)) = &mut self.desktop.panel else {
            return Task::none();
        };
        let id = *id;
        if let Jump(i, mid) = edit {
            if !s.hits.iter().any(|h| h.chat == i && h.mid == mid) || self.chats[i].archived {
                return Task::none();
            }
            // A successful older search can retry an earlier timeline page failure.
            if !self.chats[i].known.contains(&mid) {
                self.chats[i].page_error = false;
            }
            self.desktop.panel = None;
            if !self.showing(id, i) {
                if id != self.main {
                    return Task::none();
                }
                return self.update(Msg::SelectResult(i, mid));
            }
            return self.desktop_action(Command::Jump(id, i, mid));
        }
        match edit {
            Input(f, value) => {
                *match f {
                    Field::Text => &mut s.text,
                    Field::Sender => &mut s.sender,
                    Field::Date => &mut s.date,
                } = value;
                s.reset();
            }
            Toggle(f) => {
                let b = match f {
                    Flag::Mention => &mut s.mention,
                    Flag::Attachment => &mut s.attachment,
                    Flag::Link => &mut s.link,
                };
                *b = !*b;
                s.reset();
            }
            Scope if id == self.main && self.desktop.open => {
                s.chat = if s.chat.is_some() {
                    None
                } else {
                    Some(self.current)
                };
                s.reset();
            }
            Run => {
                s.reset();
                if !s.date.trim().is_empty() && crate::regional::REGION.parse_day(&s.date).is_none()
                {
                    s.status = format!(
                        "Use a date like {}",
                        crate::regional::REGION.date(Local::now().date_naive())
                    );
                    return Task::none();
                }
                self.desktop.search_serial += 1;
                s.generation = self.desktop.search_serial;
                s.loaded(&self.chats);
                return operation::scroll_to("message-results", AbsoluteOffset { x: 0., y: 0. });
            }
            Cancel => {
                s.scanning = false;
                s.summary();
                s.status.push_str(" · Stopped");
            }
            Older if s.more && !s.scanning => {
                s.scanning = true;
                s.pages = 0;
            }
            Page(epoch, serial, result)
                if epoch == self.epoch && serial == s.generation && s.scanning =>
            {
                let Some(i) = s.chat else { return Task::none() };
                let Ok(page) = result else {
                    s.scanning = false;
                    s.status = "Could not load older messages. Try again.".into();
                    return Task::none();
                };
                let count = s.count;
                let hits = s.hits.len();
                let cursor = page.first().map(|m| m.id.clone());
                let rows = page
                    .into_iter()
                    .map(|m| Entry::from_message(m, &self.active.me.id))
                    .collect::<Vec<_>>();
                // Search pages are separate from Chat::regroup. A deletion can
                // refer to an earlier page that has not arrived yet.
                for row in &rows {
                    match &row.kind {
                        chat_service::MessageKind::Deletion(target) => {
                            s.removed.insert(target.clone());
                        }
                        chat_service::MessageKind::Deleted => {
                            s.removed.insert(row.id.clone());
                        }
                        _ => {}
                    }
                }
                s.hits.retain(|h| !s.removed.contains(&h.mid));
                s.scan(i, &self.chats[i], rows.iter().rev());
                s.pages += 1;
                s.more = rows.len() >= PAGE && s.count > count && cursor != s.cursor;
                s.cursor = cursor;
                s.summary();
                if !s.more || s.hits.len() > hits || s.pages >= 10 {
                    s.scanning = false;
                }
            }
            _ => return Task::none(),
        }
        if s.scanning
            && let (Some(i), Some(cursor)) = (s.chat, s.cursor.clone())
        {
            self.desktop.search_serial += 1;
            let serial = self.desktop.search_serial;
            s.generation = serial;
            let key = self.chats[i].id.clone();
            let svc = self.active.service.clone();
            let epoch = self.epoch;
            return Task::perform(async move { svc.older(&key, &cursor).await }, move |r| {
                Msg::FindMessage(Page(epoch, serial, r))
            });
        }
        Task::none()
    }
}
