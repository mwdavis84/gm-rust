//! Calendar and poll contracts. Instants are Unix seconds, including exclusive all-day ends.
use crate::{Bytes, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Calendar,
    Polls,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlanKey(pub Section, pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Active,
    Past,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub title: String,
    pub count: Option<usize>,
    pub voters: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Poll {
    pub public: bool,
    pub multi: bool,
    pub options: Vec<Choice>,
    pub selected: Vec<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rsvp {
    Going,
    Maybe,
    Declined,
    Waiting,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct EventLink {
    pub kind: String,
    pub name: String,
    pub url: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cadence {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}
impl Cadence {
    // Increment local calendar dates so that a weekly 9 AM event stays at 9 AM through DST.
    pub fn occurrence(self, start: i64, index: u8) -> Result<chrono::DateTime<chrono::Local>> {
        use chrono::{DateTime, Days, Local, Months};
        let t = DateTime::from_timestamp(start, 0)
            .ok_or("Invalid start date")?
            .with_timezone(&Local);
        match self {
            Self::Daily => t.checked_add_days(Days::new(index.into())),
            Self::Weekly => t.checked_add_days(Days::new(u64::from(index) * 7)),
            Self::Monthly => t.checked_add_months(Months::new(index.into())),
            Self::Yearly => t.checked_add_months(Months::new(u32::from(index) * 12)),
        }
        .ok_or_else(|| "A repeat falls on an invalid local time".into())
    }
}
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct EventSpec {
    pub repeat: Option<(Cadence, u8)>,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub zone: String,
    pub description: String,
    pub location: String,
    pub address: String,
    pub reminders: Vec<u32>,
    pub call: bool,
    pub capacity: Option<usize>,
    pub waitlist: bool,
    pub links: Vec<EventLink>,
}
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Event {
    pub spec: EventSpec,
    pub cover: Option<String>,
    pub series: Option<String>,
    pub people: Vec<(String, Rsvp)>,
    pub going_count: usize,
    pub deadline: Option<i64>,
}
impl Event {
    pub fn answer(&self, me: &str) -> Option<Rsvp> {
        self.people.iter().find(|(id, _)| id == me).map(|(_, a)| *a)
    }
    pub fn full(&self) -> bool {
        self.spec.capacity.is_some_and(|n| self.going_count >= n)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanData {
    Poll(Poll),
    Event(Box<Event>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub key: PlanKey,
    pub title: String,
    pub creator: String,
    pub end: i64,
    pub state: Phase,
    pub data: PlanData,
}
impl Plan {
    pub fn phase(&self, now: i64) -> Phase {
        if self.state == Phase::Active && now >= self.end {
            Phase::Past
        } else {
            self.state
        }
    }
}

pub const REMINDERS: [u32; 9] = [0, 300, 900, 1800, 3600, 7200, 86400, 172800, 604800];

#[derive(Clone)]
pub enum PlanChange {
    Ask {
        title: String,
        choices: Vec<String>,
        public: bool,
        multi: bool,
        end: i64,
    },
    Schedule {
        title: String,
        spec: Box<EventSpec>,
        cover: Option<Bytes>,
    },
    Vote(Vec<String>),
    End,
    Respond(Option<Rsvp>, bool),
    Cancel(bool),
}
impl PlanChange {
    pub fn section(&self) -> Section {
        match self {
            Self::Ask { .. } | Self::Vote(_) | Self::End => Section::Polls,
            _ => Section::Calendar,
        }
    }
    pub fn validate(&self, current: Option<&Plan>, me: &str, now: i64, group: bool) -> Result<()> {
        if self.section() == Section::Polls && !group {
            return Err("Polls are available in groups".into());
        }
        if let Some(p) = current {
            if p.phase(now) != Phase::Active || p.key.0 != self.section() {
                return Err("This item is no longer active".into());
            }
            if matches!(self, Self::End | Self::Cancel(_) | Self::Schedule { .. })
                && (me.is_empty() || p.creator != me)
            {
                return Err("Only the creator can change this".into());
            }
        }
        match (self, current.map(|p| &p.data)) {
            (
                Self::Ask {
                    title,
                    choices,
                    end,
                    ..
                },
                None,
            ) => {
                if !(2..=10).contains(&choices.len())
                    || std::iter::once(title)
                        .chain(choices)
                        .any(|s| s.trim().is_empty() || s.trim().encode_utf16().count() > 160)
                {
                    return Err(
                        "Enter a question and 2–10 choices, up to 160 characters each".into(),
                    );
                }
                if *end <= now || *end > now + 14 * 86400 {
                    return Err("Choose a future deadline within 14 days".into());
                }
            }
            (Self::Vote(ids), Some(PlanData::Poll(p))) => {
                if (!p.multi && ids.len() != 1)
                    || ids.len() > p.options.len()
                    || ids
                        .iter()
                        .enumerate()
                        .any(|(i, k)| ids[..i].contains(k) || !p.options.iter().any(|o| o.id == *k))
                {
                    return Err("Choose valid poll options".into());
                }
            }
            (Self::End, Some(PlanData::Poll(_))) => {}
            (Self::Schedule { title, spec: s, .. }, prior) => {
                if title.trim().is_empty() {
                    return Err("Give the event a name".into());
                }
                if s.end <= s.start || s.end <= now || s.zone.is_empty() {
                    return Err("End the event after it starts and in the future".into());
                }
                if s.location.trim().is_empty() && !s.address.trim().is_empty() {
                    return Err("Enter a place name for this address".into());
                }
                if s.reminders.len() > 2
                    || s.reminders.iter().any(|n| !REMINDERS.contains(n))
                    || (s.reminders.len() == 2 && s.reminders[0] == s.reminders[1])
                {
                    return Err("Choose up to two different reminders".into());
                }
                if let Some((cadence, n)) = s.repeat {
                    if prior.is_some() || s.capacity.is_some() || !(2..=99).contains(&n) {
                        return Err("Choose 2–99 occurrences without a capacity limit".into());
                    }
                    for i in 1..n {
                        cadence.occurrence(s.start, i)?;
                    }
                }
                if let Some(PlanData::Event(e)) = prior {
                    if (s.capacity, s.waitlist) != (e.spec.capacity, e.spec.waitlist) {
                        return Err(
                            "Capacity and waitlist settings are fixed after creation".into()
                        );
                    }
                } else if s
                    .capacity
                    .is_some_and(|n| !group || !(1..=9999).contains(&n))
                    || (s.waitlist && s.capacity.is_none())
                {
                    return Err("Choose between 1 and 9,999 places".into());
                }
                if s.links.len() > 7
                    || s.links.iter().any(|l| {
                        l.name.trim().is_empty()
                            || l.name.chars().count() > 100
                            || (l.kind == "link" && l.url.is_empty())
                            || (!l.url.is_empty()
                                && (l.url.len() > 2048 || !l.url.starts_with("https://")))
                    })
                {
                    return Err("Check each link name and HTTPS address".into());
                }
            }
            (Self::Respond(answer, series), Some(PlanData::Event(e))) => {
                if *series && e.series.is_none() {
                    return Err("No series found".into());
                }
                if e.deadline.is_some_and(|d| d <= now) {
                    return Err("RSVPs have closed".into());
                }
                if *answer == Some(Rsvp::Waiting)
                    || (*answer == Some(Rsvp::Going)
                        && e.full()
                        && !e.spec.waitlist
                        && e.answer(me) != Some(Rsvp::Going))
                {
                    return Err("This event is full".into());
                }
            }
            (Self::Cancel(series), Some(PlanData::Event(e))) if !series || e.series.is_some() => {}
            _ => return Err("Refresh this item and try again".into()),
        }
        Ok(())
    }
}
