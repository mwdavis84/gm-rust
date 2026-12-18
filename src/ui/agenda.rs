use super::*;
use crate::app::calendar::{Filter, Op::*, Selector, entries, msg};
use crate::regional::REGION;
use chat_service::{Phase, Rsvp};
use chrono::{Datelike, Days, Local};
use iced::widget::column;
use planning::local;

fn note(s: impl Into<String>, p: Colors) -> View<'static> {
    text(s.into()).size(13).color(p.muted).into()
}
impl App {
    pub(super) fn agenda(&self, p: Colors) -> View<'static> {
        let cal = &self.desktop.calendar;
        let rows = entries(&self.chats);
        let available = self.desktop.panel.is_none();
        let now = Local::now().timestamp();
        let me = &self.active.me.id;
        let mut body = column![note(
            "Partial calendar · Only loaded events appear. Select an event for details and RSVP.",
            p
        )]
        .spacing(10)
        .width(Fill);
        if !available {
            body = body.push(note(
                "Close the dialog in the other window to open chats or respond.",
                p,
            ));
        }
        if let Some(alert) = cal.alerts.last() {
            body = body.push(action(&format!("{alert} · Dismiss"), msg(Dismiss), p))
        }
        if cal.series.is_some() {
            body=body.push(action("‹  Back to calendar",msg(Series(None)),p)).push(note("Loaded series · Times compared with the first loaded occurrence. RSVPs here affect one date.",p));
        } else {
            let (a, b) = cal.range();
            let title = if cal.week {
                format!("{} – {}", REGION.date(a), REGION.date(b - Days::new(1)))
            } else {
                format!("{} {}", REGION.months[a.month0() as usize], a.year())
            };
            body = body
                .push(
                    row![
                        action("‹", msg(Step(-1)), p),
                        text(title)
                            .color(p.ink)
                            .font(font(true))
                            .size(17)
                            .width(Fill),
                        action("›", msg(Step(1)), p),
                        action("Today", msg(Step(0)), p)
                    ]
                    .align_y(Center),
                )
                .push(choices::tabs(
                    [
                        ("Month", !cal.week, msg(Week(false))),
                        ("Week", cal.week, msg(Week(true))),
                    ],
                    p,
                ))
                .push(
                    text_input("Find an event, chat or attendee", &cal.search)
                        .on_input(|s| msg(Search(s)))
                        .padding(9)
                        .size(14)
                        .style(manage::field_style(p)),
                );
            let statuses = [
                (Filter::All, "All events"),
                (Filter::Unanswered, "Unanswered"),
                (Filter::Answer(Rsvp::Going), "Going"),
                (Filter::Answer(Rsvp::Maybe), "Maybe"),
                (Filter::Answer(Rsvp::Declined), "Declined"),
                (Filter::Answer(Rsvp::Waiting), "Waitlist"),
                (Filter::Cancelled, "Cancelled"),
            ];
            body = body.push(choices::selector(
                "Response",
                cal.filter,
                statuses,
                cal.selector == Some(Selector::Status),
                msg(Expand(Selector::Status)),
                |v| msg(Filter(v)),
                p,
            ));
            let mut seen = std::collections::BTreeSet::new();
            let mut groups = vec![(None, "All chats".to_owned())];
            for r in &rows {
                if seen.insert(r.i) {
                    groups.push((Some(r.i), clip(&self.chats[r.i].name, 28)))
                }
            }
            if seen.len() > 1 || cal.chat.is_some() {
                body = body.push(choices::selector(
                    "Chat",
                    cal.chat,
                    groups,
                    cal.selector == Some(Selector::Conversation),
                    msg(Expand(Selector::Conversation)),
                    |v| msg(Chat(v)),
                    p,
                ))
            }
        }
        let mut date = None;
        for r in rows
            .iter()
            .filter(|r| cal.matches(r, &self.chats[r.i], me, now))
        {
            let (i, item, e) = (r.i, r.item, r.event);
            let chat = &self.chats[i];
            let start = local(e.spec.start);
            if date != Some(start.date_naive()) {
                date = Some(start.date_naive());
                body = body.push(
                    text(format!(
                        "{}  ·  {}",
                        REGION.days[start.weekday().num_days_from_sunday() as usize],
                        REGION.date(start.date_naive())
                    ))
                    .size(14)
                    .font(font(true))
                    .color(p.blue),
                );
            }
            let phase = item.phase(now);
            let state = match phase {
                Phase::Cancelled => "Cancelled",
                Phase::Past => "Past",
                _ => match e.answer(me) {
                    None if e.deadline.is_some_and(|d| d <= now) => "RSVP closed",
                    None => "Unanswered",
                    Some(Rsvp::Going) => "Going",
                    Some(Rsvp::Maybe) => "Maybe",
                    Some(Rsvp::Declined) => "Declined",
                    Some(Rsvp::Waiting) => "Waitlist",
                },
            };
            let field = Selector::Event(i, item.key.clone());
            let expanded = cal.selector.as_ref() == Some(&field);
            let armed = cal.reminders.contains(&(i, r.occurrence()));
            let mut summary = column![
                row![
                    text(item.title.clone())
                        .size(17)
                        .font(font(true))
                        .color(p.ink)
                        .width(Fill),
                    text(state).size(13).color(p.blue),
                    icon(
                        if expanded {
                            "M5 15l7-7 7 7"
                        } else {
                            "M5 9l7 7 7-7"
                        },
                        p.muted,
                        16.,
                        false
                    )
                ]
                .spacing(9)
                .align_y(Center),
                row![
                    icon(choices::CLOCK, p.muted, 15., false),
                    note(
                        format!("{} · Local UTC{}", plans::when(e), start.offset()),
                        p
                    )
                ]
                .spacing(7)
                .align_y(Center),
                row![
                    icon("M4 4h16v13H9l-5 4ZM8 9h8M8 12h5", p.muted, 15., false),
                    note(clip(&chat.name, 45), p)
                ]
                .spacing(7)
                .align_y(Center)
            ]
            .spacing(7);
            if armed {
                summary = summary.push(note("Reminder set · 10 minutes before", p))
            }
            if expanded && !e.spec.zone.is_empty() {
                summary = summary.push(note(format!("Event zone · {}", e.spec.zone), p))
            }
            if cal.series.is_some()
                && let Some(first) = rows.iter().find(|s| s.i == i && s.event.series == e.series)
                && (first.event.spec.zone != e.spec.zone
                    || local(first.event.spec.start).time() != start.time()
                    || first.item.title != item.title
                    || first.event.spec.end.saturating_sub(first.event.spec.start)
                        != e.spec.end.saturating_sub(e.spec.start))
            {
                summary = summary.push(note("Different time, zone or title in this series", p))
            }
            if phase == Phase::Active
                && e.answer(me) != Some(Rsvp::Declined)
                && let Some(other) = rows.iter().find(|s| {
                    !(s.i == i && s.item.key == item.key)
                        && s.item.phase(now) == Phase::Active
                        && s.event.answer(me) != Some(Rsvp::Declined)
                        && s.event.spec.start < e.spec.end
                        && e.spec.start < s.event.spec.end
                })
            {
                summary = summary.push(
                    text(format!("Overlaps with {}", other.item.title))
                        .size(14)
                        .color(p.blue),
                );
            }
            if let Some(error) = chat.board.errors.get(&item.key) {
                summary = summary.push(note(error, p))
            }
            let toggle = button(summary)
                .padding(13)
                .width(Fill)
                .style(flat(p.base, p.field, 10.))
                .on_press(msg(Expand(field)));
            let mut card = column![toggle];
            if expanded {
                let mut options = column![].spacing(6);
                if phase == Phase::Active && available && e.deadline.is_none_or(|d| d > now) {
                    options = options.push(self.rsvp_choices(i, item, e, false, p));
                }
                let mut controls = if available {
                    row![
                        action("Open chat", msg(Source(i)), p),
                        action("Details", msg(Visit(i, item.key.clone(), false)), p)
                    ]
                } else {
                    row![]
                };
                if cal.series.is_none()
                    && let Some(id) = &e.series
                {
                    controls =
                        controls.push(action("Series", msg(Series(Some((i, id.clone())))), p))
                }
                if available && chat.can_post(me) && self.active.caps.send {
                    controls = controls.push(action(
                        "Duplicate",
                        msg(Visit(i, item.key.clone(), true)),
                        p,
                    ))
                }
                if phase == Phase::Active && (armed || e.spec.start.saturating_sub(600) > now) {
                    controls = controls.push(action(
                        if armed {
                            "Remove local reminder"
                        } else {
                            "Remind here · 10 min"
                        },
                        msg(Remind(i, r.occurrence())),
                        p,
                    ))
                }
                card = card
                    .push(line(p))
                    .push(container(options.push(controls.wrap())).padding(8));
            }
            body = body.push(tab::disclosure(
                container(card).width(Fill).style(panel(p.base, 11.)).into(),
                expanded,
            ));
        }
        if date.is_none() {
            body = body.push(note(
                "No matching events. Open a chat’s Calendar to load more.",
                p,
            ))
        }
        let card = column![
            row![
                icon(plans::CALENDAR, p.blue, 23., false),
                text("My Calendar")
                    .font(font(true))
                    .color(p.ink)
                    .size(22)
                    .width(Fill),
                action("Close", msg(Open(false)), p)
            ]
            .align_y(Center)
            .spacing(8),
            scrollable(container(body).padding([0, 10])).height(Fill),
            note(
                "Local reminders appear in CrabMe while running. GroupMe reminders are separate.",
                p
            )
        ]
        .spacing(12);
        opaque(
            mouse_area(
                container(opaque(
                    container(card)
                        .width(Fill)
                        .max_width(660)
                        .max_height(820)
                        .padding(16)
                        .style(panel(p.side, 15.)),
                ))
                .padding(12)
                .center(Fill)
                .style(panel(Color::BLACK.scale_alpha(0.48), 0.)),
            )
            .on_press(msg(Open(false))),
        )
    }
}
