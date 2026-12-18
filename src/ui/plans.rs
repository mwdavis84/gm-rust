use super::manage::{field_style, primary};
use super::*;
use crate::app::planning::{Field, Form, Op, Page, Toggle, local, msg};
use crate::regional::REGION;
use chat_service::{Event, Phase, Plan, PlanData, PlanKey, Rsvp, Section};
use chrono::{Datelike, Timelike};
use iced::widget::column;
pub(super) const CALENDAR: &str = "M5 5h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V7q0-2 2-2M3 10h18M7 3v4m10-4v4M7 14h2m3 0h2m3 0h.2M7 17h2m3 0h2";
pub(super) const POLL: &str = "M4 4v16h16M8 15V9m5 6V4m5 11v-4";
pub(super) fn browse(id: Id, i: usize, s: Section) -> Msg {
    msg(Op::Open(id, i, s, Page::List))
}
pub(super) fn create(id: Id, i: usize, s: Section) -> Msg {
    msg(Op::Open(id, i, s, Page::Form))
}
pub(super) fn detail(id: Id, i: usize, key: &PlanKey) -> Msg {
    msg(Op::Open(id, i, key.0, Page::Detail(key.1.clone())))
}
fn section_name(s: Section) -> &'static str {
    if s == Section::Calendar {
        "Calendar"
    } else {
        "Polls"
    }
}
fn phase_name(s: Section, phase: Phase) -> &'static str {
    match (s, phase) {
        (Section::Calendar, Phase::Active) => "Upcoming",
        (Section::Calendar, Phase::Past) => "Past",
        (_, Phase::Active) => "Active",
        (_, Phase::Past) => "Complete",
        _ => "Cancelled",
    }
}
fn path(section: Section) -> &'static str {
    if section == Section::Calendar {
        CALENDAR
    } else {
        POLL
    }
}
fn caption(s: impl Into<String>, p: Colors) -> View<'static> {
    text(s.into()).size(13).color(p.muted).into()
}
fn option(label: &str, on: bool, t: Toggle, p: Colors) -> View<'static> {
    choices::check(label, on, msg(Op::Toggle(t)), p)
}
fn field(hint: &str, value: &str, key: Field, p: Colors) -> View<'static> {
    text_input(hint, value)
        .on_input(move |s| msg(Op::Input(key, s)))
        .size(15)
        .padding(9)
        .style(field_style(p))
        .into()
}
fn date(
    label: &str,
    day: &str,
    time: &str,
    start: bool,
    all_day: bool,
    p: Colors,
) -> View<'static> {
    let day_key = if start {
        Field::StartDay
    } else {
        Field::EndDay
    };
    let clock_key = if start {
        Field::StartTime
    } else {
        Field::EndTime
    };
    let mut r = row![
        field("Date", day, day_key, p),
        tool(CALENDAR, "Choose date", msg(Op::Picker(day_key)), p)
    ]
    .align_y(Center)
    .spacing(3);
    if !all_day {
        r = r.push(field("Time", time, clock_key, p)).push(tool(
            "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 6v6l4 2",
            "Choose time",
            msg(Op::Picker(clock_key)),
            p,
        ));
    }
    column![caption(label, p), r].spacing(4).into()
}
fn dropdown(
    values: Vec<String>,
    selected: Option<String>,
    hint: &'static str,
    change: impl Fn(String) -> Op + 'static,
) -> View<'static> {
    iced::widget::pick_list(values, selected, move |v| msg(change(v)))
        .width(Fill)
        .placeholder(hint)
        .text_size(14)
        .padding(9)
        .menu_height(215)
        .into()
}
fn picker(pick: planning::Picker, p: Colors) -> (&'static str, View<'static>) {
    let d = pick.day;
    let back = action("Back", msg(Op::Dismiss), p);
    if matches!(pick.field, Field::StartTime | Field::EndTime) {
        let time = pick.time;
        let hours = if REGION.twelve { 1..=12 } else { 0..=23 };
        let h = if REGION.twelve {
            time.hour12().1
        } else {
            time.hour()
        };
        let mut fields = row![
            dropdown(
                hours.map(|v| format!("{v:02}")).collect(),
                Some(format!("{h:02}")),
                "Hour",
                move |v| {
                    let hour = v.parse().unwrap_or(h);
                    Op::Time(
                        Some(if REGION.twelve {
                            hour % 12 + 12 * u32::from(time.hour() >= 12)
                        } else {
                            hour
                        }),
                        None,
                    )
                }
            ),
            text("∶").size(18).color(p.ink),
            dropdown(
                (0..60).map(|v| format!("{v:02}")).collect(),
                Some(format!("{:02}", time.minute())),
                "Minute",
                |v| Op::Time(None, v.parse().ok())
            )
        ]
        .align_y(Center)
        .spacing(7);
        if REGION.twelve {
            fields = fields.push(dropdown(
                REGION.periods.to_vec(),
                Some(REGION.periods[usize::from(time.hour() >= 12)].clone()),
                "Period",
                move |v| {
                    Op::Time(
                        Some(time.hour() % 12 + 12 * u32::from(v == REGION.periods[1])),
                        None,
                    )
                },
            ));
        }
        return (
            "Choose time",
            column![
                fields,
                row![
                    back,
                    primary("Set time", Some(msg(Op::AcceptTime)), p, false)
                ]
                .align_y(Center)
                .spacing(12)
            ]
            .spacing(20)
            .into(),
        );
    }
    let title = format!("{} {}", REGION.months[d.month0() as usize], d.year());
    let mut cal = column![
        row![
            tool("M15 5l-7 7 7 7", "Previous month", msg(Op::Month(false)), p),
            text(title)
                .font(font(true))
                .size(16)
                .center()
                .width(Fill)
                .color(p.ink),
            tool("M9 5l7 7-7 7", "Next month", msg(Op::Month(true)), p)
        ]
        .align_y(Center)
    ]
    .spacing(3);
    cal = cal.push(iced::widget::Row::with_children((0..7).map(|i| {
        text(clip(REGION.days[(REGION.first + i) % 7], 4))
            .size(12)
            .color(p.muted)
            .center()
            .width(Fill)
            .into()
    })));
    let first = d.with_day(1).unwrap();
    let offset = (first.weekday().num_days_from_sunday() as usize + 7 - REGION.first) % 7;
    let today = chrono::Local::now().date_naive();
    let selected = pick.original;
    for week in 0..6 {
        let mut r = row![].spacing(3);
        for n in week * 7..week * 7 + 7 {
            let cell: View<'static> =
                if let Some(day) = d.with_day((n + 1usize).saturating_sub(offset) as u32) {
                    let active = day == selected;
                    button(
                        text(day.day().to_string())
                            .center()
                            .width(Fill)
                            .size(14)
                            .font(font(active || day == today))
                            .color(if active || day == today {
                                p.blue
                            } else {
                                p.ink
                            }),
                    )
                    .padding([6, 0])
                    .width(Fill)
                    .style(flat(if active { p.active } else { p.side }, p.field, 7.))
                    .on_press(msg(Op::Day(day)))
                    .into()
                } else {
                    space().width(Fill).into()
                };
            r = r.push(cell);
        }
        cal = cal.push(r);
    }
    (
        "Choose date",
        cal.push(row![
            back,
            space().width(Fill),
            action("Today", msg(Op::Day(today)), p)
        ])
        .into(),
    )
}
fn reminder(n: u32) -> &'static str {
    match n {
        0 => "At start",
        300 => "5 min",
        900 => "15 min",
        1800 => "30 min",
        3600 => "1 hour",
        7200 => "2 hours",
        86400 => "1 day",
        172800 => "2 days",
        604800 => "1 week",
        _ => "Custom",
    }
}
pub(super) fn when(e: &Event) -> String {
    let s = &e.spec;
    let (start, end) = (local(s.start), local(s.end - i64::from(s.all_day)));
    let same = start.date_naive() == end.date_naive();
    let day = REGION.date(start.date_naive());
    let last = REGION.date(end.date_naive());
    if s.all_day {
        return if same {
            format!("{day}  ·  All day")
        } else {
            format!("{day} – {last}  ·  All day")
        };
    }
    let a = REGION.time(start.time());
    let b = REGION.time(end.time());
    if same {
        format!("{day}  ·  {a} – {b}")
    } else {
        format!("{day}  ·  {a} – {last}  ·  {b}")
    }
}
fn summary(item: &Plan) -> String {
    match &item.data {
        PlanData::Event(e) => when(e),
        PlanData::Poll(q) => format!(
            "{}  ·  {}  ·  {}",
            if q.public { "Public" } else { "Anonymous" },
            if q.multi {
                "Choose several"
            } else {
                "Choose one"
            },
            format_args!(
                "{}  {}",
                REGION.date(local(item.end).date_naive()),
                REGION.time(local(item.end).time())
            )
        ),
    }
}
impl App {
    fn plan_form(&self, section: Section, f: &Form, group: bool, p: Colors) -> View<'static> {
        let poll = section == Section::Polls;
        let mut out = column![
            caption(if poll { "Question" } else { "Event name" }, p),
            field(
                if poll {
                    "Ask the group…"
                } else {
                    "What’s happening?"
                },
                &f.title,
                Field::Title,
                p
            )
        ]
        .spacing(8);
        if poll {
            out = out.push(caption(format!("Choices   {} / 10", f.choices.len()), p));
            for (n, s) in f.choices.iter().enumerate() {
                let mut line = row![field(&format!("Choice {}", n + 1), s, Field::Choice(n), p)]
                    .align_y(Center);
                if f.choices.len() > 2 {
                    line = line.push(tool(CLOSE, "Remove choice", msg(Op::Choice(Some(n))), p));
                }
                out = out.push(line);
            }
            if f.choices.len() < 10 {
                out = out.push(action("+  Add choice", msg(Op::Choice(None)), p));
            }
            out = out
                .push(option("Allow multiple choices", f.multi, Toggle::Multi, p))
                .push(option("Anonymous voting", !f.public, Toggle::Public, p))
                .push(caption(
                    if f.public {
                        "Voters’ names are visible with results."
                    } else {
                        "Only vote totals are shown."
                    },
                    p,
                ));
        } else {
            out = out.push(option("All day", f.spec.all_day, Toggle::AllDay, p));
        }
        let presets = if poll {
            [("1 hour", 3600), ("1 day", 86400), ("1 week", 604800)]
        } else {
            [
                ("In 2 hours", 7200),
                ("Tomorrow", 86400),
                ("Next week", 604800),
            ]
        };
        out = out
            .push(line(p))
            .push(caption(
                if poll {
                    "Closes within 14 days  ·  Local time"
                } else {
                    "Local time"
                },
                p,
            ))
            .push(dropdown(
                presets.iter().map(|(s, _)| s.to_string()).collect(),
                None,
                if poll {
                    "Set deadline from now…"
                } else {
                    "Set start from now…"
                },
                move |v| Op::Offset(presets.iter().find(|x| x.0 == v).map_or(3600, |x| x.1)),
            ));
        if !poll {
            out = out.push(date(
                "Starts",
                &f.start_day,
                &f.start_time,
                true,
                f.spec.all_day,
                p,
            ));
        }
        out = out.push(date(
            if poll { "Deadline" } else { "Ends" },
            &f.end_day,
            &f.end_time,
            false,
            f.spec.all_day,
            p,
        ));
        if poll {
            return out
                .push(caption(
                    "Questions and choices are fixed once published.",
                    p,
                ))
                .into();
        }
        let s = &f.spec;
        out = out
            .push(line(p))
            .push(caption("Details", p))
            .push(field("Place", &s.location, Field::Location, p))
            .push(field("Street address", &s.address, Field::Address, p))
            .push(field("Description", &s.description, Field::Description, p));
        if let Some(media) = &f.photo {
            out = out.push(self.picture(media, 126.));
        }
        let mut cover = row![action(
            if f.photo.is_some() {
                "Change photo"
            } else {
                "+  Event photo"
            },
            msg(Op::Pick),
            p
        )];
        if matches!(f.photo, Some(Media::Encoded(..))) {
            cover = cover.push(action("Undo", msg(Op::Clear), p));
        }
        out = out.push(cover);
        out = out.push(option("Schedule a GroupMe call", s.call, Toggle::Call, p));
        if f.editing.is_none() {
            use chat_service::Cadence::*;
            let options = [
                ("Does not repeat", None),
                ("Daily", Some(Daily)),
                ("Weekly", Some(Weekly)),
                ("Monthly", Some(Monthly)),
                ("Yearly", Some(Yearly)),
            ];
            out = out.push(caption("Repeat", p)).push(dropdown(
                options.iter().map(|x| x.0.into()).collect(),
                options
                    .iter()
                    .find(|x| x.1 == f.cadence)
                    .map(|x| x.0.into()),
                "Repeat",
                move |v| Op::Repeat(options.iter().find(|x| x.0 == v).and_then(|x| x.1)),
            ));
            if f.cadence.is_some() {
                out = out
                    .push(caption("Occurrences including the first  ·  2–99", p))
                    .push(field("Total occurrences", &f.count, Field::Count, p));
            } else if group {
                out = out.push(field(
                    "Capacity (optional)",
                    &f.capacity,
                    Field::Capacity,
                    p,
                ));
                if !f.capacity.is_empty() {
                    out = out.push(option("Enable waitlist", s.waitlist, Toggle::Waitlist, p));
                }
            }
        }
        out = out.push(caption("Reminders", p));
        let mut reminders = row![].spacing(8);
        for index in 0..2 {
            let values = std::iter::once("None".to_string())
                .chain(
                    chat_service::REMINDERS
                        .iter()
                        .filter(|n| !s.reminders.contains(n) || s.reminders.get(index) == Some(n))
                        .map(|n| reminder(*n).into()),
                )
                .collect();
            let current = s.reminders.get(index).map(|n| reminder(*n).to_string());
            reminders = reminders.push(dropdown(
                values,
                current,
                if index == 0 {
                    "None"
                } else {
                    "Second reminder"
                },
                move |v| {
                    Op::Reminder(
                        index,
                        chat_service::REMINDERS
                            .into_iter()
                            .find(|n| reminder(*n) == v),
                    )
                },
            ));
        }
        out = out.push(reminders);
        for (n, l) in s.links.iter().enumerate() {
            out = out
                .push(
                    row![
                        field("Link name", &l.name, Field::Link(n, false), p),
                        tool(CLOSE, "Remove link", msg(Op::Link(Some(n))), p)
                    ]
                    .align_y(Center),
                )
                .push(field("https://", &l.url, Field::Link(n, true), p));
        }
        if s.links.len() < 7 {
            out = out.push(action("+  Add link", msg(Op::Link(None)), p));
        }
        out.into()
    }

    pub(super) fn plan_inline(
        &self,
        id: Id,
        i: usize,
        key: &PlanKey,
        fallback: &str,
        p: Colors,
    ) -> View<'static> {
        let b = &self.chats[i].board;
        let card = if let Some(item) = b.items.get(key) {
            self.plan_card(id, i, item, false, p)
        } else {
            let error = b.errors.get(key);
            let stub = column![
                caption(section_name(key.0), p),
                text(clip(fallback, 96)).size(15).color(p.ink)
            ]
            .spacing(6);
            if let Some(error) = error {
                stub.push(caption(error, p))
                    .push(action("Retry", msg(Op::Fetch(i, key.clone())), p))
                    .into()
            } else {
                let k = key.clone();
                iced::widget::sensor(stub.push(caption("Loading…", p)))
                    .on_show(move |_| msg(Op::Fetch(i, k.clone())))
                    .into()
            }
        };
        container(card)
            .padding(15)
            .width(Fill)
            .max_width(440)
            .style(panel(p.side, 13.))
            .into()
    }
    fn plan_card(&self, id: Id, i: usize, item: &Plan, full: bool, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let b = &c.board;
        let now = chrono::Local::now().timestamp();
        let state = item.phase(now);
        let active = state == Phase::Active;
        let can = active && !b.busy && !c.archived && self.active.caps.send;
        let me = &self.active.me.id;
        let key = &item.key;
        let creator = if item.creator == *me {
            "You"
        } else if c.peer.as_ref() == Some(&item.creator) {
            &c.name
        } else {
            c.members
                .iter()
                .flatten()
                .find(|u| u.id == item.creator)
                .map_or("Group member", |u| u.name.as_str())
        };
        let mut out = column![
            row![
                icon(path(key.0), p.blue, 19., false),
                text(clip(creator, 26)).size(13).color(p.blue),
                space().width(Fill),
                caption(phase_name(key.0, state), p)
            ]
            .align_y(Center)
            .spacing(7),
            text(item.title.clone())
                .font(font(true))
                .size(18)
                .color(p.ink),
            caption(summary(item), p)
        ]
        .spacing(9)
        .width(Fill);
        match &item.data {
            PlanData::Poll(q) => {
                let results = state == Phase::Past || !q.selected.is_empty();
                for o in &q.options {
                    let mine = q.selected.contains(&o.id);
                    let mut r = row![
                        icon(
                            if mine {
                                "M4 12l5 5L20 6"
                            } else if q.multi {
                                "M5 5h14v14H5z"
                            } else {
                                "M20 12a8 8 0 1 1-16 0 8 8 0 1 1 16 0"
                            },
                            if mine { p.blue } else { p.muted },
                            16.,
                            false
                        ),
                        text(o.title.clone()).size(15).width(Fill).color(if mine {
                            p.blue
                        } else {
                            p.ink
                        })
                    ]
                    .spacing(8)
                    .align_y(Center);
                    if results && let Some(n) = o.count {
                        r = r.push(caption(n.to_string(), p));
                    }
                    out = out.push(
                        button(r)
                            .padding(10)
                            .width(Fill)
                            .style(flat(if mine { p.active } else { p.field }, p.rule, 9.))
                            .on_press_maybe(
                                (can && (!mine || q.multi))
                                    .then(|| msg(Op::Vote(i, key.clone(), o.id.clone()))),
                            ),
                    );
                    if full && results && q.public {
                        for uid in &o.voters {
                            out = out.push(self.reactor(id, c, uid, p));
                        }
                    }
                }
                if active {
                    out = out.push(caption(
                        if b.busy {
                            "Saving…"
                        } else if results {
                            "Vote recorded  ·  Tap to change"
                        } else {
                            "Select a choice to vote and see results"
                        },
                        p,
                    ));
                }
            }
            PlanData::Event(e) => {
                let s = &e.spec;
                if let Some(url) = &e.cover {
                    let media = Media::Remote(url.clone());
                    out = out.push(clickable(
                        self.picture(&media, 200.),
                        Msg::View(Action::Show(id, media)),
                    ));
                }
                if !s.location.is_empty() {
                    out = out.push(text(s.location.clone()).size(15).color(p.ink));
                }
                if full && !s.address.is_empty() {
                    out = out.push(caption(&s.address, p));
                }
                if !s.description.is_empty() {
                    out = out.push(
                        text(if full {
                            s.description.clone()
                        } else {
                            clip(&s.description, 112)
                        })
                        .size(14)
                        .color(p.ink),
                    );
                }
                if e.series.is_some() {
                    out = out.push(caption("Recurring event", p));
                }
                if s.call {
                    out = out.push(caption("GroupMe call scheduled", p));
                }
                if full {
                    for link in &s.links {
                        if link.url.starts_with("https://") && web_url(&link.url).is_some() {
                            out = out.push(action(&link.name, Msg::Url(link.url.clone()), p));
                        } else {
                            out = out.push(caption(&link.name, p));
                        }
                    }
                    if !s.reminders.is_empty() {
                        out = out.push(caption(
                            format!(
                                "GroupMe reminders   {}",
                                s.reminders
                                    .iter()
                                    .map(|n| reminder(*n))
                                    .collect::<Vec<_>>()
                                    .join("  ·  ")
                            ),
                            p,
                        ));
                    }
                    if e.series.is_some() && active {
                        out = out.push(option(
                            "Apply RSVP or cancellation to the series",
                            self.desktop.planner.series,
                            Toggle::Series,
                            p,
                        ));
                        let count = calendar::entries(std::slice::from_ref(c))
                            .iter()
                            .filter(|r| r.event.series == e.series)
                            .count();
                        out=out.push(caption(if self.desktop.planner.series {format!("Entire series · {count} loaded. Other occurrences may also change.")}else{format!("Only this occurrence · {count} loaded in this series.")},p));
                    }
                }
                let answer = e.answer(me);
                let waiting = answer == Some(Rsvp::Waiting);
                let count = s.capacity.map_or_else(
                    || format!("{} going", e.going_count),
                    |n| format!("{} of {n} going", e.going_count),
                );
                out = out.push(caption(
                    if waiting {
                        format!("{count}  ·  On waitlist")
                    } else {
                        count
                    },
                    p,
                ));
                if active && e.deadline.is_none_or(|d| d > now) {
                    out = out.push(self.rsvp_choices(
                        i,
                        item,
                        e,
                        full && self.desktop.planner.series,
                        p,
                    ));
                    if full && answer.is_some() {
                        out = out.push(caption("Select your response again to clear it.", p));
                    }
                } else if active {
                    out = out.push(caption("RSVPs closed", p));
                }
                if full {
                    for (a, title) in [
                        (Rsvp::Going, "Going"),
                        (Rsvp::Maybe, "Maybe"),
                        (Rsvp::Declined, "Can’t go"),
                        (Rsvp::Waiting, "Waitlist"),
                    ] {
                        if e.people.iter().any(|x| x.1 == a) {
                            out = out.push(caption(title, p));
                            for (uid, _) in e.people.iter().filter(|x| x.1 == a) {
                                out = out.push(self.reactor(id, c, uid, p));
                            }
                        }
                    }
                }
            }
        }
        if !full {
            if let Some(error) = b.errors.get(key) {
                out = out.push(caption(error, p));
            }
            out = out.push(action("View details", detail(id, i, key), p));
        }
        out.into()
    }

    pub(super) fn plans_dialog(
        &self,
        id: Id,
        i: usize,
        p: Colors,
    ) -> (&'static str, View<'static>) {
        let f = &self.desktop.planner;
        let c = &self.chats[i];
        let s = f.section;
        let poll = s == Section::Polls;
        let mut title = section_name(s);
        let new = if poll { "New poll" } else { "New event" };
        let mut header = column![].spacing(8);
        let mut content = column![].spacing(10).width(Fill);
        let mut footer = column![].spacing(8);
        let ready = !f.loading && !c.board.busy;
        match &f.page {
            Page::List => {
                header = header.push(choices::tabs(
                    [Phase::Active, Phase::Past, Phase::Cancelled]
                        .map(|tab| (phase_name(s, tab), f.tab == tab, msg(Op::Tab(tab)))),
                    p,
                ));
                let now = chrono::Local::now().timestamp();
                let mut items = c
                    .board
                    .items
                    .values()
                    .filter(|x| x.key.0 == s && x.phase(now) == f.tab)
                    .collect::<Vec<_>>();
                items.sort_by_key(|x| match &x.data {
                    PlanData::Poll(_) => x.end,
                    PlanData::Event(e) => e.spec.start,
                });
                if f.tab != Phase::Active {
                    items.reverse();
                }
                if items.is_empty() && !f.loading && f.error.is_empty() {
                    content = content.push(
                        container(caption(
                            format!(
                                "No {} {} here",
                                phase_name(s, f.tab).to_lowercase(),
                                if poll { "polls" } else { "events" }
                            ),
                            p,
                        ))
                        .padding(24)
                        .center_x(Fill),
                    );
                }
                for item in items {
                    let mut desc = column![
                        text(item.title.clone())
                            .font(font(true))
                            .color(p.ink)
                            .size(16),
                        caption(summary(item), p)
                    ]
                    .spacing(4)
                    .width(Fill);
                    if let PlanData::Event(e) = &item.data
                        && !e.spec.location.is_empty()
                    {
                        desc = desc.push(caption(&e.spec.location, p));
                    }
                    content = content.push(
                        button(
                            row![
                                icon(path(s), p.blue, 22., false),
                                desc,
                                icon("M9 5l7 7-7 7", p.muted, 15., false)
                            ]
                            .align_y(Center)
                            .spacing(12),
                        )
                        .width(Fill)
                        .padding(14)
                        .style(flat(p.field, p.active, 10.))
                        .on_press(detail(id, i, &item.key)),
                    );
                }
                if c.can_post(&self.active.me.id) && self.active.caps.send {
                    footer = footer.push(primary(new, Some(create(id, i, s)), p, false));
                }
            }
            Page::Form => {
                let editing = f.form.editing.is_some();
                if let Some(pick) = f.form.picker {
                    return picker(pick, p);
                }
                title = if editing { "Edit event" } else { new };
                content = content.push(self.plan_form(s, &f.form, c.group, p));
                footer = footer.push(primary(
                    if editing {
                        "Save changes"
                    } else if poll {
                        "Post poll"
                    } else {
                        "Create event"
                    },
                    ready.then(|| msg(Op::Submit)),
                    p,
                    false,
                ));
            }
            Page::Detail(k) => {
                title = if poll { "Poll" } else { "Event" };
                let key = PlanKey(s, k.clone());
                let end = if poll {
                    "End poll now"
                } else if f.series {
                    "Cancel series"
                } else {
                    "Cancel event"
                };
                if let Some(item) = c.board.items.get(&key) {
                    if f.confirm {
                        content = content
                            .push(
                                text(format!("{end} for everyone?\n“{}”", item.title))
                                    .size(17)
                                    .color(p.ink),
                            )
                            .push(caption("This cannot be undone.", p));
                        footer = footer
                            .push(primary(end, ready.then(|| msg(Op::Submit)), p, true))
                            .push(action("Go back", msg(Op::Confirm(false)), p));
                    } else {
                        content = content.push(self.plan_card(id, i, item, true, p));
                        if item.creator == self.active.me.id
                            && item.phase(chrono::Local::now().timestamp()) == Phase::Active
                            && self.active.caps.send
                            && ready
                            && !c.board.errors.contains_key(&key)
                        {
                            let mut tools = row![].spacing(8);
                            if !poll {
                                tools =
                                    tools.push(chip("Edit event", false, Some(msg(Op::Edit)), p));
                            }
                            footer = footer.push(tools.push(chip(
                                end,
                                false,
                                Some(msg(Op::Confirm(true))),
                                p,
                            )));
                        }
                    }
                } else if !f.loading {
                    content = content.push(caption("This item is unavailable.", p));
                }
                if !f.confirm {
                    footer = footer.push(action(
                        if poll { "All polls" } else { "All events" },
                        browse(id, i, s),
                        p,
                    ));
                }
            }
        }
        if !f.error.is_empty() {
            footer = footer.push(
                text(f.error.clone())
                    .color(if p.base.r < 0.5 {
                        rgb(0xffa3ac)
                    } else {
                        rgb(0xa3293c)
                    })
                    .size(14),
            );
        }
        if f.loading {
            content = content.push(caption("Loading…", p));
        }
        let scroll = container(
            scrollable(container(content).padding(if f.page == Page::List {
                iced::Padding::default()
            } else {
                iced::Padding::new(1.).right(14)
            }))
            .direction(rail_direction())
            .style(rail_style),
        )
        .height(if f.confirm {
            iced::Length::Shrink
        } else {
            Fill
        })
        .max_height(430);
        (title, column![header, scroll, footer].spacing(8).into())
    }
}

impl App {
    pub(super) fn rsvp_choices(
        &self,
        i: usize,
        item: &Plan,
        e: &Event,
        series: bool,
        p: Colors,
    ) -> View<'static> {
        let c = &self.chats[i];
        let can = !c.board.busy && !c.archived && self.active.caps.send;
        let answer = e.answer(&self.active.me.id);
        let waiting = answer == Some(Rsvp::Waiting);
        let s = &e.spec;
        let key = &item.key;
        let mut choices = row![].spacing(5);
        for (a, mut label) in [
            (Rsvp::Going, "Going"),
            (Rsvp::Maybe, "Maybe"),
            (Rsvp::Declined, "Can’t go"),
        ] {
            let chosen = answer == Some(a) || (waiting && a == Rsvp::Going);
            let mut enabled = can;
            if a == Rsvp::Going && waiting {
                label = "Waiting";
            } else if a == Rsvp::Going && e.full() && !chosen {
                if s.waitlist {
                    label = "Waitlist";
                } else {
                    label = "Full";
                    enabled = false;
                }
            }
            let path = match a {
                Rsvp::Going if !waiting && (chosen || !e.full()) => choices::CHECK,
                Rsvp::Going => choices::CLOCK,
                Rsvp::Maybe => "M8 8a4 4 0 1 1 6 3l-2 2v2M12 19v.5",
                _ => CLOSE,
            };
            let ink = if chosen {
                p.blue
            } else if enabled {
                p.ink
            } else {
                p.muted
            };
            choices = choices.push(
                button(
                    container(
                        row![
                            icon(path, ink, 16., false),
                            text(label).font(font(chosen)).size(14).color(ink)
                        ]
                        .align_y(Center)
                        .spacing(5),
                    )
                    .center_x(Fill),
                )
                .padding([8, 2])
                .width(Fill)
                .on_press_maybe(
                    enabled
                        .then(|| msg(Op::Answer(i, key.clone(), (!chosen).then_some(a), series))),
                )
                .style(flat(
                    if chosen { p.active } else { Color::TRANSPARENT },
                    p.field,
                    6.,
                )),
            );
        }
        choices.into()
    }
}
