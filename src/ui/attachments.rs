use super::*;
use crate::{
    compose::{Display, Inline, SIZE},
    viewer::{Canvas, Viewer},
};
use iced::widget::column;
use iced::widget::{responsive, rich_text, span};
pub(super) const GALLERY: &str = "M2 7v13q0 2 2 2h14M6 3h16v15H6ZM6 14l5-5 4 4 2-2 5 5M17 7h.01";
const PLAY: &str = "M7 4v16l13-8Z";
const DOWNLOAD: &str = "M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5";
const PLUS: &str = "M5 12h14M12 5v14";
const MINUS: &str = "M5 12h14";

impl App {
    pub(super) fn mention_text(
        &self,
        e: &Entry,
        s: &str,
        offset: usize,
        color: Color,
        p: Colors,
    ) -> View<'static> {
        let mut spans = vec![];
        let mut pos = 0;
        let mut mentions: Vec<_> = e
            .mentions
            .iter()
            .filter(|m| m.range.start >= offset && m.range.end <= offset + s.len())
            .collect();
        if mentions.is_empty() {
            return text(s.to_owned())
                .size(15)
                .color(color)
                .wrapping(text::Wrapping::WordOrGlyph)
                .shaping(text::Shaping::Advanced)
                .into();
        }
        mentions.sort_by_key(|m| m.range.start);
        for m in mentions {
            let range = m.range.start - offset..m.range.end - offset;
            if pos > range.start {
                continue;
            }
            if let Some(name) = s.get(range.clone()) {
                spans.push(span::<(), Font>(s[pos..range.start].to_owned()).color(color));
                spans.push(span(name.to_owned()).font(font(true)).color(p.blue));
                pos = range.end;
            }
        }
        spans.push(span(s[pos..].to_owned()).color(color));
        rich_text(spans)
            .size(15)
            .wrapping(text::Wrapping::WordOrGlyph)
            .into()
    }
    fn editor(&self, id: Id, i: usize, c: &Chat, p: Colors) -> View<'static> {
        let display = Display::new(&c.draft);
        let images = display
            .icons
            .iter()
            .map(|(_, icon)| self.glyph(icon, SIZE, p))
            .collect();
        let submit = c
            .candidates()
            .get(c.suggestion)
            .map(|u| Msg::Mention(id, i, (*u).clone()))
            .unwrap_or(Msg::Send(i));
        let field = if id == self.main {
            "compose".to_owned()
        } else {
            format!("compose-{i}")
        };
        let input = text_input("Write a message", &display.shown)
            .id(field)
            .size(SIZE)
            .font(font(false))
            .style(input(p))
            .padding(4)
            .on_input(move |s| Msg::Draft(i, s))
            .on_submit(submit);
        Element::new(Inline {
            chat: i,
            can_paste: self.active.caps.images,
            blocked: self.layers.open(id)
                || self
                    .picker
                    .as_ref()
                    .is_some_and(|(window, _)| *window == id),
            input: input.into(),
            display,
            images,
            caret: c.caret.clone(),
        })
    }
    pub(super) fn compose_box(&self, id: Id, i: usize, c: &Chat, p: Colors) -> View<'static> {
        let mut above = column![].spacing(3);
        let mut panel_content = column![];
        if let Some(n) = c.sending_images() {
            above = above.push(
                text(format!(
                    "Sending {n} image{}",
                    if n == 1 { "" } else { "s" }
                ))
                .size(13)
                .color(p.muted),
            );
        }
        if c.loading_members && c.query.is_some() {
            above = above.push(text("Looking up members…").size(13).color(p.muted));
        }
        for (j, u) in c.candidates().into_iter().enumerate() {
            let label = row![
                self.portrait(id, &u.name, 24., None, u.photo.as_deref()),
                text(clip(&u.name, 32))
                    .size(14)
                    .font(font(true))
                    .color(p.ink)
            ]
            .align_y(Center)
            .spacing(9);
            above = above.push(
                button(label)
                    .width(Fill)
                    .padding([4, 9])
                    .style(flat(
                        if j == c.suggestion { p.active } else { p.base },
                        p.field,
                        6.,
                    ))
                    .on_press(Msg::Mention(id, i, u.clone())),
            );
        }
        let mut tray = row![].spacing(8);
        for (j, m) in c.attachments.iter().enumerate() {
            let card = clickable(
                container(self.thumb(m, 64.))
                    .center(66)
                    .style(panel(p.base, 9.))
                    .into(),
                Msg::View(Action::Show(id, m.clone())),
            );
            let remove = button(container(icon(CLOSE, Color::WHITE, 13., false)).center(21))
                .style(flat(rgb(0x25292f), rgb(0xc44154), 13.))
                .padding(0)
                .on_press(Msg::Remove(i, j));
            tray = tray.push(stack![
                container(card).width(72).height(72).align_bottom(72),
                container(remove).align_right(72)
            ]);
        }
        if c.preparing > 0 {
            tray = tray.push(text("Preparing…").size(13).color(p.muted));
        }
        let tray: View<'static> = if c.attachments.is_empty() && c.preparing == 0 {
            space().height(0).into()
        } else {
            scrollable(tray)
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::new().width(5).scroller_width(4),
                ))
                .style(rail_style)
                .width(Fill)
                .height(80)
                .into()
        };
        let ready = !c.writing
            && !c.loading
            && c.preparing == 0
            && (!c.draft.trim().is_empty() || !c.attachments.is_empty());
        let mut controls = row![].spacing(7).align_y(Center);
        if self.active.caps.images {
            controls = controls.push(tool(
                PHOTO,
                "Attach up to 10 images · Ctrl V to paste",
                Msg::Browse(i),
                p,
            ));
        }
        controls = controls
            .push(self.editor(id, i, c, p))
            .push(tool(SMILE, "Emoji and PowerUps", Msg::Picker(id, None), p))
            .push(
                button(icon(SEND, Color::WHITE, 19., false))
                    .on_press_maybe(ready.then_some(Msg::Send(i)))
                    .padding(9)
                    .style(flat(
                        rgb(if ready { 0x007ab9 } else { 0x3886b5 }),
                        rgb(0x007dc1),
                        9.,
                    )),
            );
        panel_content = panel_content.push(tray).push(controls);
        column![
            container(above).width(Fill),
            container(panel_content)
                .padding(8)
                .style(panel(p.field, 12.))
        ]
        .into()
    }
    fn thumb(&self, m: &Media, w: f32) -> View<'static> {
        match m {
            Media::Remote(u) => self.pool.view(
                self.active.service.image_key(u, Some(200)),
                None,
                w,
                w,
                false,
            ),
            Media::Encoded(key, data) => {
                self.pool.view(key.clone(), Some(data.clone()), w, w, false)
            }
            Media::Illustration(data) => svg(svg::Handle::from_memory(*data))
                .width(w)
                .height(w)
                .into(),
            Media::Video { preview, .. } => preview
                .as_ref()
                .map(|s| self.pool.view(s.clone(), None, w, w, false))
                .unwrap_or_else(|| space().width(w).height(w).into()),
        }
    }
    fn video_tile(&self, i: usize, m: &Media, p: Colors, w: f32, h: f32) -> View<'static> {
        let Media::Video { url, preview } = m else {
            unreachable!()
        };
        let poster = preview
            .as_ref()
            .map(|s| self.pool.view(s.clone(), None, w, h, false))
            .unwrap_or_else(|| space().width(w).height(h).into());
        let play = container(icon(PLAY, Color::WHITE, 22., true))
            .center(43)
            .style(panel(Color::from_rgba(0., 0., 0., 0.72), 24.));
        let tile = stack![
            container(poster).style(panel(p.field, 9.)),
            container(play)
                .width(Fill)
                .height(Fill)
                .align_x(Center)
                .align_y(Center)
        ];
        clickable(tile.into(), Msg::View(Action::Play(i, url.clone())))
    }
    pub(super) fn message_media(&self, id: Id, i: usize, m: &Media, p: Colors) -> View<'static> {
        if matches!(m, Media::Video { .. }) {
            self.video_tile(i, m, p, 302., 170.)
        } else {
            clickable(
                self.picture(m, 302.),
                Msg::View(Action::Show(id, m.clone())),
            )
        }
    }

    fn gallery_grid(&self, id: Id, i: usize, width: f32, p: Colors) -> View<'_> {
        let g = &self.chats[i].gallery;
        let cols = ((width - 10.) / 118.).floor().clamp(3., 6.) as usize;
        let pitch = ((width - 10.) / cols as f32).floor();
        let d = (pitch - 6.).max(16.);
        Element::new(List {
            len: g.items.len().div_ceil(cols),
            fixed: Some(pitch),
            revision: 0,
            measure: None,
            key: Box::new(move |j| hash((self.epoch, i, j, g.items.len(), cols, self.dark))),
            build: Box::new(move |j| {
                let mut tiles = row![].spacing(6);
                for item in g.items.iter().skip(j * cols).take(cols) {
                    let m = &item.image;
                    let tile = if matches!(m, Media::Video { .. }) {
                        self.video_tile(i, m, p, d, d)
                    } else {
                        clickable(
                            container(self.thumb(m, d))
                                .center(d)
                                .style(panel(p.field, 6.))
                                .into(),
                            Msg::View(Action::Show(id, m.clone())),
                        )
                    };
                    tiles = tiles.push(tile);
                }
                tiles.into()
            }),
            from_bottom: true,
            prefetch: (!g.done && !g.loading && g.error.is_none())
                .then_some(Msg::View(Action::More(self.epoch, i))),
        })
    }
    pub(super) fn gallery_view(&self, id: Id, p: Colors) -> View<'_> {
        let i = self.index(id);
        let c = &self.chats[i];
        let gallery = &c.gallery;
        let header = row![
            text("Gallery").font(font(true)).size(21).color(p.ink),
            container(
                text(clip(&c.name, 26))
                    .wrapping(text::Wrapping::None)
                    .size(14)
                    .color(p.muted)
            )
            .clip(true)
            .width(Fill),
            tool(CLOSE, "Close gallery", Msg::View(Action::Close(id)), p)
        ]
        .align_y(Center)
        .spacing(13);
        let mut grid = column![].spacing(8);
        if !gallery.items.is_empty() {
            grid = grid.push(responsive(move |size| {
                scrollable(self.gallery_grid(id, i, size.width, p))
                    .height(Fill)
                    .width(Fill)
                    .direction(rail_direction())
                    .style(rail_style)
                    .into()
            }));
        } else if gallery.done {
            grid = grid.push(container(text("No shared images yet").color(p.muted)).center(Fill));
        } else {
            grid = grid.push(space().height(Fill));
        }
        let status: View<'_> = if gallery.error.is_some() {
            action(
                "Couldn’t load gallery · Retry",
                Msg::View(Action::More(self.epoch, i)),
                p,
            )
        } else if gallery.loading {
            text("Loading gallery…").color(p.muted).size(13).into()
        } else if gallery.items.is_empty() && !gallery.done {
            action(
                "Load earlier media",
                Msg::View(Action::More(self.epoch, i)),
                p,
            )
        } else if !c.notice.is_empty() {
            text(c.notice.clone()).size(13).color(p.muted).into()
        } else {
            text(format!("{} items", gallery.items.len()))
                .color(p.muted)
                .size(13)
                .into()
        };
        grid = grid.push(container(status).height(32).align_y(Center));
        let dialog = container(column![header, line(p), grid].spacing(13))
            .padding(18)
            .max_width(820)
            .max_height(700)
            .width(Fill)
            .height(Fill)
            .style(panel(p.base, 14.));
        opaque(
            mouse_area(
                container(opaque(dialog))
                    .padding(20)
                    .center(Fill)
                    .style(panel(Color::from_rgba(0., 0., 0., 0.56), 0.)),
            )
            .on_press(Msg::View(Action::Close(id))),
        )
    }
    pub(super) fn lightbox(&self, id: Id, v: &Viewer, p: Colors) -> View<'static> {
        let content = match &v.image {
            Media::Remote(url) => self.pool.view(url.clone(), None, 1., 1., false),
            Media::Encoded(k, b) => self.pool.view(k.clone(), Some(b.clone()), 1., 1., false),
            Media::Illustration(data) => svg(svg::Handle::from_memory(*data))
                .width(Fill)
                .height(Fill)
                .into(),
            Media::Video { .. } => unreachable!(),
        };
        let canvas: View<'static> = Element::new(Canvas {
            id,
            serial: v.serial,
            content,
            scale: v.scale,
        });
        let controls = row![
            tool(MINUS, "Zoom out", Msg::View(Action::Zoom(id, 0.8)), p),
            button(
                text(format!("{:.0}%", v.scale * 100.))
                    .size(14)
                    .color(p.ink)
            )
            .on_press(Msg::View(Action::Zoom(id, 0.)),)
            .style(flat(p.field, p.rule, 6.))
            .padding([7, 11]),
            tool(PLUS, "Zoom in", Msg::View(Action::Zoom(id, 1.25)), p),
            space().width(Fill),
            tool(DOWNLOAD, "Save original", Msg::View(Action::Save(id)), p),
            tool(CLOSE, "Close image · Esc", Msg::View(Action::Close(id)), p)
        ]
        .align_y(Center)
        .spacing(7);
        let bar = container(controls)
            .padding([9, 15])
            .style(panel(p.side, 0.));
        let mut view = column![bar, canvas];
        let key = match &v.image {
            Media::Remote(key) | Media::Encoded(key, _) => Some(key),
            _ => None,
        };
        if let Some(message) = key.and_then(|k| self.pool.status(k)) {
            view = view.push(container(text(message).color(Color::WHITE).size(14)).padding(10));
        }
        if !v.status.is_empty() {
            view = view
                .push(container(text(v.status.clone()).color(Color::WHITE).size(14)).padding(12));
        }
        opaque(
            container(view)
                .width(Fill)
                .height(Fill)
                .style(panel(rgb(0x111317), 0.)),
        )
    }
}
