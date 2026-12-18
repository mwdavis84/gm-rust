use super::*;
use chat_service::{Eligibility, FormerGroup, Rejoin};
use desktop::Panel;
use std::time::Instant;

pub const HELP: &str = "https://support.microsoft.com/en-us/groupme/how-do-i-join-or-rejoin-an-existing-group-in-groupme";

#[derive(Default)]
pub struct Former {
    pub query: String,
    pub groups: Vec<FormerGroup>,
    pub loading: bool,
    pub error: String,
    pub confirm: Option<String>,
    pub joining: Option<String>,
    generation: u64,
}
impl Former {
    pub fn filtered(&self) -> impl Iterator<Item = &FormerGroup> {
        let query = self.query.trim().to_lowercase();
        self.groups
            .iter()
            .filter(move |g| query.is_empty() || g.name.to_lowercase().contains(&query))
    }
}
#[derive(Clone)]
pub enum Op {
    Open,
    Search(String),
    Loaded(u64, u64, Result<Vec<FormerGroup>, String>),
    Review(Option<String>),
    Confirm,
    Finished(u64, u64, String, Result<Rejoin, String>),
}
impl App {
    pub(super) fn former(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        let epoch = self.epoch;
        let service = self.active.service.clone();
        if !service.supports_former_groups() || self.pending.is_some() {
            return Task::none();
        }
        let active = matches!(self.desktop.panel, Some((_, Panel::Former, _)));
        let f = &mut self.desktop.former;
        let generation = f.generation;
        match op {
            Open => {
                self.desktop.panel = Some((self.main, Panel::Former, Instant::now()));
                if f.joining.is_some() {
                    return Task::none();
                }
                *f = Former {
                    generation: generation + 1,
                    loading: true,
                    ..Default::default()
                };
                return Task::perform(async move { service.former_groups().await }, move |r| {
                    Msg::Former(Loaded(epoch, generation + 1, r))
                });
            }
            Loaded(e, g, r) if e == epoch && g == generation => {
                f.loading = false;
                match r {
                    Ok(rows) => f.groups = rows,
                    Err(err) => f.error = err,
                }
            }
            Search(query) if active && f.joining.is_none() => {
                f.query = query;
                f.confirm = None;
            }
            Review(id) if active && f.joining.is_none() => {
                f.confirm = id.filter(|id| {
                    f.groups
                        .iter()
                        .any(|g| g.id == *id && g.eligibility == Eligibility::Left)
                });
            }
            Confirm if active && f.joining.is_none() => {
                if let Some(id) = f.confirm.take() {
                    f.error.clear();
                    f.joining = Some(id.clone());
                    let key = id.clone();
                    return Task::perform(async move { service.rejoin(&key).await }, move |r| {
                        Msg::Former(Finished(epoch, generation, id.clone(), r))
                    });
                }
            }
            Finished(e, g, id, r)
                if e == epoch && g == generation && f.joining.as_ref() == Some(&id) =>
            {
                f.joining = None;
                let Some(row) = f.groups.iter_mut().find(|v| v.id == id) else {
                    return Task::none();
                };
                match r {
                    Ok(Rejoin::Active(chat))
                        if chat.id == id && matches!(chat.kind, Kind::Group { .. }) =>
                    {
                        f.groups.retain(|v| v.id != id);
                        let fresh = Chat::from_info(*chat, &self.active.me.id);
                        if let Some(c) = self.chats.iter_mut().find(|c| c.id == id) {
                            if c.archived {
                                *c = fresh;
                            }
                        } else {
                            self.chats.push(fresh)
                        }
                        self.organization
                            .layout_mut(&self.active.me.id)
                            .restore(&id);
                        if active {
                            self.organization.filter = organization::Filter::All;
                            return self.desktop_action(Command::OpenGroup(id));
                        }
                    }
                    Ok(Rejoin::Inactive(state)) => row.eligibility = state,
                    other => {
                        row.eligibility = Eligibility::Unavailable;
                        f.error = other
                            .err()
                            .unwrap_or_else(|| "Membership could not be confirmed.".into());
                    }
                }
            }
            _ => {}
        }
        Task::none()
    }
}
