use super::*;
use iced::widget::column;
impl App {
    pub(super) fn timeline(&self, id: Id, i: usize, p: Colors) -> View<'_> {
        let c = &self.chats[i];
        if !c.loaded && c.loading {
            let mut placeholders = column![].spacing(31);
            for w in [192., 248., 168., 222.] {
                let bar = |width| {
                    container(space())
                        .width(width)
                        .height(11)
                        .style(panel(p.field, 6.))
                };
                placeholders = placeholders.push(
                    row![
                        container(space()).center(36).style(panel(p.field, 18.)),
                        column![bar(95.), bar(w)].spacing(10)
                    ]
                    .spacing(12),
                );
            }
            return container(placeholders)
                .align_bottom(Fill)
                .width(Fill)
                .padding(26)
                .into();
        }
        if c.entries.is_empty() || !c.loaded {
            return container(
                text(if c.notice.is_empty() {
                    "No messages"
                } else {
                    "Unable to load messages"
                })
                .size(14)
                .color(p.muted),
            )
            .center(Fill)
            .into();
        }
        let day = move |j: usize| j == 0 || c.entries[j - 1].day != c.entries[j].day;
        let mut seek = None;
        let jump = self.fx.jumps.get(&id).map(|(serial, target)| {
            let distance = target
                .as_ref()
                .and_then(|mid| c.entries.iter().position(|m| m.id == *mid))
                .map(|j| {
                    let d = std::rc::Rc::new(std::cell::Cell::new(0.));
                    seek = Some((j, d.clone()));
                    d
                });
            (*serial, distance)
        });
        let list: View<'_> = Element::new(List {
            seek,
            len: c.entries.len(),
            fixed: None,
            revision: hash((self.epoch, i, c.revision)),
            measure: Some(Box::new(move |j| (&c.entries[j].height, day(j)))),
            key: Box::new(move |j| {
                let e = &c.entries[j];
                hash((
                    self.epoch,
                    i,
                    c.snapshot,
                    &e.id,
                    e.version,
                    &c.default_reaction,
                    e.mine
                        .then_some((&self.active.me.name, &self.active.me.photo)),
                    day(j),
                    c.boundary.as_ref() == Some(&e.id),
                    (self.dark, self.look, self.backdrop(i).is_some()),
                    self.scale(id).to_bits(),
                ))
            }),
            build: Box::new(move |j| {
                let entry = self.entry(id, i, j, p);
                if c.boundary.as_ref() == Some(&c.entries[j].id) {
                    column![
                        row![
                            line(p),
                            text("Unread messages")
                                .size(12)
                                .font(font(true))
                                .color(p.blue),
                            line(p)
                        ]
                        .align_y(Center)
                        .spacing(8),
                        entry
                    ]
                    .spacing(6)
                    .into()
                } else {
                    entry
                }
            }),
            from_bottom: false,
            prefetch: (c.more && !c.paging && !c.loading && !c.page_error)
                .then_some(Msg::Older(self.epoch, i)),
        });
        let mut rows = column![];
        if c.page_error {
            rows = rows.push(action(
                "Couldn’t load earlier messages · Retry",
                Msg::Older(self.epoch, i),
                p,
            ));
        } else if c.paging {
            rows = rows.push(
                container(text("Loading earlier messages…").size(13).color(p.muted))
                    .center_x(Fill)
                    .height(26),
            );
        }
        rows = rows.push(list);
        if let Some(pending) = &c.pending {
            rows = rows.push(self.pending_row(id, i, pending, p));
        }
        let mut history = scrollable(
            container(rows)
                .padding(iced::Padding::new(0.).left(22).right(19).top(18))
                .width(Fill),
        )
        .height(Fill)
        .direction(rail_direction())
        .style(rail_style)
        .anchor_bottom();
        if id == self.main {
            history = history.id("thread");
        } else {
            history = history.id(format!("thread-{i}"));
        }
        let track: View<'_> = Element::new(crate::motion::Thread {
            child: history.into(),
            id,
            chat: i,
            epoch: self.epoch,
            tail: c.tail,
            pointers: self.fx.pointers.clone(),
            offsets: self.fx.offsets.clone(),
            restore: self.fx.restore.get(&id).copied(),
            return_offset: self.fx.returns.get(&id).cloned(),
            jump,
        });
        let mut view = stack![track];
        if self.fx.away.contains(&id) && !self.fx.moving.contains(&id) {
            let bg = if c.unread > 0 {
                rgb(0x007fbe)
            } else {
                rgb(0x626d79)
            };
            let arrow = button(icon("M12 4v16M5 13l7 7 7-7", Color::WHITE, 21., false))
                .on_press(Msg::Bottom(id))
                .padding(10)
                .style(flat(bg, rgb(0x168ac3), 24.));
            view = view.push(
                container(arrow)
                    .padding([
                        12,
                        if id == self.main && self.desktop.narrow {
                            14
                        } else {
                            28
                        },
                    ])
                    .align_right(Fill)
                    .align_bottom(Fill),
            );
        }
        view.into()
    }
}
