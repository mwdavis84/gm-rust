use super::*;
#[derive(Clone)]
pub struct Entry {
    pub edited: Option<chat_service::Revision>,
    pub place: Option<chat_service::Place>,
    pub other_attachment: bool,
    pub kind: chat_service::MessageKind,
    pub span: usize,
    pub expanded: bool,
    pub reply: Option<chat_service::Reply>,
    pub author: String,
    pub timestamp: i64,
    pub urls: Vec<String>,
    pub links: Vec<chat_service::LinkPreview>,
    pub voice_notes: Vec<chat_service::VoiceNote>,
    pub id: String,
    pub mine: bool,
    pub name: String,
    pub time: String,
    pub day: String,
    pub body: String,
    pub media: Option<Media>,
    pub photo: Option<String>,
    pub extra_images: Vec<Media>,
    pub mentions: Vec<Mention>,
    pub reactions: Vec<Reaction>,
    pub height: crate::virtual_list::Measure,
    pub version: u64,
}
impl Entry {
    /// The text "Copy message" places on the clipboard.
    pub fn menu_text(&self) -> String {
        if self.body.trim().is_empty()
            && let Some(pin) = &self.place
        {
            return pin.coordinates();
        }
        if !self.body.is_empty() {
            return self.body.clone();
        }
        if !self.voice_notes.is_empty() {
            return "Voice note".into();
        }
        match &self.media {
            Some(Media::Remote(url) | Media::Video { url, .. }) => url.clone(),
            _ => "Image".into(),
        }
    }
    pub fn from_message(m: Message, me: &str) -> Self {
        let mine = m.author.id == me;
        let (time, day) = DateTime::from_timestamp(m.timestamp, 0)
            .map(|t| {
                let t = t.with_timezone(&Local);
                let day = match (Local::now().date_naive() - t.date_naive()).num_days() {
                    0 => "Today".into(),
                    1 => "Yesterday".into(),
                    _ => crate::regional::REGION.date(t.date_naive()),
                };
                (crate::regional::REGION.time(t.time()), day)
            })
            .unwrap_or_default();
        Self {
            edited: m.edited,
            kind: m.kind,
            place: m.place,
            other_attachment: m.other_attachment,
            span: 1,
            expanded: false,
            reply: m.reply,
            author: m.author.id,
            timestamp: m.timestamp,
            urls: crate::ui::urls(&m.body),
            links: m.links,
            voice_notes: m.voice_notes,
            id: m.id,
            mine,
            name: if mine { "You".into() } else { m.author.name },
            time,
            day,
            body: m.body,
            media: m.media,
            photo: m.author.photo,
            extra_images: m.extra_images,
            reactions: m.reactions,
            mentions: m.mentions,
            height: Default::default(),
            version: 0,
        }
    }
}

pub struct Pending {
    pub entry: Entry,
    pub progress: chat_service::Progress,
    pub started: std::time::Instant,
}
// A disk page can be older than the inbox, or belong to a now-empty chat.
// Keep the inbox head until history or a live message supplies current data.
#[derive(Default)]
pub(super) enum InboxHead {
    #[default]
    Timeline,
    Summary(Option<Box<Entry>>),
}

#[derive(Default)]
pub struct Chat {
    pub(super) revisions: HashMap<String, Message>,
    pub topic: Option<chat_service::Topic>,
    pub(super) topic_dirty: bool,
    pub(super) inbox_head: InboxHead,
    pub pending: Option<Pending>,
    pub failure: Option<sending::Failure>,
    pub correction: Option<edits::Correction>,
    pub reviews: std::collections::VecDeque<crate::prepare::Review>,
    pub rendering: bool,
    pub edit_error: String,
    pub board: planning::Board,
    pub pins: message_pins::Pins,
    pub admin_busy: bool,
    pub details: Option<chat_service::GroupInfo>,
    pub archived: bool,
    pub(super) erased: std::collections::HashSet<String>,
    pub peer: Option<String>,
    pub reply: Option<chat_service::Reply>,
    pub quoting: std::collections::HashSet<String>,
    pub quotes: HashMap<String, chat_service::Reply>,
    pub tail: u64,
    pub snapshot: u64,
    pub(super) bump: u64,
    pub(super) created_here: Option<i64>,
    pub(super) arrivals: Vec<Message>,
    pub(super) last_read: Option<String>,
    pub(super) notice_generation: u64,
    pub(super) has_notices: bool,
    pub id: String,
    pub name: String,
    pub(super) search_key: String,
    pub revision: u64,
    pub subtitle: String,
    pub presence: presence::Presence,
    pub group: bool,
    pub avatar: Option<&'static [u8]>,
    pub photo: Option<String>,
    pub default_reaction: Icon,
    pub paging: bool,
    pub more: bool,
    pub page_error: bool,
    pub entries: std::collections::VecDeque<Entry>,
    pub known: std::collections::HashSet<String>,
    pub unread: u32,
    pub boundary: Option<String>,
    pub reminder: Option<String>,
    pub draft: String,
    pub pin: Option<chat_service::Place>,
    pub attachments: Vec<Media>,
    pub preparing: usize,
    pub mentions: Vec<Mention>,
    pub query: Option<std::ops::Range<usize>>,
    pub members: Option<Vec<User>>,
    pub loading_members: bool,
    pub suggestion: usize,
    pub caret: compose::Caret,
    pub gallery: viewer::Gallery,
    pub loading: bool,
    pub notice: String,
    pub writing: bool,
    pub(super) sending: Option<Draft>,
    pub loaded: bool,
    pub(super) updated: Option<std::time::Instant>,
}
impl Chat {
    pub fn matches_search(&self, term: &str) -> bool {
        term.is_empty() || self.search_key.contains(term)
    }
    pub(super) fn latest(&self) -> Option<&Entry> {
        match &self.inbox_head {
            InboxHead::Timeline => self.entries.back(),
            InboxHead::Summary(entry) => entry.as_deref(),
        }
    }

    pub fn inbox_preview(&self) -> Option<&Entry> {
        self.pending
            .as_ref()
            .map(|p| &p.entry)
            .or_else(|| match &self.inbox_head {
                InboxHead::Timeline => self.last_visible(),
                InboxHead::Summary(entry) => entry.as_deref(),
            })
    }

    pub(super) fn set_boundary(&mut self, mid: Option<String>) {
        if self.boundary == mid {
            return;
        }
        for m in self.boundary.iter().chain(mid.iter()) {
            if let Some(e) = self.entries.iter().find(|e| &e.id == m) {
                e.height.set([None, None]);
            }
        }
        self.boundary = mid;
        self.revision += 1;
    }
    pub(super) fn from_info(c: Conversation, me: &str) -> Self {
        let subtitle = match &c.kind {
            Kind::Topic(t) => {
                if t.access == chat_service::TopicAccess::Admins {
                    "Announcement topic".into()
                } else {
                    "Group topic".into()
                }
            }
            Kind::Direct => "Direct message".into(),
            Kind::Group { members: Some(1) } => "1 member".into(),
            Kind::Group { members: Some(n) } if *n > 0 => format!("{n} members"),
            Kind::Group { .. } => "Group".into(),
        };
        Self {
            peer: c.peer,
            id: c.id,
            search_key: c.name.to_lowercase(),
            name: c.name,
            group: c.kind != Kind::Direct,
            topic: if let Kind::Topic(t) = c.kind {
                Some(t)
            } else {
                None
            },
            avatar: c.avatar,
            photo: c.photo,
            default_reaction: c.default_reaction,
            subtitle,
            unread: c.unread,
            entries: c
                .latest
                .into_iter()
                .map(|m| Entry::from_message(m, me))
                .collect(),
            ..Self::default()
        }
    }
}

impl Chat {
    pub fn duplicate_draft(&self) -> bool {
        if self.attachments.is_empty()
            && self.pin.is_none()
            && !self.draft.is_empty()
            && self
                .last_visible()
                .is_some_and(|e| e.mine && e.body == self.draft && e.media.is_none())
        {
            return true;
        }
        // Compare stable keys or small samples, never scan large files per frame.
        self.attachments.iter().enumerate().any(|(j, m)| {
            self.attachments[..j].iter().any(|other| match (m, other) {
                (Media::Encoded(a, _), Media::Encoded(b, _))
                | (Media::Remote(a), Media::Remote(b)) => a == b,
                (
                    Media::File {
                        name: a, size: x, ..
                    },
                    Media::File {
                        name: b, size: y, ..
                    },
                ) => a == b && x == y,
                (Media::Clip(a, _), Media::Clip(b, _)) => {
                    a.len() == b.len() && a.get(..128) == b.get(..128)
                }
                (Media::Illustration(a), Media::Illustration(b)) => std::ptr::eq(*a, *b),
                _ => false,
            })
        })
    }

    pub fn sending_images(&self) -> Option<usize> {
        self.sending
            .as_ref()
            .map(|d| d.images.len())
            .filter(|&n| n > 0)
    }
    pub fn candidates(&self) -> Vec<&User> {
        let Some(r) = &self.query else { return vec![] };
        let Some(term) = self.draft.get(r.start + 1..r.end) else {
            return vec![];
        };
        let term = term.to_lowercase();
        self.members
            .iter()
            .flatten()
            .filter(|m| m.name.to_lowercase().contains(&term))
            .collect()
    }
    pub(super) fn edit(&mut self, value: String) {
        let same = self
            .draft
            .chars()
            .rev()
            .zip(value.chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum::<usize>();
        let end = value.len() - same;
        track_edit(&self.draft, &value, &mut self.mentions);
        self.query = value[..end]
            .rfind('@')
            .filter(|&at| {
                let term = &value[at + 1..end];
                (at == 0 || value[..at].ends_with(char::is_whitespace))
                    && term.len() <= 80
                    && !term.starts_with(char::is_whitespace)
                    && !term.contains(':')
                    && !self.mentions.iter().any(|m| m.range.contains(&at))
            })
            .map(|start| start..end);
        self.suggestion = 0;
        self.draft = value;
    }
    pub(super) fn replace(&mut self, range: std::ops::Range<usize>, text: &str) -> usize {
        let end = range.start + text.len();
        let mut next = self.draft.clone();
        next.replace_range(range, text);
        self.edit(next);
        self.query = None;
        let pos = compose::Display::new(&self.draft[..end]).len();
        self.caret.set(Some((pos, pos)));
        pos
    }
    pub(super) fn insert(&mut self, text: &str) -> usize {
        let range = compose::Display::new(&self.draft).range(&self.caret);
        self.replace(range, text)
    }
    pub(super) fn slots(&self) -> usize {
        // Limit the total number of in-flight and newly prepared attachments.
        MAX_IMAGES.saturating_sub(
            self.attachments.len() + self.reviews.len() + self.sending_images().unwrap_or_default(),
        )
    }
    pub(super) fn add_images(&mut self, images: Vec<Result<Media, String>>) {
        for image in images {
            if self.slots() == 0 {
                self.notice = "Up to 10 attachments per message.".into();
                break;
            }
            match image {
                Ok(img) => self.attachments.push(img),
                Err(e) => self.notice = e,
            }
        }
    }
}
