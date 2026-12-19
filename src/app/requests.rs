//! Account-scoped counts only. Applicant details stay in the review dialog.
use super::*;
use std::{collections::HashSet, time::Instant};

#[derive(Default)]
pub struct Summary {
    counts: HashMap<String, usize>,
    pub loading: Option<Instant>,
    pub unavailable: bool,
    // A fresh per-group read takes precedence over an older account summary.
    changed: HashSet<String>,
}
impl Summary {
    pub fn count(&self, id: &str) -> usize {
        self.counts.get(id).copied().unwrap_or(0)
    }
    pub fn total(&self) -> usize {
        self.counts.values().copied().fold(0, usize::saturating_add)
    }
    pub(super) fn record(&mut self, id: &str, count: usize) {
        if self.loading.is_some() {
            self.changed.insert(id.to_owned());
        }
        if count == 0 {
            self.counts.remove(id);
        } else {
            self.counts.insert(id.to_owned(), count);
        }
    }
}

#[derive(Clone)]
pub enum Op {
    Open,
    Review(String),
    Loaded(u64, Instant, Result<Vec<(String, usize)>, String>),
    Group(u64, u64, String, usize),
}

impl App {
    pub(super) fn refresh_requests(&mut self) -> Task<Msg> {
        let summary = &mut self.desktop.requests;
        if self.welcome
            || !self.active.service.supports_join_decisions()
            || summary.loading.is_some()
        {
            return Task::none();
        }
        let start = Instant::now();
        summary.loading = Some(start);
        summary.changed.clear();
        let epoch = self.epoch;
        let svc = self.active.service.clone();
        Task::perform(async move { svc.join_request_counts().await }, move |r| {
            Msg::Requests(Op::Loaded(epoch, start, r))
        })
    }
    pub(super) fn request_action(&mut self, op: Op) -> Task<Msg> {
        use desktop::Panel;
        match op {
            Op::Open if self.active.service.supports_join_decisions() => {
                self.desktop.panel = Some((self.main, Panel::Requests, Instant::now()));
                return self.refresh_requests();
            }
            Op::Review(key)
                if matches!(self.desktop.panel, Some((_, Panel::Requests, _)))
                    && self.desktop.requests.count(&key) > 0 =>
            {
                if let Some(i) = self
                    .chats
                    .iter()
                    .position(|c| c.id == key && c.group && c.topic.is_none() && !c.archived)
                {
                    let show = self.choose(i);
                    let review =
                        self.manage(manage::Edit::Open(self.main, i, manage::Page::Requests));
                    return Task::batch([show, review]);
                }
            }
            Op::Loaded(epoch, t, result)
                if epoch == self.epoch && self.desktop.requests.loading == Some(t) =>
            {
                let summary = &mut self.desktop.requests;
                summary.loading = None;
                summary.unavailable = result.is_err();
                if let Ok(rows) = result {
                    let mut counts: HashMap<_, _> =
                        rows.into_iter().filter(|(_, n)| *n > 0).collect();
                    summary.counts.retain(|id, _| summary.changed.contains(id));
                    for c in &self.chats {
                        if !c.archived
                            && c.group
                            && c.topic.is_none()
                            && !summary.changed.contains(&c.id)
                            && c.details
                                .as_ref()
                                .is_none_or(|g| g.admin(&self.active.me.id))
                            && let Some(n) = counts.remove(&c.id)
                        {
                            summary.counts.insert(c.id.clone(), n);
                        }
                    }
                }
                summary.changed.clear();
            }
            Op::Group(epoch, generation, id, count)
                if epoch == self.epoch
                    && generation == self.desktop.manage.generation
                    && self.chats.iter().any(|c| {
                        c.id == id
                            && !c.archived
                            && c.details
                                .as_ref()
                                .is_some_and(|g| g.admin(&self.active.me.id))
                    }) =>
            {
                self.desktop.requests.record(&id, count);
            }
            _ => {}
        }
        Task::none()
    }
}
