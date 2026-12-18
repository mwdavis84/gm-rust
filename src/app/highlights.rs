use super::*;
use desktop::Panel;
use std::{collections::HashSet, time::Instant};

#[derive(Clone, PartialEq, Eq)]
pub enum Feed {
    Mentions,
    Replies,
    Saved,
    Given,
    Received,
    Top,
    Thread(usize, String),
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Kind,
    Period,
}
#[derive(Clone)]
pub struct Origin {
    pub feed: Feed,
    pub days: u32,
    pub limit: usize,
}
#[derive(Clone)]
pub enum Op {
    Menu(Filter),
    Show(Id, Feed, u32, usize),
    Toggle(String, String),
    Jump(Id, usize, String),
    Mention(Id, usize, String),
    Message(Id, usize, String),
}
pub fn msg(op: Op) -> Msg {
    Msg::Highlights(Box::new(op))
}
pub struct Hit<'a> {
    pub chat: &'a str,
    pub index: Option<usize>,
    pub mid: &'a str,
    pub entry: Option<&'a Entry>,
    pub deleted: bool,
    pub count: usize,
}
impl Entry {
    pub fn root(&self) -> &str {
        self.reply.as_ref().map_or(
            &self.id,
            |r| if r.base.is_empty() { &r.id } else { &r.base },
        )
    }
}
impl Chat {
    pub fn completion(&self, id: Id, i: usize) -> Msg {
        let choices = self.candidates();
        choices
            .get(self.suggestion)
            .or_else(|| choices.first())
            .map(|u| Msg::Mention(id, i, (*u).clone()))
            .unwrap_or(Msg::Send(i))
    }
    pub fn name_collision(&self, u: &User) -> bool {
        self.members
            .iter()
            .flatten()
            .any(|v| v.id != u.id && v.name.to_lowercase() == u.name.to_lowercase())
    }
    pub fn removed(&self, mid: &str) -> bool {
        self.erased.contains(mid)
            || self
                .entries
                .iter()
                .any(|e| e.id == mid && e.kind == chat_service::MessageKind::Deleted)
    }
}
impl App {
    pub(super) fn preview_highlights(&mut self, i: usize) -> Task<Msg> {
        let c = &mut self.chats[i];
        let Some(own) = c
            .entries
            .iter()
            .rev()
            .skip(12)
            .find(|e| e.mine && e.can_reply())
            .map(Entry::as_reply)
        else {
            return Task::none();
        };
        for (e, body) in c
            .entries
            .iter_mut()
            .rev()
            .filter(|e| !e.mine && e.can_reply() && e.media.is_none())
            .take(3)
            .zip([
                "🥾 @Jamie Taylor are you joining the sunrise hike?",
                "@Jamie Taylor I can bring the extra poles.",
                "See you at the overlook, @Jamie Taylor!",
            ])
        {
            e.body = body.into();
            let start = body.find('@').unwrap();
            e.mentions = vec![Mention {
                user_id: self.active.me.id.clone(),
                range: start..start + "@Jamie Taylor".len(),
            }];
            e.reply = Some(own.clone());
            e.invalidate();
        }
        let feed = if std::env::args().any(|s| s == "--thread") {
            let _ = self.highlight_action(Op::Show(self.main, Feed::Mentions, 0, 30));
            Feed::Thread(i, own.id)
        } else {
            Feed::Mentions
        };
        self.highlight_action(Op::Show(self.main, feed, 0, 30))
    }

    pub fn bookmarked(&self, chat: &str, mid: &str) -> bool {
        self.layout()
            .bookmarks
            .iter()
            .any(|(c, m)| c == chat && m == mid)
    }
    pub fn highlights<'a>(&'a self, feed: &'a Feed, days: u32) -> Vec<Hit<'a>> {
        use Feed::*;
        let mut hits = vec![];
        if *feed == Saved {
            for (chat, mid) in self.layout().bookmarks.iter().rev() {
                let index = self.chats.iter().position(|c| c.id == *chat && !c.archived);
                let c = index.map(|i| &self.chats[i]);
                let deleted = c.is_some_and(|c| c.removed(mid));
                let entry = c.and_then(|c| {
                    c.entries
                        .iter()
                        .find(|e| e.id == *mid && e.can_reply() && !deleted)
                });
                hits.push(Hit {
                    chat,
                    index,
                    mid,
                    entry,
                    deleted,
                    count: 0,
                })
            }
            return hits;
        }
        let since = Local::now().timestamp() - i64::from(days) * 86400;
        let me = &self.active.me.id;
        for (i, c) in self.chats.iter().enumerate().filter(|(_, c)| !c.archived) {
            if let Thread(index, root) = feed {
                if *index != i {
                    continue;
                }
                if !c.entries.iter().any(|e| e.id == *root && e.can_reply()) {
                    hits.push(Hit {
                        chat: &c.id,
                        index: Some(i),
                        mid: root,
                        entry: None,
                        deleted: c.removed(root),
                        count: 0,
                    })
                }
            }
            let own: HashSet<_> = if *feed == Replies {
                c.entries
                    .iter()
                    .filter(|e| e.mine && e.can_reply())
                    .map(|e| &e.id)
                    .collect()
            } else {
                HashSet::new()
            };
            for e in c
                .entries
                .iter()
                .filter(|e| e.can_reply() && !e.id.is_empty() && !c.erased.contains(&e.id))
            {
                if days != 0 && e.timestamp < since {
                    continue;
                }
                let count = e.reactions.iter().map(|r| r.count).sum::<usize>();
                let matches = match feed {
                    Mentions => !e.mine && e.mentions.iter().any(|m| m.user_id == *me),
                    Replies => !e.mine && e.reply.as_ref().is_some_and(|r| own.contains(&r.id)),
                    Given => e.reactions.iter().any(|r| r.mine),
                    Received => e.mine && e.reactions.iter().any(|r| r.count > usize::from(r.mine)),
                    Top => count > 0,
                    Saved => false,
                    Thread(_, root) => e.id == *root || e.root() == root,
                };
                if matches {
                    hits.push(Hit {
                        chat: &c.id,
                        index: Some(i),
                        mid: &e.id,
                        entry: Some(e),
                        deleted: false,
                        count,
                    })
                }
            }
        }
        if let Thread(_, root) = feed {
            hits.sort_by_key(|h| (h.mid != root, h.entry.map(|e| e.timestamp)))
        } else {
            hits.sort_by_key(|h| {
                std::cmp::Reverse((
                    if *feed == Top { h.count } else { 0 },
                    h.entry.map(|e| e.timestamp),
                ))
            })
        }
        hits
    }
    pub(super) fn highlight_action(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        self.fx.menu = None;
        match op {
            Show(id, feed, days, limit) => {
                self.fx.hover = None;
                self.organization.menu = None;
                let origin = match &self.desktop.panel {
                    Some((w, Panel::Highlights(prev, d, l, _, old), _))
                        if *w == id && matches!(feed, Feed::Thread(..)) =>
                    {
                        if matches!(prev, Feed::Thread(..)) {
                            old.clone()
                        } else {
                            Some(Origin {
                                feed: prev.clone(),
                                days: *d,
                                limit: *l,
                            })
                        }
                    }
                    _ => None,
                };
                self.desktop.panel = Some((
                    id,
                    Panel::Highlights(feed, days, limit, None, origin),
                    Instant::now(),
                ));
            }
            Menu(kind) => {
                if let Some((_, Panel::Highlights(_, _, _, active, _), _)) = &mut self.desktop.panel
                {
                    *active = (*active != Some(kind)).then_some(kind);
                }
            }
            Toggle(chat, mid) => {
                let marks = &mut self.organization.layout_mut(&self.active.me.id).bookmarks;
                if let Some(pos) = marks.iter().position(|(c, m)| *c == chat && *m == mid) {
                    marks.remove(pos);
                } else if self.chats.iter().any(|c| {
                    !c.archived
                        && c.id == chat
                        && c.entries.iter().any(|e| e.id == mid && e.can_reply())
                }) {
                    marks.push((chat, mid))
                }
            }
            Jump(id, i, mid) => {
                if self
                    .chats
                    .get(i)
                    .is_none_or(|c| c.archived || c.removed(&mid))
                {
                    return Task::none();
                }
                self.desktop.panel = None;
                let (window, select) = if self.showing(id, i) {
                    (id, Task::none())
                } else {
                    (self.main, self.choose(i))
                };
                return Task::batch([select, self.desktop_action(Command::Jump(window, i, mid))]);
            }
            Mention(id, i, uid) if self.showing(id, i) => {
                self.layers.remove(id);
                let c = &self.chats[i];
                let user = if self.active.me.id == uid {
                    self.active.me.clone()
                } else if let Some(u) = c.members.iter().flatten().find(|u| u.id == uid) {
                    u.clone()
                } else if c.peer.as_deref() == Some(&uid) {
                    User {
                        id: uid,
                        name: c.name.clone(),
                        photo: c.photo.clone(),
                    }
                } else if let Some(e) = c.entries.iter().find(|e| e.author == uid) {
                    User {
                        id: uid,
                        name: e.name.clone(),
                        photo: e.photo.clone(),
                    }
                } else {
                    User {
                        id: uid,
                        name: "Former member".into(),
                        photo: None,
                    }
                };
                return self.desktop_action(Command::Profile(id, user));
            }
            Message(id, i, mid) if self.showing(id, i) => {
                if let Some(e) = self.chats[i]
                    .entries
                    .iter()
                    .find(|e| e.id == mid && e.can_reply() && !e.mine)
                {
                    let u = User {
                        id: e.author.clone(),
                        name: e.name.clone(),
                        photo: e.photo.clone(),
                    };
                    return self.desktop_action(Command::Dm(id, u));
                }
            }
            _ => {}
        }
        Task::none()
    }
}
