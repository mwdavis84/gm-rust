//! Local recipient search. Fetch only the roster a person explicitly opens.
use super::*;
use desktop::Panel;

#[derive(Default)]
pub struct Picker {
    pub query: String,
    pub contacts: Option<Result<Vec<User>, String>>,
    pub source: Source,
}
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Source {
    #[default]
    People,
    Groups,
    Roster(usize),
}
#[derive(Clone)]
pub enum Edit {
    Open,
    Loaded(u64, u64, Result<Vec<User>, String>),
    Search(String),
    Browse(Source),
    First,
}
pub struct Person<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub photo: Option<&'a str>,
}
pub enum Match<'a> {
    Peer(Person<'a>),
    Group(usize),
}

impl App {
    pub(super) fn recipient_roster(&self) -> Option<usize> {
        match &self.desktop.panel {
            Some((
                _,
                Panel::Recipient(Picker {
                    source: Source::Roster(i),
                    ..
                }),
                _,
            )) => Some(*i),
            _ => None,
        }
    }
    pub fn recipients<'a>(&'a self, picker: &'a Picker) -> Vec<Match<'a>> {
        let query = picker.query.trim().to_lowercase();
        let matches = |name: &str| query.is_empty() || name.to_lowercase().contains(&query);
        if picker.source == Source::Groups {
            return self
                .chats
                .iter()
                .enumerate()
                .filter(|(_, c)| c.group && !c.archived && matches(&c.name))
                .map(|(i, _)| Match::Group(i))
                .collect();
        }
        let mut seen = std::collections::HashSet::new();
        let mut rows = Vec::new();
        let mut add = |id: &'a str, name: &'a str, photo: &'a Option<String>| {
            if !id.is_empty() && id != self.active.me.id && matches(name) && seen.insert(id) {
                rows.push(Match::Peer(Person {
                    id,
                    name,
                    photo: photo.as_deref(),
                }));
            }
        };
        if picker.source == Source::People {
            for c in &self.chats {
                if !c.archived
                    && let Some(peer) = &c.peer
                {
                    add(peer, &c.name, &c.photo);
                }
            }
            if let Some(Ok(people)) = &picker.contacts {
                for u in people {
                    add(&u.id, &u.name, &u.photo);
                }
            }
        }
        for (i, c) in self.chats.iter().enumerate() {
            if !c.archived
                && c.group
                && (picker.source == Source::People || picker.source == Source::Roster(i))
                && let Some(members) = &c.members
            {
                for u in members {
                    add(&u.id, &u.name, &u.photo);
                }
            }
        }
        rows
    }
    pub fn recipient_action(&mut self, edit: Edit) -> Task<Msg> {
        use Edit::*;
        if matches!(edit, Open) && self.active.caps.send {
            self.desktop.recipient_generation = self.desktop.recipient_generation.wrapping_add(1);
            let generation = self.desktop.recipient_generation;
            self.desktop.panel = Some((
                self.main,
                Panel::Recipient(Picker::default()),
                std::time::Instant::now(),
            ));
            let svc = self.active.service.clone();
            let epoch = self.epoch;
            return Task::batch([
                operation::focus("recipient"),
                Task::perform(async move { svc.contacts().await }, move |r| {
                    Msg::Recipient(Loaded(epoch, generation, r))
                }),
            ]);
        }
        if matches!(edit, First) {
            if let Some((_, Panel::Recipient(p), _)) = &self.desktop.panel
                && let Some(item) = self.recipients(p).into_iter().next()
            {
                return self.update(item.message(self.main));
            }
            return Task::none();
        }
        let Some((_, Panel::Recipient(p), _)) = &mut self.desktop.panel else {
            return Task::none();
        };
        let reset = || operation::scroll_to("recipient-list", AbsoluteOffset { x: 0., y: 0. });
        match edit {
            Loaded(epoch, generation, r)
                if epoch == self.epoch && generation == self.desktop.recipient_generation =>
            {
                p.contacts = Some(r)
            }
            Search(s) => {
                p.query = s;
                return reset();
            }
            Browse(source) => {
                if let Source::Roster(i) = source
                    && !self.chats.get(i).is_some_and(|c| c.group && !c.archived)
                {
                    return Task::none();
                }
                p.source = source;
                p.query.clear();
                let load = if let Source::Roster(i) = source {
                    self.roster(i)
                } else {
                    Task::none()
                };
                return Task::batch([load, reset(), operation::focus("recipient")]);
            }
            _ => {}
        }
        Task::none()
    }
}
impl Match<'_> {
    pub fn message(&self, id: Id) -> Msg {
        match self {
            Self::Peer(u) => Msg::Desk(Command::Dm(
                id,
                User {
                    id: u.id.into(),
                    name: u.name.into(),
                    photo: u.photo.map(str::to_owned),
                },
            )),
            Self::Group(i) => Msg::Recipient(Edit::Browse(Source::Roster(*i))),
        }
    }
}
