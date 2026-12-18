use super::*;
use crate::regional::REGION;
use chat_service::{
    EventLink, EventSpec, MessageKind, Phase, Plan, PlanChange, PlanData, PlanKey, Rsvp, Section,
};
use chrono::{Datelike, Months, Timelike};
use chrono::{Days, NaiveDate, NaiveTime, TimeZone};
use desktop::Panel;
use std::time::Instant;

#[derive(Default)]
pub struct Board {
    pub items: HashMap<PlanKey, Plan>,
    pub errors: HashMap<PlanKey, String>,
    pub busy: bool,
    pub pending: HashMap<PlanKey, u64>,
    version: u64,
    updated: HashMap<PlanKey, u64>,
}
impl Chat {
    fn invalidate_plans(&mut self, key: Option<&PlanKey>) {
        for e in &mut self.entries {
            if let MessageKind::Plan(k) = &e.kind
                && key.is_none_or(|v| v == k)
            {
                e.invalidate();
            }
        }
        self.revision += 1;
    }
}
#[derive(Default, Clone, PartialEq)]
pub enum Page {
    #[default]
    List,
    Detail(String),
    Form,
}
#[derive(Clone, Copy)]
pub enum Field {
    Title,
    StartDay,
    StartTime,
    EndDay,
    EndTime,
    Description,
    Location,
    Address,
    Capacity,
    Count,
    Choice(usize),
    Link(usize, bool),
}
#[derive(Clone, Copy)]
pub enum Toggle {
    Multi,
    Public,
    Call,
    Waitlist,
    AllDay,
    Series,
}
#[derive(Clone, Copy)]
pub struct Picker {
    pub original: NaiveDate,
    pub field: Field,
    pub day: NaiveDate,
    pub time: NaiveTime,
}
#[derive(Default)]
pub struct Form {
    pub picker: Option<Picker>,
    pub title: String,
    pub choices: Vec<String>,
    pub multi: bool,
    pub public: bool,
    pub start_day: String,
    pub start_time: String,
    pub end_day: String,
    pub end_time: String,
    pub spec: EventSpec,
    pub capacity: String,
    pub cadence: Option<chat_service::Cadence>,
    pub count: String,
    pub photo: Option<Media>,
    pub editing: Option<String>,
}
pub fn local(t: i64) -> DateTime<Local> {
    DateTime::from_timestamp(t, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
}
fn parse(day: &str, time: &str, exclusive: bool) -> Result<i64, String> {
    let mut day = REGION.parse_day(day).ok_or_else(|| {
        format!(
            "Enter a date like {}",
            REGION.date(Local::now().date_naive())
        )
    })?;
    if exclusive {
        day = day.checked_add_days(Days::new(1)).ok_or("Invalid date")?;
    }
    let time = REGION
        .parse_time(time)
        .ok_or_else(|| format!("Enter a time like {}", REGION.time(Local::now().time())))?;
    Ok(Local
        .from_local_datetime(&day.and_time(time))
        .single()
        .ok_or("Choose an unambiguous local time outside the clock change")?
        .timestamp())
}
impl Form {
    fn new(section: Section) -> Self {
        let now = Local::now().timestamp();
        let mut form = Self {
            choices: vec![String::new(); 2],
            public: true,
            count: "4".into(),
            ..Self::default()
        };
        let start = (now / 3600 + 2) * 3600;
        form.dates(
            start,
            if section == Section::Calendar {
                start + 3600
            } else {
                now + 86400
            },
        );
        form
    }
    pub(super) fn dates(&mut self, start: i64, end: i64) {
        let (a, b) = (local(start), local(end - i64::from(self.spec.all_day)));
        self.start_day = REGION.date(a.date_naive());
        self.start_time = REGION.time(a.time());
        self.end_day = REGION.date(b.date_naive());
        self.end_time = REGION.time(b.time());
    }
    fn open_picker(&mut self, field: Field) {
        let now = Local::now();
        let (day, time) = if matches!(field, Field::StartDay | Field::StartTime) {
            (&self.start_day, &self.start_time)
        } else {
            (&self.end_day, &self.end_time)
        };
        let original = REGION.parse_day(day).unwrap_or(now.date_naive());
        self.picker = Some(Picker {
            original,
            field,
            day: original,
            time: REGION.parse_time(time).unwrap_or(now.time()),
        });
    }
    fn apply_picker(&mut self) {
        let Some(p) = self.picker.take() else { return };
        match p.field {
            Field::StartDay => self.start_day = REGION.date(p.day),
            Field::EndDay => self.end_day = REGION.date(p.day),
            Field::StartTime => self.start_time = REGION.time(p.time),
            Field::EndTime => self.end_time = REGION.time(p.time),
            _ => return,
        }
        if matches!(p.field, Field::StartDay | Field::StartTime)
            && let (Ok(a), Ok(b)) = (
                parse(&self.start_day, &self.start_time, false),
                parse(&self.end_day, &self.end_time, false),
            )
            && b <= a
        {
            let next = local(a + 3600);
            self.end_day = REGION.date(if self.spec.all_day {
                local(a).date_naive()
            } else {
                next.date_naive()
            });
            self.end_time = REGION.time(next.time());
        }
    }
    fn input(&mut self, field: Field, text: String) {
        let dest = match field {
            Field::Title => &mut self.title,
            Field::StartDay => &mut self.start_day,
            Field::StartTime => &mut self.start_time,
            Field::EndDay => &mut self.end_day,
            Field::EndTime => &mut self.end_time,
            Field::Description => &mut self.spec.description,
            Field::Location => &mut self.spec.location,
            Field::Address => &mut self.spec.address,
            Field::Count => &mut self.count,
            Field::Capacity => &mut self.capacity,
            Field::Choice(n) => {
                let Some(t) = self.choices.get_mut(n) else {
                    return;
                };
                t
            }
            Field::Link(n, url) => {
                let Some(l) = self.spec.links.get_mut(n) else {
                    return;
                };
                if url { &mut l.url } else { &mut l.name }
            }
        };
        *dest = text;
        if matches!(field, Field::Capacity) && self.capacity.is_empty() {
            self.spec.waitlist = false;
        }
    }
    fn build(&self, section: Section) -> Result<PlanChange, String> {
        let title = self.title.trim().to_owned();
        if section == Section::Polls {
            return Ok(PlanChange::Ask {
                title,
                choices: self.choices.iter().map(|s| s.trim().to_owned()).collect(),
                public: self.public,
                multi: self.multi,
                end: parse(&self.end_day, &self.end_time, false)?,
            });
        }
        let mut spec = self.spec.clone();
        let start = parse(
            &self.start_day,
            if spec.all_day {
                "00:00"
            } else {
                &self.start_time
            },
            false,
        )?;
        let end = parse(
            &self.end_day,
            if spec.all_day {
                "00:00"
            } else {
                &self.end_time
            },
            spec.all_day,
        )?;
        if self.editing.is_none() || start / 60 != spec.start / 60 || end / 60 != spec.end / 60 {
            spec.start = start;
            spec.end = end;
            spec.zone = iana_time_zone::get_timezone()
                .map_err(|_| "Could not identify your local time zone")?;
        }
        for l in &mut spec.links {
            l.name = l.name.trim().to_owned();
            l.url = l.url.trim().to_owned();
            if !l.url.is_empty()
                && !url::Url::parse(&l.url).is_ok_and(|u| {
                    u.scheme() == "https"
                        && u.has_host()
                        && u.username().is_empty()
                        && u.password().is_none()
                })
            {
                return Err("Use a full HTTPS link".into());
            }
        }
        if self.editing.is_none() {
            if let Some(cadence) = self.cadence {
                spec.repeat = Some((
                    cadence,
                    self.count
                        .trim()
                        .parse()
                        .map_err(|_| "Choose 2–99 occurrences")?,
                ));
                spec.waitlist = false;
            }
            spec.capacity = if self.cadence.is_some() || self.capacity.trim().is_empty() {
                None
            } else {
                Some(
                    self.capacity
                        .trim()
                        .parse()
                        .map_err(|_| "Enter a whole number of places")?,
                )
            };
        }
        let cover = match &self.photo {
            Some(Media::Encoded(_, b)) => Some(b.clone()),
            _ => None,
        };
        Ok(PlanChange::Schedule {
            title,
            spec: Box::new(spec),
            cover,
        })
    }
}

pub struct Planner {
    pub page: Page,
    pub section: Section,
    pub tab: Phase,
    pub form: Form,
    pub confirm: bool,
    pub series: bool,
    pub loading: bool,
    pub error: String,
    pub serial: u64,
}
impl Default for Planner {
    fn default() -> Self {
        Self {
            page: Page::List,
            section: Section::Calendar,
            tab: Phase::Active,
            form: Form::default(),
            confirm: false,
            series: false,
            loading: false,
            error: String::new(),
            serial: 0,
        }
    }
}
#[derive(Clone)]
pub enum Op {
    Open(Id, usize, Section, Page),
    Fetch(usize, PlanKey),
    Clock,
    Loaded(
        u64,
        usize,
        u64,
        PlanKey,
        Option<u64>,
        Result<Vec<Plan>, String>,
    ),
    Saved(u64, usize, u64, PlanKey, bool, Result<Option<Plan>, String>),
    Vote(usize, PlanKey, String),
    Answer(usize, PlanKey, Option<Rsvp>, bool),
    Tab(Phase),
    Edit,
    Confirm(bool),
    Submit,
    Input(Field, String),
    Toggle(Toggle),
    Picker(Field),
    Month(bool),
    Day(NaiveDate),
    Time(Option<u32>, Option<u32>),
    AcceptTime,
    Dismiss,
    Repeat(Option<chat_service::Cadence>),
    Reminder(usize, Option<u32>),
    Offset(i64),
    Choice(Option<usize>),
    Link(Option<usize>),
    Pick,
    Photo(u64, u64, Result<Option<Media>, String>),
    Clear,
}
pub fn msg(op: Op) -> Msg {
    Msg::Plan(Box::new(op))
}
impl App {
    fn fetch_plans(&mut self, i: usize, key: PlanKey, dialog: bool) -> Task<Msg> {
        let c = &mut self.chats[i];
        if !dialog && c.board.pending.contains_key(&key) {
            return Task::none();
        }
        c.board.version += 1;
        let version = c.board.version;
        c.board.pending.insert(key.clone(), version);
        c.board.errors.remove(&key);
        let (epoch, chat, s, k) = (
            self.epoch,
            c.id.clone(),
            self.active.service.clone(),
            key.clone(),
        );
        let serial = dialog.then_some(self.desktop.planner.serial);
        if dialog {
            self.desktop.planner.loading = true;
        }
        Task::perform(
            async move {
                s.plans(&chat, k.0, (!k.1.is_empty()).then_some(k.1.as_str()))
                    .await
            },
            move |r| msg(Op::Loaded(epoch, i, version, key.clone(), serial, r)),
        )
    }
    fn save_plan(&mut self, i: usize, key: PlanKey, change: PlanChange) -> Task<Msg> {
        let c = &mut self.chats[i];
        if c.board.busy
            || !self.active.caps.send
            || c.archived
            || (key.1.is_empty() && !c.can_post(&self.active.me.id))
        {
            return Task::none();
        }
        let serial = self.desktop.planner.serial;
        let (epoch, chat, s, k) = (
            self.epoch,
            c.id.clone(),
            self.active.service.clone(),
            key.clone(),
        );
        if let Err(e) = change.validate(
            c.board.items.get(&key),
            &self.active.me.id,
            Local::now().timestamp(),
            c.group,
        ) {
            self.plan_error(i, key, e);
            return Task::none();
        }
        let whole = matches!(
            change,
            PlanChange::Respond(_, true) | PlanChange::Cancel(true)
        );
        c.board.busy = true;
        c.board.errors.remove(&key);
        self.desktop.planner.error.clear();
        c.invalidate_plans(Some(&key));
        Task::perform(
            async move {
                s.change_plan(&chat, (!k.1.is_empty()).then_some(k.1.as_str()), change)
                    .await
            },
            move |r| msg(Op::Saved(epoch, i, serial, key.clone(), whole, r)),
        )
    }
    fn plan_error(&mut self, i: usize, key: PlanKey, e: String) {
        if matches!(self.desktop.panel,Some((_,Panel::Plans(j),_)) if j==i) {
            self.desktop.planner.error = e;
        } else if key.1.is_empty() {
            self.chats[i].notice = e;
        } else {
            self.chats[i].board.errors.insert(key.clone(), e);
            self.chats[i].invalidate_plans(Some(&key));
        }
    }
    pub(super) fn planning(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        let epoch = self.epoch;
        match op {
            Clock => {
                let now = Local::now().timestamp();
                self.desktop.calendar.tick(&self.chats, now);
                let mut expired = Vec::new();
                for (i, c) in self.chats.iter_mut().enumerate() {
                    let mut changed = false;
                    for item in c.board.items.values_mut() {
                        if item.state == Phase::Active && item.end <= now {
                            item.state = Phase::Past;
                            if item.key.0 == Section::Polls
                                && (self.desktop.open && i == self.current
                                    || self.windows.values().any(|j| *j == i))
                            {
                                expired.push((i, item.key.clone()));
                            }
                            changed = true;
                        }
                    }
                    if changed {
                        c.invalidate_plans(None);
                    }
                }
                return Task::batch(
                    expired
                        .into_iter()
                        .map(|(i, k)| self.fetch_plans(i, k, false)),
                );
            }
            Open(id, i, section, page) => {
                if !self.showing(id, i) || (section == Section::Polls && !self.chats[i].group) {
                    return Task::none();
                }
                let key = match &page {
                    Page::Detail(k) => Some(k.clone()),
                    Page::List => Some(String::new()),
                    _ => None,
                };
                let f = &mut self.desktop.planner;
                *f = Planner {
                    section,
                    serial: f.serial + 1,
                    page,
                    form: Form::new(section),
                    ..Default::default()
                };
                self.desktop.panel = Some((id, Panel::Plans(i), Instant::now()));
                self.fx.hover = None;
                if cfg!(debug_assertions) && std::env::args().any(|s| s == "--date-picker") {
                    f.form.open_picker(Field::StartDay);
                }
                if let Some(k) = key {
                    return self.fetch_plans(i, PlanKey(section, k), true);
                }
                return Task::none();
            }
            Fetch(i, key) => return self.fetch_plans(i, key, false),
            Loaded(e, i, version, key, serial, result) => {
                if e != epoch {
                    return Task::none();
                }
                let c = &mut self.chats[i];
                if c.board.pending.get(&key) != Some(&version) {
                    return Task::none();
                }
                c.board.pending.remove(&key);
                let current = serial == Some(self.desktop.planner.serial);
                if current {
                    self.desktop.planner.loading = false;
                }
                match result {
                    Ok(rows) => {
                        if key.1.is_empty() {
                            let mut keep: std::collections::HashSet<_> =
                                rows.iter().map(|p| &p.key).collect();
                            keep.extend(c.entries.iter().filter_map(|e| match &e.kind {
                                MessageKind::Plan(existing) => Some(existing),
                                _ => None,
                            }));
                            c.board.items.retain(|k, p| {
                                k.0 != key.0
                                    || keep.contains(k)
                                    || p.state == Phase::Cancelled
                                    || c.board.updated.get(k).is_some_and(|v| *v > version)
                            });
                        }
                        if !key.1.is_empty()
                            && rows.is_empty()
                            && c.board.updated.get(&key).is_none_or(|v| *v <= version)
                        {
                            if let Some(item) = c.board.items.get_mut(&key) {
                                item.state = Phase::Cancelled;
                            } else {
                                c.board
                                    .errors
                                    .insert(key.clone(), "No longer available".into());
                            }
                        }
                        let now = Local::now().timestamp();
                        for mut item in rows {
                            item.state = item.phase(now);
                            if c.board.updated.get(&item.key).is_none_or(|v| *v <= version) {
                                c.board.updated.insert(item.key.clone(), version);
                                c.board.errors.remove(&item.key);
                                c.board.items.insert(item.key.clone(), item);
                            }
                        }
                        c.invalidate_plans((!key.1.is_empty()).then_some(&key));
                    }
                    Err(error) => {
                        if current {
                            self.desktop.planner.error = error.clone();
                        }
                        if !key.1.is_empty() {
                            c.board.errors.insert(key.clone(), error);
                            c.invalidate_plans(Some(&key));
                        }
                    }
                }
                return Task::none();
            }
            Saved(e, i, serial, key, whole, result) => {
                if e != epoch {
                    return Task::none();
                }
                let c = &mut self.chats[i];
                c.board.busy = false;
                c.invalidate_plans(None);
                let modal = matches!(self.desktop.panel,Some((_,Panel::Plans(j),_)) if j==i)
                    && self.desktop.planner.serial == serial;
                let new = key.1.is_empty();
                match result {
                    Err(error) => {
                        if modal {
                            self.desktop.planner.error = error;
                        } else if new {
                            c.notice = error;
                        } else {
                            c.board.errors.insert(key, error);
                        }
                    }
                    Ok(item) => {
                        let reload = item.is_none();
                        if let Some(item) = item {
                            c.board.version += 1;
                            c.board.updated.insert(item.key.clone(), c.board.version);
                            if whole
                                && item.state == Phase::Cancelled
                                && let PlanData::Event(cancelled) = &item.data
                                && cancelled.series.is_some()
                            {
                                for p in c.board.items.values_mut() {
                                    if matches!(&p.data,PlanData::Event(e) if e.series==cancelled.series)
                                        && p.phase(Local::now().timestamp()) == Phase::Active
                                    {
                                        p.state = Phase::Cancelled;
                                    }
                                }
                            }
                            c.board.items.insert(item.key.clone(), item);
                        }
                        if modal {
                            let f = &mut self.desktop.planner;
                            f.confirm = false;
                            if new {
                                self.desktop.panel = None;
                            } else {
                                f.page = Page::Detail(key.1.clone());
                            }
                        }
                        if new {
                            for w in std::iter::once(self.main).chain(self.windows.keys().copied())
                            {
                                if self.showing(w, i) {
                                    self.fx.jump(w, None);
                                }
                            }
                            return self.refresh(i);
                        }
                        if whole {
                            return self.fetch_plans(
                                i,
                                PlanKey(Section::Calendar, String::new()),
                                false,
                            );
                        }
                        if reload {
                            return self.fetch_plans(i, key, false);
                        }
                    }
                }
                return Task::none();
            }
            Vote(i, key, id) => {
                let Some(Plan {
                    data: PlanData::Poll(p),
                    ..
                }) = self.chats[i].board.items.get(&key)
                else {
                    return Task::none();
                };
                let mut ids = if p.multi { p.selected.clone() } else { vec![] };
                if ids.contains(&id) {
                    ids.retain(|k| k != &id);
                } else {
                    ids.push(id);
                }
                return self.save_plan(i, key, PlanChange::Vote(ids));
            }
            Answer(i, key, a, series) => {
                return self.save_plan(i, key, PlanChange::Respond(a, series));
            }
            _ => {}
        }

        let Some((_, Panel::Plans(i), _)) = self.desktop.panel else {
            return Task::none();
        };
        let c = &self.chats[i];
        let f = &mut self.desktop.planner;
        if c.board.busy || (f.loading && !matches!(op, Photo(..) | Tab(_))) {
            return Task::none();
        }
        let serial = f.serial;
        f.error.clear();
        let form = &mut f.form;
        match op {
            Tab(tab) => f.tab = tab,
            Confirm(yes) => f.confirm = yes,
            Edit => {
                let Page::Detail(k) = &f.page else {
                    return Task::none();
                };
                if let Some(Plan {
                    title,
                    creator,
                    data: PlanData::Event(e),
                    ..
                }) = c.board.items.get(&PlanKey(f.section, k.clone()))
                    && *creator == self.active.me.id
                {
                    form.editing = Some(k.clone());
                    form.title = title.clone();
                    form.spec = e.spec.clone();
                    form.dates(e.spec.start, e.spec.end);
                    form.photo = e.cover.clone().map(Media::Remote);
                    f.page = Page::Form;
                }
            }
            Submit => {
                if f.page == Page::Form {
                    let key = PlanKey(f.section, form.editing.clone().unwrap_or_default());
                    match form.build(f.section) {
                        Ok(change) => return self.save_plan(i, key, change),
                        Err(e) => f.error = e,
                    }
                } else if let Page::Detail(k) = &f.page
                    && f.confirm
                {
                    let change = if f.section == Section::Polls {
                        PlanChange::End
                    } else {
                        PlanChange::Cancel(f.series)
                    };
                    let key = PlanKey(f.section, k.clone());
                    return self.save_plan(i, key, change);
                }
            }
            Input(field, value) => form.input(field, value),
            Toggle(t) => match t {
                self::Toggle::Public => form.public = !form.public,
                self::Toggle::Multi => form.multi = !form.multi,
                self::Toggle::Call => form.spec.call = !form.spec.call,
                self::Toggle::AllDay => form.spec.all_day = !form.spec.all_day,
                self::Toggle::Waitlist => form.spec.waitlist = !form.spec.waitlist,
                self::Toggle::Series => f.series = !f.series,
            },
            Repeat(t) => form.cadence = t,
            Reminder(index, value) => {
                let list = &mut form.spec.reminders;
                if let Some(n) = value {
                    if list.contains(&n) {
                        return Task::none();
                    }
                    if index < list.len() {
                        list[index] = n;
                    } else if list.len() < 2 {
                        list.push(n);
                    }
                } else if index < list.len() {
                    list.remove(index);
                }
            }
            Picker(field) => form.open_picker(field),
            Month(forward) => {
                if let Some(p) = &mut form.picker {
                    let m = Months::new(1);
                    let new = if forward {
                        p.day.checked_add_months(m)
                    } else {
                        p.day.checked_sub_months(m)
                    };
                    if let Some(d) = new.filter(|d| (1000..=9999).contains(&d.year())) {
                        p.day = d;
                    }
                }
            }
            Day(d) => {
                if let Some(p) = &mut form.picker {
                    p.day = d;
                    form.apply_picker();
                }
            }
            Time(h, m) => {
                if let Some(p) = &mut form.picker
                    && let Some(t) = NaiveTime::from_hms_opt(
                        h.unwrap_or(p.time.hour()),
                        m.unwrap_or(p.time.minute()),
                        0,
                    )
                {
                    p.time = t;
                }
            }
            AcceptTime => form.apply_picker(),
            Dismiss => form.picker = None,
            Offset(seconds) => {
                let now = Local::now().timestamp();
                if f.section == Section::Polls {
                    form.dates(now, now + seconds);
                } else {
                    let t = now + seconds;
                    form.dates(t, t + 3600);
                }
            }
            Choice(Some(n)) if form.choices.len() > 2 && n < form.choices.len() => {
                form.choices.remove(n);
            }
            Choice(None) if form.choices.len() < 10 => form.choices.push(String::new()),
            Link(Some(n)) if n < form.spec.links.len() => {
                form.spec.links.remove(n);
            }
            Link(None) if form.spec.links.len() < 7 => form.spec.links.push(EventLink {
                kind: "link".into(),
                ..Default::default()
            }),
            Pick => {
                f.loading = true;
                return Task::perform(
                    async {
                        let Some(file) = rfd::AsyncFileDialog::new()
                            .add_filter("Event picture", &["png", "jpg", "jpeg", "webp", "gif"])
                            .pick_file()
                            .await
                        else {
                            return Ok(None);
                        };
                        tokio::task::spawn_blocking(move || compose::file(file.path().to_owned()))
                            .await
                            .map_err(|_| "Could not read photo")?
                            .map(Some)
                    },
                    move |r| msg(Photo(epoch, serial, r)),
                );
            }
            Photo(e, n, r) if e == epoch && n == serial => {
                f.loading = false;
                match r {
                    Ok(Some(m)) => form.photo = Some(m),
                    Err(e) => f.error = e,
                    _ => {}
                }
            }
            Clear => {
                form.photo = form
                    .editing
                    .as_ref()
                    .and_then(|k| c.board.items.get(&PlanKey(Section::Calendar, k.clone())))
                    .and_then(|p| match &p.data {
                        PlanData::Event(e) => e.cover.clone().map(Media::Remote),
                        _ => None,
                    })
            }
            _ => {}
        }
        Task::none()
    }
}
