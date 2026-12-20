use super::*;
use crate::compose::{Display, Inline, SIZE};
use iced::widget::column;

pub(super) fn remaining(body: &str, p: Colors) -> View<'static> {
    let left = chat_service::MESSAGE_LIMIT as isize - chat_service::message_len(body) as isize;
    text(if left < 0 {
        format!("{} over limit", -left)
    } else {
        format!("{left} left")
    })
    .color(if left < 0 { p.ink } else { p.muted })
    .size(12)
    .into()
}

impl App {
    pub(super) fn correction_box(
        &self,
        id: Id,
        i: usize,
        form: &edits::Correction,
        p: Colors,
    ) -> View<'static> {
        use edits::Op;
        let title = if form.mid.is_some() {
            "Edit message"
        } else {
            "Edit unsent message"
        };
        let mut body = column![
            row![
                text(title).size(14).font(font(true)).color(p.ink),
                space().width(Fill),
                remaining(&form.edit.body, p)
            ]
            .align_y(Center)
        ]
        .spacing(5);
        if form.saving {
            return body.push(text("Saving…").size(14).color(p.muted)).into();
        }
        let display = Display::new(&form.edit.body);
        let images = display
            .icons
            .iter()
            .map(|(_, icon)| self.glyph(icon, SIZE, p))
            .collect();
        let field = text_input("Message", &display.shown)
            .id(format!("correct-{id:?}"))
            .size(SIZE)
            .font(font(false))
            .style(input(p))
            .padding(4)
            .on_input(move |s| Msg::Draft(i, s))
            .on_submit(Msg::Correct(i, Op::Save(id)));
        let editor: View<'static> = Element::new(Inline {
            ink: p.ink,
            suggesting: false,
            chat: i,
            can_paste: false,
            blocked: self.layers.open(id),
            input: field.into(),
            display,
            images,
            caret: form.caret.clone(),
        });
        body = body.push(
            container(editor.map(move |msg| match msg {
                Msg::Draft(_, s) => Msg::Correct(i, Op::Input(s)),
                other => other,
            }))
            .padding(8)
            .style(panel(p.field, 12.)),
        );
        if !form.error.is_empty() {
            body = body.push(text(form.error.clone()).size(13).color(p.ink));
        }
        body.push(row![
            action("Cancel", Msg::Correct(i, Op::Cancel(id)), p),
            action("Save", Msg::Correct(i, Op::Save(id)), p)
        ])
        .into()
    }

    pub(super) fn recovery_box(
        &self,
        id: Id,
        i: usize,
        c: &Chat,
        f: &sending::Failure,
        p: Colors,
    ) -> View<'static> {
        use sending::Op;
        let uncertain = f.progress.uncertain();
        let status = if uncertain {
            if c.loading {
                "Checking delivery…"
            } else if f.checked {
                "Not found in recent history. Retrying may post twice."
            } else {
                "Delivery uncertain. Check history before retrying."
            }
        } else if (0..f.draft.images.len()).any(|j| f.progress.percent(j) < 100) {
            "Upload failed"
        } else {
            "Not sent"
        };
        let mut summary = clip(&f.draft.body.replace('\n', " "), 56);
        if !f.draft.images.is_empty() {
            summary.push_str(&format!(" · {} attached", f.draft.images.len()));
        }
        if let Some(pin) = &f.draft.place {
            summary.push_str(&format!(" · {}", pin.name()));
        }
        let mut body = column![
            text(status).size(14).font(font(true)).color(p.ink),
            text(summary).size(13).color(p.ink)
        ]
        .spacing(3);
        if !uncertain {
            body = body.push(text(f.reason.clone()).size(13).color(p.muted));
        }
        if !c.loading && !c.writing {
            let mut buttons = row![].align_y(Center);
            if f.discarding {
                body = body.push(text("Discard this unsent copy?").size(13).color(p.ink));
                buttons = buttons
                    .push(action("Cancel", Msg::Recover(i, Op::Cancel), p))
                    .push(action("Discard copy", Msg::Recover(i, Op::Confirm), p));
            } else {
                if uncertain && !f.checked {
                    buttons = buttons.push(action("Check delivery", Msg::Recover(i, Op::Check), p));
                } else {
                    buttons = buttons.push(action(
                        if uncertain { "Retry anyway" } else { "Retry" },
                        Msg::Recover(i, Op::Retry),
                        p,
                    ));
                    if !uncertain {
                        buttons = buttons.push(action(
                            "Edit",
                            Msg::Correct(i, edits::Op::Open(id, None)),
                            p,
                        ));
                    }
                }
                buttons = buttons.push(action("Discard", Msg::Recover(i, Op::Discard), p));
            }
            body = body.push(buttons);
        }
        body.into()
    }
}
