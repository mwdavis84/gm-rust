use super::*;
use crate::app::manage::{Management, Selector};
use iced::widget::column;

fn note(s: impl Into<String>, p: Colors) -> View<'static> {
    text(s.into()).size(13).color(p.muted).into()
}
fn heading(s: impl Into<String>, p: Colors) -> View<'static> {
    text(s.into()).size(15).font(font(true)).color(p.ink).into()
}
pub(super) fn view(
    app: &App,
    id: Id,
    f: &Management,
    g: &GroupInfo,
    uid: &str,
    p: Colors,
) -> View<'static> {
    let allowed = app.active.service.supports_join_decisions();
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
        if g.admission.ask == Some(true) && !g.admission.question.is_empty() {
            body = body
                .push(heading("Current join question", p))
                .push(note(g.admission.question.clone(), p));
        }
        if !allowed {
            body = body.push(note(
                "Use GroupMe to approve or decline. Refresh here after a decision.",
                p,
            ))
        }
        for r in &f.requests {
            let chosen = f.chosen.contains(r);
            let mut content = column![
                text(r.user.name.clone())
                    .size(15)
                    .font(font(true))
                    .color(p.ink)
                    .width(Fill),
            ]
            .spacing(6);
            if let Some(n) = r.mutuals {
                content = content.push(note(
                    if n == 1 {
                        "1 mutual group".into()
                    } else {
                        format!("{n} mutual groups")
                    },
                    p,
                ))
            }
            if let Some(answer) = &r.answer {
                content = content.push(text(answer.clone()).size(14).color(p.ink))
            }
            body = body.push(line(p)).push(
                button(
                    row![
                        app.face(id, &r.user.name, 36., r.user.photo.as_deref(), false),
                        content.width(Fill),
                        if !allowed {
                            View::from(space().width(0))
                        } else if chosen {
                            icon(choices::CHECK, p.blue, 20., false)
                        } else {
                            icon("M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0", p.muted, 20., false)
                        }
                    ]
                    .align_y(Center)
                    .spacing(10),
                )
                .width(Fill)
                .padding([10, 7])
                .style(flat(
                    if chosen { p.active } else { Color::TRANSPARENT },
                    p.field,
                    7.,
                ))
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
            // Decisions stay reachable even for a long list of applicants.
            return column![
                container(
                    scrollable(container(body).padding(iced::Padding::default().right(12)))
                        .style(rail_style)
                )
                .max_height(436),
            ]
            .spacing(10)
            .push(note("Select one or more requests to review.", p))
            .push(
                row![
                    primary(
                        &format!("Approve ({})", f.chosen.len()),
                        decide(true),
                        p,
                        false
                    ),
                    primary(
                        &format!("Decline ({})", f.chosen.len()),
                        decide(false),
                        p,
                        true
                    )
                ]
                .spacing(8),
            )
            .into();
        }
    } else {
        let (before, policy) = f
            .policy
            .clone()
            .unwrap_or_else(|| (g.admission.clone(), g.admission.clone()));

        body = body.push(choices::section(choices::LOCK, "Group access", p));
        if let Some(on) = policy.searchable
            && !policy.campus
        {
            body = body.push(choices::selector(
                "Discovery",
                on,
                [(false, "Hidden"), (true, "Searchable")],
                f.selector == Some(Selector::Visibility),
                edit(Edit::Expand(Selector::Visibility)),
                |value| {
                    let mut next = policy.clone();
                    next.searchable = Some(value);
                    edit(Edit::Policy(before.clone(), next))
                },
                p,
            ));
        }
        if let Some(on) = policy.approval {
            body = body.push(choices::selector(
                "Who can join",
                on,
                [(false, "Anyone"), (true, "Approval required")],
                f.selector == Some(Selector::Joining),
                edit(Edit::Expand(Selector::Joining)),
                |value| {
                    let mut next = policy.clone();
                    next.approval = Some(value);
                    if !value {
                        next.ask = before.ask.map(|_| false);
                        next.question.clear()
                    }
                    edit(Edit::Policy(before.clone(), next))
                },
                p,
            ));
            if on {
                if let Some(ask) = policy.ask {
                    let mut next = policy.clone();
                    next.ask = Some(!ask);
                    if ask {
                        next.question.clear()
                    } else {
                        next.question = before.question.clone()
                    }
                    body = body.push(choices::check(
                        "Ask a join question",
                        ask,
                        edit(Edit::Policy(before.clone(), next)),
                        p,
                    ));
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
                            body =
                                body.push(note("Enter a question or clear Ask a join question.", p))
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
            .push(settings::request_row(
                go(Page::Requests),
                p,
                app.desktop.requests.count(&app.chats[app.index(id)].id),
            ))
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
    .max_height(540)
    .into()
}
