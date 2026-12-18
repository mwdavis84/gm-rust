use super::*;
use chat_service::{Event as Meeting, Phase, Plan, PlanData, PlanKey, Rsvp, Section};
use chrono::{Datelike, Days, Months, NaiveDate};
use planning::local;
use std::collections::HashSet;

#[derive(Clone, PartialEq)]
pub enum Selector {
    Event(usize, PlanKey),
    Status,
    Conversation,
}
#[derive(Clone)]
pub enum Op {
    Expand(Selector),
    Open(bool),
    Week(bool),
    Step(i8),
    Search(String),
    Chat(Option<usize>),
    Filter(Filter),
    Series(Option<(usize, String)>),
    Visit(usize, PlanKey, bool),
    Source(usize),
    Remind(usize, Occurrence),
    Dismiss,
}
pub fn msg(op: Op) -> Msg {
    Msg::Calendar(Box::new(op))
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Unanswered,
    Answer(Rsvp),
    Cancelled,
}
#[derive(Default)]
pub struct Calendar {
    pub selector: Option<Selector>,
    pub open: bool,
    pub week: bool,
    pub anchor: Option<NaiveDate>,
    pub chat: Option<usize>,
    pub filter: Filter,
    pub search: String,
    pub series: Option<(usize, String)>,
    pub reminders: HashSet<(usize, Occurrence)>,
    pub alerts: Vec<String>,
}

#[derive(Clone, Hash, PartialEq, Eq)]
pub enum Occurrence {
    Single(PlanKey),
    Series(String, i64),
}
impl Entry<'_> {
    pub fn occurrence(&self) -> Occurrence {
        match self.event.series.as_ref().filter(|id| !id.is_empty()) {
            Some(id) => Occurrence::Series(id.clone(), self.event.spec.start),
            None => Occurrence::Single(self.item.key.clone()),
        }
    }
}
pub struct Entry<'a> {
    pub i: usize,
    pub item: &'a Plan,
    pub event: &'a Meeting,
}
impl Calendar {
    pub fn range(&self) -> (NaiveDate, NaiveDate) {
        let day = self.anchor.unwrap_or_else(|| Local::now().date_naive());
        if self.week {
            let offset = (day.weekday().num_days_from_sunday() + 7
                - crate::regional::REGION.first as u32)
                % 7;
            let start = day - Days::new(offset.into());
            (start, start + Days::new(7))
        } else {
            let start = day.with_day(1).unwrap();
            (start, start + Months::new(1))
        }
    }
    pub fn matches(&self, row: &Entry<'_>, chat: &Chat, me: &str, now: i64) -> bool {
        let e = row.event;
        if let Some((i, id)) = &self.series {
            return row.i == *i && e.series.as_ref() == Some(id);
        }
        let (a, b) = self.range();
        if local(e.spec.start).date_naive() >= b
            || local(e.spec.end.saturating_sub(1)).date_naive() < a
            || self.chat.is_some_and(|i| i != row.i)
        {
            return false;
        }
        let answer = e.answer(me);
        let phase = row.item.phase(now);
        let ok = match self.filter {
            Filter::All => true,
            Filter::Cancelled => phase == Phase::Cancelled,
            Filter::Unanswered => {
                phase == Phase::Active && answer.is_none() && e.deadline.is_none_or(|d| d > now)
            }
            Filter::Answer(a) => phase != Phase::Cancelled && answer == Some(a),
        };
        let q = self.search.trim().to_lowercase();
        ok && (q.is_empty()
            || row.item.title.to_lowercase().contains(&q)
            || chat.name.to_lowercase().contains(&q)
            || e.people.iter().any(|(id, _)| {
                id.to_lowercase().contains(&q)
                    || (id == me && "you".contains(&q))
                    || chat
                        .members
                        .iter()
                        .flatten()
                        .any(|u| u.id == *id && u.name.to_lowercase().contains(&q))
            }))
    }
    pub fn tick(&mut self, chats: &[Chat], now: i64) {
        if self.reminders.is_empty() {
            return;
        }
        let rows = entries(chats);
        self.reminders.retain(|(i, k)| {
            let Some(row) = rows
                .iter()
                .find(|r| r.i == *i && r.occurrence() == *k && r.item.phase(now) == Phase::Active)
            else {
                return false;
            };
            let (c, item, e) = (&chats[*i], row.item, row.event);
            if e.spec.start.saturating_sub(600) > now {
                return true;
            }
            self.alerts.push(format!(
                "{} · {} · {}",
                item.title,
                c.name,
                crate::regional::REGION.time(local(e.spec.start).time())
            ));
            false
        })
    }
}

pub fn entries(chats: &[Chat]) -> Vec<Entry<'_>> {
    let mut rows = Vec::new();
    for (i, c) in chats.iter().enumerate().filter(|(_, c)| !c.archived) {
        for item in c.board.items.values() {
            if let PlanData::Event(event) = &item.data {
                rows.push(Entry { i, item, event })
            }
        }
    }
    // Prefer cancellation over a stale active alias for the same occurrence.
    rows.sort_by_key(|r| {
        (
            r.event.spec.start,
            r.i,
            r.item.state != Phase::Cancelled,
            &r.item.key.1,
        )
    });
    let mut seen = HashSet::new();
    rows.retain(|r| {
        r.event
            .series
            .as_deref()
            .filter(|id| !id.is_empty())
            .is_none_or(|id| seen.insert((r.i, id, r.event.spec.start)))
    });
    rows
}

impl App {
    pub(super) fn preview_calendar(&mut self) {
        use chat_service::EventSpec;
        let base = (Local::now().timestamp() / 3600 + 2) * 3600;
        for (i, id, title, offset, zone) in [
            (0, "ride", "Sunset trail ride", 0, "America/New_York"),
            (2, "dinner", "Dinner at Juniper", 1800, "America/Chicago"),
            (0, "later", "Sunset trail ride", 604800, "America/Denver"),
            (
                0,
                "cancel",
                "Sunset trail ride",
                1209600,
                "America/New_York",
            ),
        ] {
            let start = base + offset;
            let key = PlanKey(Section::Calendar, id.into());
            let event = Meeting {
                series: (i == 0).then(|| "weekly".into()),
                spec: EventSpec {
                    start,
                    end: start + 3600,
                    zone: zone.into(),
                    reminders: vec![900],
                    ..Default::default()
                },
                ..Default::default()
            };
            self.chats[i].board.items.insert(
                key.clone(),
                Plan {
                    key,
                    title: title.into(),
                    state: if id == "cancel" {
                        Phase::Cancelled
                    } else {
                        Phase::Active
                    },
                    end: start + 3600,
                    creator: "sample".into(),
                    data: PlanData::Event(Box::new(event)),
                },
            );
        }
        self.desktop.calendar.open = true;
        self.desktop.calendar.anchor = Some(local(base).date_naive());
        if std::env::args().any(|s| s == "--event-actions") {
            self.desktop.calendar.selector = Some(Selector::Event(
                0,
                PlanKey(Section::Calendar, "ride".into()),
            ));
        }
        self.desktop.calendar.week = std::env::args().any(|s| s == "--week");
    }

    pub(super) fn calendar_action(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        let c = &mut self.desktop.calendar;
        let previous = c.selector.take();
        match op {
            Expand(field) => c.selector = (previous.as_ref() != Some(&field)).then_some(field),
            Open(value) => {
                c.open = value;
                if !value && self.current < self.chats.len() {
                    return self.read(self.current);
                }
                if value {
                    self.organization.menu = None;
                    self.fx.menu = None;
                }
            }
            Week(value) => c.week = value,
            Step(n) => {
                let (a, b) = c.range();
                c.anchor = match n {
                    0 => None,
                    1 => Some(b),
                    _ => a.pred_opt(),
                }
            }
            Search(q) => c.search = q,
            Chat(i) => c.chat = i,
            Filter(f) => c.filter = f,
            Series(s) => c.series = s,
            Dismiss => {
                c.alerts.pop();
            }
            Remind(i, key) => {
                if !c.reminders.remove(&(i, key.clone())) {
                    c.reminders.insert((i, key));
                }
            }
            Source(_) | Visit(..) if self.desktop.panel.is_some() => return Task::none(),
            Source(i) => {
                c.open = false;
                return self.update(Msg::Select(i));
            }
            Visit(i, key, duplicate) => {
                let Some(chat) = self.chats.get(i).filter(|c| !c.archived) else {
                    return Task::none();
                };
                let Some(item) = chat.board.items.get(&key) else {
                    return Task::none();
                };
                let PlanData::Event(e) = &item.data else {
                    return Task::none();
                };
                let draft = duplicate.then(|| (item.title.clone(), e.spec.clone()));
                c.open = false;
                let select = self.update(Msg::Select(i));
                let page = if duplicate {
                    planning::Page::Form
                } else {
                    planning::Page::Detail(key.1)
                };
                let open = self.planning(planning::Op::Open(self.main, i, Section::Calendar, page));
                if let Some((title, mut spec)) = draft {
                    let f = &mut self.desktop.planner.form;
                    spec.repeat = None;
                    spec.reminders.clear();
                    f.capacity = spec.capacity.map(|n| n.to_string()).unwrap_or_default();
                    f.title = title;
                    f.spec = spec;
                    f.dates(f.spec.start, f.spec.end);
                }
                return Task::batch([select, open]);
            }
        }
        Task::none()
    }
}
