//! Desktop choices share the keyboard-aware button used by the rest of the app.
use super::*;
use iced::widget::column;

pub(super) const CHECK: &str = "M4 12l5 5L20 6";
pub(super) const NEXT: &str = "M9 5l7 7-7 7";
pub(super) const LOCK: &str = "M5 10h14v11H5ZM8 10V7a4 4 0 0 1 8 0v3M12 14v3";
pub(super) const CLOCK: &str = "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 6v6l4 2";

pub(super) fn section(path: &str, title: &str, p: Colors) -> View<'static> {
    row![
        icon(path, p.blue, 17., false),
        text(title.to_owned())
            .size(14)
            .font(font(true))
            .color(p.ink)
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

pub(super) fn tabs(
    items: impl IntoIterator<Item = (&'static str, bool, Msg)>,
    p: Colors,
) -> View<'static> {
    let mut strip = row![];
    for (name, on, message) in items {
        let ink = if on { p.blue } else { p.muted };
        strip = strip.push(
            button(column![
                container(text(name).size(14).color(ink).font(font(on)))
                    .center_x(Fill)
                    .padding([9, 2]),
                container(space())
                    .height(2)
                    .width(Fill)
                    .style(panel(if on { ink } else { p.rule }, 1.))
            ])
            .width(Fill)
            .padding(0)
            .on_press(message)
            .style(flat(Color::TRANSPARENT, p.active, 5.)),
        );
    }
    strip.into()
}

/// A single value at rest. Disclosure keeps the choices in normal Tab order,
/// even inside scrollable dialogs. Only an explicit choice changes the draft.
pub(super) fn selector<T: PartialEq, S: Into<String>>(
    title: &str,
    current: T,
    options: impl IntoIterator<Item = (T, S)>,
    open: bool,
    toggle: Msg,
    select: impl Fn(T) -> Msg,
    p: Colors,
) -> View<'static> {
    let mut value = String::from("Unavailable");
    let mut entries = column![];
    for (key, label) in options {
        let selected = current == key;
        if !selected && !open {
            continue;
        }
        let name = label.into();
        if selected {
            value.clone_from(&name);
        }
        if open {
            let mark = if selected {
                icon(CHECK, p.blue, 16., false)
            } else {
                space().width(16).into()
            };
            entries = entries.push(
                button(
                    row![
                        mark,
                        text(name)
                            .width(Fill)
                            .size(14)
                            .font(font(selected))
                            .color(if selected { p.blue } else { p.ink })
                    ]
                    .spacing(9)
                    .align_y(Center),
                )
                .padding([9, 10])
                .width(Fill)
                .style(flat(Color::TRANSPARENT, p.active, 5.))
                .on_press(select(key)),
            );
        }
    }
    let heading = button(
        row![
            text(title.to_owned()).size(14).color(p.ink),
            text(value)
                .size(14)
                .font(font(true))
                .color(p.blue)
                .width(Fill)
                .align_x(iced::Right),
            icon(
                if open {
                    "M5 15l7-7 7 7"
                } else {
                    "M5 9l7 7 7-7"
                },
                p.muted,
                15.,
                false
            )
        ]
        .spacing(10)
        .align_y(Center),
    )
    .padding([10, 9])
    .width(Fill)
    .style(flat(p.base, p.active, 7.))
    .on_press(toggle);
    // Keep the trigger in the same widget tree position as the list opens.
    let mut body = column![heading];
    if open {
        body = body.push(line(p)).push(entries);
    }
    tab::disclosure(container(body).style(panel(p.base, 7.)).into(), open)
}

pub(super) fn check(label: &str, on: bool, message: Msg, p: Colors) -> View<'static> {
    let mark = container(if on {
        icon(CHECK, p.blue, 15., false)
    } else {
        space().into()
    })
    .center(19)
    .style(move |_| container::Style {
        border: Border::default()
            .rounded(5)
            .width(1.5)
            .color(if on { p.blue } else { p.muted }),
        ..Default::default()
    });
    button(
        row![mark, text(label.to_owned()).size(14).color(p.ink)]
            .align_y(Center)
            .spacing(7),
    )
    .on_press(message)
    .padding([6, 1])
    .style(flat(Color::TRANSPARENT, p.active, 5.))
    .into()
}

pub(super) fn switch(label: &str, on: bool, message: Msg, p: Colors) -> View<'static> {
    let thumb = container(space())
        .width(14)
        .height(14)
        .style(panel(if on { p.base } else { p.muted }, 7.));
    let track = container(thumb)
        .padding(3)
        .width(35)
        .height(20)
        .align_x(if on { iced::Right } else { iced::Left })
        .style(move |_| container::Style {
            background: Some(if on { p.blue } else { p.side }.into()),
            border: Border::default()
                .rounded(10)
                .width(1)
                .color(if on { p.blue } else { p.muted }),
            ..Default::default()
        });
    button(
        row![
            text(label.to_owned()).width(Fill).size(14).color(p.ink),
            track
        ]
        .spacing(8)
        .align_y(Center),
    )
    .padding([7, 2])
    .width(Fill)
    .style(flat(Color::TRANSPARENT, p.active, 6.))
    .on_press(message)
    .into()
}
