use super::*;
use crate::app::manage::Management;
use iced::widget::column;

fn note(s: impl Into<String>, p: Colors) -> View<'static> {
    text(s.into()).size(13).color(p.muted).into()
}
fn heading(s: impl Into<String>, p: Colors) -> View<'static> {
    text(s.into()).size(15).font(font(true)).color(p.ink).into()
}
pub(super) fn view(f: &Management, g: &GroupInfo, uid: &str, p: Colors) -> View<'static> {
    let mut body = column![row![
        action("‹  Settings", go(Page::Settings), p),
        space().width(Fill),
        action("Refresh", go(f.page), p)
    ]]
    .spacing(10);
    if f.page == Page::Requests {
        if f.loading {
            return body.push(note("Loading requests…", p)).into();
        }
        if f.requests.is_empty() && f.error.is_empty() {
            body = body.push(note("No pending requests", p))
        }
        let allowed = g.actionable_requests.is_some();
        if !allowed {
            body = body.push(note(
                "Use GroupMe to approve or decline. Refresh here after a decision.",
                p,
            ))
        }
        for r in &f.requests {
            let chosen = f.chosen.contains(r);
            let mut content = column![
                row![
                    heading(&r.user.name, p),
                    space().width(Fill),
                    text(if chosen { "Selected" } else { "Pending" })
                        .color(p.blue)
                        .size(13)
                ]
                .align_y(Center),
                note(
                    r.mutuals.map_or_else(
                        || "Mutual groups unavailable".into(),
                        |n| format!("{n} mutual groups")
                    ),
                    p
                )
            ]
            .spacing(6);
            if let Some(answer) = &r.answer {
                content = content.push(text(answer.clone()).size(14).color(p.ink))
            }
            body = body.push(
                button(content)
                    .width(Fill)
                    .padding(14)
                    .style(flat(if chosen { p.active } else { p.field }, p.active, 10.))
                    .on_press_maybe(allowed.then(|| edit(Edit::Choose(r.clone())))),
            )
        }
        if allowed && !f.requests.is_empty() {
            let decide = |approve| {
                (!f.chosen.is_empty()).then(|| {
                    review(Change::Decide {
                        requests: f.chosen.clone(),
                        approve,
                    })
                })
            };
            body = body
                .push(note("Select one or more requests to review.", p))
                .push(
                    row![
                        primary("Approve", decide(true), p, false),
                        primary("Decline", decide(false), p, true)
                    ]
                    .spacing(8),
                )
        }
    } else {
        let (before, policy) = f
            .policy
            .clone()
            .unwrap_or_else(|| (g.admission.clone(), g.admission.clone()));
        let update = |next| Some(edit(Edit::Policy(before.clone(), next)));
        body = body.push(heading("Who can find this group", p));
        if let Some(on) = policy.searchable
            && !policy.campus
        {
            let visibility = |value| {
                let mut next = policy.clone();
                next.searchable = Some(value);
                update(next)
            };
            body = body.push(
                row![
                    chip("Hidden", !on, visibility(false), p),
                    chip("Searchable", on, visibility(true), p)
                ]
                .spacing(6),
            )
        }
        body = body.push(heading("Who can join", p));
        if let Some(on) = policy.approval {
            let join = |value| {
                let mut next = policy.clone();
                next.approval = Some(value);
                if !value {
                    next.ask = before.ask;
                    next.question = before.question.clone()
                }
                update(next)
            };
            body = body.push(
                row![
                    chip("Anyone", !on, join(false), p),
                    chip("Approval required", on, join(true), p)
                ]
                .spacing(6),
            );
            if on {
                if let Some(ask) = policy.ask {
                    let question = |value| {
                        let mut next = policy.clone();
                        next.ask = Some(value);
                        if !value {
                            next.question = before.question.clone()
                        }
                        update(next)
                    };
                    body = body.push(
                        row![
                            chip("No question", !ask, question(false), p),
                            chip("Ask a question", ask, question(true), p)
                        ]
                        .spacing(6),
                    );
                    if ask {
                        let old = before.clone();
                        let current = policy.clone();
                        body = body.push(
                            text_input("Default join question", &policy.question)
                                .on_input(move |s| {
                                    let mut next = current.clone();
                                    next.question = s;
                                    edit(Edit::Policy(old.clone(), next))
                                })
                                .padding(9)
                                .size(14)
                                .style(field_style(p)),
                        );
                        if policy.question != before.question && policy.question.trim().is_empty() {
                            body = body.push(note("Enter a question or choose No question.", p))
                        }
                    }
                } else {
                    body = body.push(note("Join question settings unavailable.", p))
                }
            }
        }
        let audience = column![
            text("Audience preview")
                .font(font(true))
                .size(13)
                .color(p.blue),
            text(policy.audience()).size(14).color(p.ink)
        ]
        .spacing(5);
        body = body.push(
            container(audience)
                .padding(12)
                .width(Fill)
                .style(panel(p.active, 10.)),
        );
        if before != g.admission {
            body = body.push(note(
                "Settings changed. Refresh to load the current policy.",
                p,
            ))
        }
        let change = Change::Admission {
            before,
            after: policy,
        };
        body = body
            .push(primary(
                "Review changes",
                g.validate(uid, &change).is_ok().then(|| review(change)),
                p,
                false,
            ))
            .push(link("Join requests", go(Page::Requests), p, false))
            .push(line(p))
            .push(heading("Group details", p));
        if let Some(n) = g.limit {
            body = body.push(note(format!("{} of {n} members", g.members.len()), p))
        }
        if let Some(category) = &g.category {
            body = body.push(note(category, p))
        }
        for location in &g.locations {
            body = body.push(note(location, p))
        }
        body = body.push(note(
            "Use GroupMe to manage locations, categories and campus visibility.",
            p,
        ));
    }
    container(
        scrollable(container(body).padding(iced::Padding::default().right(12))).style(rail_style),
    )
    .max_height(410)
    .into()
}
