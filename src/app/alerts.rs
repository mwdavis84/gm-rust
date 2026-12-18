//! Notification policy is local to one account and evaluated before fetching any avatar.
use super::*;
use crate::regional::REGION;
use chrono::{NaiveTime, TimeZone, Timelike};
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    All,
    Direct,
    Muted,
}
#[derive(Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Preview {
    #[default]
    Full,
    Sender,
    Private,
}
#[derive(Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub mode: Mode,
    pub until: Option<i64>,
    pub exception: bool,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    pub global: Rule,
    pub chats: HashMap<String, Rule>,
    pub quiet: Option<(u16, u16)>,
    pub preview: Preview,
    pub silent: bool,
}
fn minute(t: NaiveTime) -> u16 {
    (t.hour() * 60 + t.minute()) as u16
}
fn clock(n: u16) -> String {
    REGION.time(
        NaiveTime::from_num_seconds_from_midnight_opt(u32::from(n) * 60, 0).unwrap_or_default(),
    )
}
impl Settings {
    pub fn allows(&self, chat: &str, direct: bool, now: DateTime<Local>) -> bool {
        let rule = self.chats.get(chat).copied().unwrap_or_default();
        let blocked = |r: Rule| {
            r.mode == Mode::Muted
                || r.until.is_some_and(|t| now.timestamp() < t)
                || (r.mode == Mode::Direct && !direct)
        };
        if blocked(self.global) || blocked(rule) {
            return false;
        }
        let minute = minute(now.time());
        let quiet = self.quiet.is_some_and(|(start, end)| {
            if start <= end {
                (start..end).contains(&minute)
            } else {
                minute >= start || minute < end
            }
        });
        !quiet || rule.exception || (self.global.exception && direct)
    }
}
#[test]
fn fixed_clock_snooze_quiet_hours_and_exceptions() {
    let now = Local.with_ymd_and_hms(2026, 12, 17, 23, 0, 0).unwrap();
    let mut settings = Settings::default();
    let mut form = Form::new(&settings, None, &[]);
    form.start = clock(22 * 60);
    form.end = clock(7 * 60);
    form.snooze = clock(30);
    form.rule.exception = true;
    form.apply(&mut settings, &[], now).unwrap();
    assert!(!settings.allows("a", true, now));
    let later = now + chrono::Duration::minutes(90);
    assert!(settings.allows("a", true, later));
    assert!(!settings.allows("a", false, later));
    assert!(settings.allows("a", false, now + chrono::Duration::hours(8)));
    settings.chats.insert(
        "a".into(),
        Rule {
            exception: true,
            ..Default::default()
        },
    );
    assert!(settings.allows("a", false, later));
    settings.chats.get_mut("a").unwrap().mode = Mode::Muted;
    assert!(!settings.allows("a", true, later));
    settings.global.mode = Mode::Muted;
    assert!(!settings.allows("b", true, later));
}

#[derive(Clone, Copy, PartialEq)]
pub enum Selector {
    Delivery,
    Content,
}
pub struct Form {
    pub selector: Option<Selector>,
    pub chat: Option<usize>,
    pub rule: Rule,
    pub preview: Preview,
    pub silent: bool,
    pub snooze: String,
    pub start: String,
    pub end: String,
    pub error: String,
    original: String,
}
#[derive(Clone)]
pub enum Edit {
    Open(Option<usize>),
    Expand(Selector),
    Mode(Mode),
    Preview(Preview),
    Sound(bool),
    Exception,
    Snooze(String),
    Start(String),
    End(String),
    Apply,
}
impl Form {
    fn new(settings: &Settings, chat: Option<usize>, chats: &[Chat]) -> Self {
        let rule = chat.map_or(settings.global, |i| {
            settings
                .chats
                .get(&chats[i].id)
                .copied()
                .unwrap_or_default()
        });
        let snooze = rule
            .until
            .filter(|&t| t > Local::now().timestamp())
            .and_then(|t| Local.timestamp_opt(t, 0).single())
            .map(|t| REGION.time(t.time()))
            .unwrap_or_default();
        let (start, end) = settings
            .quiet
            .map(|(s, e)| (clock(s), clock(e)))
            .unwrap_or_default();
        Self {
            selector: None,
            chat,
            rule,
            preview: settings.preview,
            silent: settings.silent,
            original: snooze.clone(),
            snooze,
            start,
            end,
            error: String::new(),
        }
    }
    fn apply(
        &mut self,
        settings: &mut Settings,
        chats: &[Chat],
        now: DateTime<Local>,
    ) -> Result<(), String> {
        let parse = |s: &str| {
            REGION
                .parse_time(s)
                .ok_or_else(|| format!("Enter a time such as {}", clock(1320)))
        };
        if self.snooze.trim().is_empty() {
            self.rule.until = None
        } else if self.original != self.snooze {
            let time = parse(&self.snooze)?;
            let mut day = now.date_naive();
            if time <= now.time() {
                day = day.succ_opt().ok_or("Invalid date")?
            }
            let until = day
                .and_time(time)
                .and_local_timezone(Local)
                .single()
                .ok_or("Choose a different time around the clock change")?;
            self.rule.until = Some(until.timestamp());
        }
        if let Some(i) = self.chat {
            let id = &chats[i].id;
            if self.rule == Rule::default() {
                settings.chats.remove(id);
            } else {
                settings.chats.insert(id.clone(), self.rule);
            }
        } else {
            settings.quiet = if self.start.trim().is_empty() && self.end.trim().is_empty() {
                None
            } else {
                let start = minute(parse(&self.start)?);
                let end = minute(parse(&self.end)?);
                if start == end {
                    return Err("Choose different start and end times".into());
                }
                Some((start, end))
            };
            settings.preview = self.preview;
            settings.global = self.rule;
            settings.silent = self.silent;
        }
        Ok(())
    }
}
impl App {
    pub(super) fn alert_settings(&mut self, edit: Edit) -> Task<Msg> {
        use desktop::Panel;
        if let Edit::Open(chat) = edit {
            if chat.is_some_and(|i| self.chats.get(i).is_none_or(|c| c.archived)) {
                return Task::none();
            }
            let form = Form::new(&self.layout().alerts, chat, &self.chats);
            self.organization.menu = None;
            self.desktop.panel = Some((
                self.main,
                Panel::Alerts(Box::new(form)),
                std::time::Instant::now(),
            ));
            return Task::none();
        }
        let Some((_, Panel::Alerts(form), _)) = &mut self.desktop.panel else {
            return Task::none();
        };
        let previous = form.selector.take();
        if !matches!(edit, Edit::Expand(_)) {
            form.error.clear();
        }
        match edit {
            Edit::Expand(field) => form.selector = (previous != Some(field)).then_some(field),
            Edit::Mode(m) => form.rule.mode = m,
            Edit::Preview(v) => form.preview = v,
            Edit::Sound(s) => form.silent = s,
            Edit::Exception => form.rule.exception = !form.rule.exception,
            Edit::Snooze(v) => form.snooze = v,
            Edit::Start(v) => form.start = v,
            Edit::End(v) => form.end = v,
            Edit::Apply => {
                let settings = &mut self.organization.layout_mut(&self.active.me.id).alerts;
                if let Err(e) = form.apply(settings, &self.chats, Local::now()) {
                    form.error = e;
                    return Task::none();
                }
                let chat = form.chat;
                self.desktop.panel = None;
                // Revoke pending previews prepared under the previous policy.
                return self.dismiss_notices(
                    (0..self.chats.len()).filter(move |i| chat.is_none_or(|j| j == *i)),
                );
            }
            Edit::Open(_) => {}
        }
        Task::none()
    }
}
