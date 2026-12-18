use super::*;
use iced::widget::column;
impl App {
    pub(super) fn glyph(&self, which: &Icon, size: f32, p: Colors) -> View<'static> {
        self.fading_glyph(which, size, p, 1.)
    }
    pub(super) fn fading_glyph(
        &self,
        which: &Icon,
        size: f32,
        p: Colors,
        alpha: f32,
    ) -> View<'static> {
        match which {
            Icon::Power(pack, n) => match self.active.service.power_image(*pack, *n) {
                Some(Media::Remote(key)) => self.pool.faded(key, size, alpha),
                Some(Media::Illustration(bytes)) => svg(svg::Handle::from_memory(bytes))
                    .opacity(alpha)
                    .width(size)
                    .height(size)
                    .into(),
                _ => text("◇").size(size).color(p.blue).into(),
            },
            Icon::Unicode(s) if s == "❤️" || s == "❤" => {
                icon(HEART, rgb(0xeb5871).scale_alpha(alpha), size * 0.85, true)
            }
            Icon::Unicode(s) => container(
                text(s.clone())
                    .font(if cfg!(windows) {
                        Font::with_name("Segoe UI Emoji")
                    } else {
                        Font::DEFAULT
                    })
                    .shaping(text::Shaping::Advanced)
                    .size(size * 0.8)
                    .color(p.ink.scale_alpha(alpha)),
            )
            .center(size)
            .into(),
        }
    }
    pub(super) fn picker_view(
        &self,
        id: Id,
        target: &Option<String>,
        group: bool,
        p: Colors,
    ) -> View<'static> {
        let i = self.index(id);
        use crate::app::signals::{Op, msg};
        let choose = |icon: Icon| {
            if group {
                msg(Op::Choose(icon))
            } else {
                match target {
                    Some(mid) => Msg::React(i, mid.clone(), icon),
                    None => Msg::Insert(i, icon),
                }
            }
        };
        let term = self.fx.picker_search.trim().to_lowercase();
        let title = if group {
            "Choose a PowerUp"
        } else if target.is_some() {
            "React to message"
        } else {
            "Emoji"
        };
        let mut content = column![
            row![
                text(title).size(17).font(font(true)).color(p.ink),
                space().width(Fill),
                tool(
                    CLOSE,
                    "Close",
                    if group {
                        msg(Op::Pick(false))
                    } else {
                        Msg::Dismiss
                    },
                    p
                )
            ]
            .align_y(Center),
            container(
                row![
                    icon(SEARCH, p.muted, 16., false),
                    text_input("Search emoji and PowerUps", &self.fx.picker_search)
                        .id("emoji-search")
                        .on_input(Msg::EmojiSearch)
                        .style(input(p))
                        .padding(0)
                        .size(14)
                ]
                .align_y(Center)
                .spacing(9)
            )
            .padding([8, 10])
            .style(panel(p.base, 7.))
        ]
        .spacing(8);
        if target.is_some() && !group && self.chats[i].group {
            let current = &self.chats[i].default_reaction;
            content = content.push(
                button(
                    row![
                        self.glyph(current, 24., p),
                        text("Group default").size(14).color(p.ink)
                    ]
                    .spacing(10)
                    .align_y(Center),
                )
                .padding(6)
                .style(flat(p.field, p.active, 6.))
                .on_press(choose(current.clone())),
            );
        }
        let mut choices = row![].spacing(3);
        let mut count = 0;
        for (value, name) in [
            ("❤️", "heart love"),
            ("👍", "thumbs up like"),
            ("🤣", "laugh lol"),
            ("🎉", "party celebrate"),
            ("🔥", "fire hot"),
            ("😮", "surprise wow"),
            ("👀", "eyes"),
            ("😭", "cry sad"),
            ("🥺", "plead"),
            ("🙏", "pray thanks"),
            ("💀", "skull"),
            ("🫶", "hands heart"),
            ("🤬", "angry"),
            ("💅", "nails"),
            ("🫠", "melt smile"),
        ] {
            if group || (!name.contains(&term) && !value.contains(&term)) {
                continue;
            }
            let item = Icon::Unicode(value.into());
            count += 1;
            choices = choices.push(
                button(self.glyph(&item, 28., p))
                    .padding(5)
                    .style(flat(p.side, p.active, 6.))
                    .on_press(choose(item)),
            );
        }
        if count > 0 {
            content = content.push(choices.wrap())
        }
        if let Some(pack) = self.packs.get(self.pack) {
            let n = self.packs.len();
            let label = if term.is_empty() {
                format!("PowerUps  ·  {}", clip(&pack.name, 18))
            } else {
                "Search results".into()
            };
            content = content.push(line(p)).push(
                row![
                    action("‹", Msg::Pack((self.pack + n - 1) % n), p),
                    text(label).color(p.ink).size(14).width(Fill),
                    action("›", Msg::Pack((self.pack + 1) % n), p)
                ]
                .align_y(Center),
            );
            let mut grid = row![].spacing(3);
            let mut rail = row![].spacing(5);
            let mut hits = 0;
            for (index, category) in self.packs.iter().enumerate() {
                let image = if let Some(url) = &category.cover {
                    self.pool.view(
                        format!("pack-{}:{url}", if self.dark { "light" } else { "dark" }),
                        None,
                        26.,
                        26.,
                        false,
                    )
                } else {
                    self.glyph(&Icon::Power(category.id, 0), 26., p)
                };
                rail = rail.push(tooltip(
                    button(image)
                        .padding(6)
                        .style(flat(
                            if index == self.pack && term.is_empty() {
                                p.active
                            } else {
                                p.side
                            },
                            p.field,
                            9.,
                        ))
                        .on_press(Msg::Pack(index)),
                    container(text(category.name.clone()).size(12).color(p.ink))
                        .padding(5)
                        .style(panel(p.field, 5.)),
                    tooltip::Position::Top,
                ));
                if term.is_empty() && index != self.pack {
                    continue;
                }
                let all = category.name.to_lowercase().contains(&term);
                for (j, label) in category.labels.iter().enumerate() {
                    if !all && !label.to_lowercase().contains(&term) {
                        continue;
                    }
                    hits += 1;
                    let icon = Icon::Power(category.id, j as u32);
                    grid = grid.push(tooltip(
                        button(self.glyph(&icon, 36., p))
                            .padding(5)
                            .style(flat(p.side, p.active, 6.))
                            .on_press(choose(icon)),
                        container(text(label.clone()).size(12).color(p.ink))
                            .style(panel(p.field, 5.))
                            .padding(4),
                        tooltip::Position::FollowCursor,
                    ));
                }
            }
            if hits == 0 {
                grid = grid.push(text("No matching PowerUps").size(14).color(p.muted))
            }
            content = content
                .push(
                    scrollable(grid.wrap())
                        .id("emoji-grid")
                        .height(if id == self.main { 146 } else { 90 })
                        .style(rail_style)
                        .direction(rail_direction()),
                )
                .push(line(p))
                .push(
                    scrollable(rail)
                        .id("emoji-rail")
                        .width(Fill)
                        .height(48)
                        .direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::default().width(4).scroller_width(4),
                        ))
                        .style(rail_style),
                );
        } else if self.catalog_pending {
            content = content.push(text("Loading PowerUps…").size(13).color(p.muted))
        } else if group {
            content = content.push(text("No PowerUps available").size(13).color(p.muted))
        }
        container(content)
            .width(390)
            .padding(14)
            .style(panel(p.side, 16.))
            .into()
    }
}
