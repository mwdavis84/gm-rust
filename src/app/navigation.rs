use super::*;

impl App {
    pub(super) fn focus_changed(&mut self, id: Id, yes: bool) -> Task<Msg> {
        if !yes && id == self.main {
            self.organization.menu = None;
        }
        if yes {
            let resumed = self.fx.unfocused.remove(&id);
            let discovery = if resumed
                && id == self.main
                && matches!(&self.desktop.panel,Some((_,desktop::Panel::Discovery(d),_)) if d.returning)
            {
                self.discover(discovery::Op::Refresh)
            } else {
                Task::none()
            };
            let i = self.index(id);
            self.active.service.check_live();
            let refresh = if resumed
                && id == self.main
                && matches!(&self.desktop.panel,Some((_,desktop::Panel::Invite(d),_)) if d.waiting)
            {
                self.invite(invites::Op::Refresh)
            } else if resumed && self.previous.is_some() {
                self.sync_list()
            } else {
                Task::none()
            };
            return Task::batch([
                if resumed && self.showing(id, i) {
                    self.pin_messages(message_pins::Op::Refresh(i))
                } else {
                    Task::none()
                },
                refresh,
                discovery,
                if self.showing(id, i) && i < self.chats.len() {
                    self.read(i)
                } else {
                    Task::none()
                },
            ]);
        } else {
            self.fx.unfocused.insert(id);
            self.fx.menu = None;
            self.fx.hover = None;
        }
        Task::none()
    }
    pub(super) fn scrolled(&mut self, id: Id, i: usize, away: bool, moving: bool) -> Task<Msg> {
        if away {
            self.fx.away.insert(id);
        } else {
            self.fx.away.remove(&id);
        }
        if moving {
            self.fx.moving.insert(id);
        } else {
            self.fx.moving.remove(&id);
        }
        self.fx.hover = None;
        if cfg!(debug_assertions)
            && away
            && !moving
            && self.chats[i].tail == 0
            && std::env::args().any(|s| s == "--preview")
            && std::env::args().any(|s| s == "--unread")
        {
            let service = self.active.service.clone();
            let id = self.chats[i].id.clone();
            return Task::perform(
                async move {
                    let Some(mut m) = service
                        .history(&id)
                        .await
                        .ok()
                        .and_then(|mut rows| rows.pop())
                    else {
                        return Msg::Done;
                    };
                    m.id = "fixture-incoming".into();
                    m.body = "See you on the trail!".into();
                    Msg::Live(0, chat_service::Live::Message(id, Box::new(m)))
                },
                |msg| msg,
            );
        }
        if !moving && self.fx.awaiting_bottom.remove(&id) && !away {
            self.chats[i].reminder = None;
        }
        if !away && !moving {
            return self.read(i);
        }
        Task::none()
    }
    pub(super) fn window_closed(&mut self, id: Id) -> Task<Msg> {
        if id == self.main {
            if let Some(p) = &mut self.preferences {
                p.save();
                self.organization.save();
            }
            return iced::exit();
        }
        if self
            .desktop
            .picture
            .as_ref()
            .is_some_and(|e| e.window == id)
        {
            self.desktop.picture = None;
        }
        self.layers.remove(id);
        self.desktop.seeking.remove(&id);
        if self.desktop.panel.as_ref().is_some_and(|p| p.0 == id) {
            self.desktop.panel = None
        }
        self.fx.clear(id);
        if matches!(&self.desktop.appearance,Some(d) if d.window==id) {
            let _ = self.appearance_action(appearance::Op::Close);
        }
        self.fx.unfocused.remove(&id);
        self.fx.offsets.borrow_mut().retain(|(w, _), _| *w != id);
        self.fx.pointers.borrow_mut().remove(&id);
        self.scales.remove(&id);
        self.picker = None;
        self.windows.remove(&id);
        Task::none()
    }
    pub(super) fn select_chat(&mut self, i: usize, target: Option<String>) -> Task<Msg> {
        self.active.service.check_live();
        self.organization.menu = None;
        self.desktop.set_open(true);
        self.desktop.seeking.remove(&self.main);
        self.desktop.panel = None;
        self.layers.remove(self.main);
        self.picker = None;
        self.fx.clear(self.main);
        self.current = i;
        self.show_review(i);
        if let Some(mid) = target {
            self.desktop
                .seeking
                .insert(self.main, (i, desktop::Target::Message(mid)));
        } else if self.chats[i].unread > 0 || self.chats[i].reminder.is_some() {
            self.desktop
                .seeking
                .insert(self.main, (i, desktop::Target::Unread));
        } else if self
            .fx
            .offsets
            .borrow()
            .get(&(self.main, i))
            .is_some_and(|y| *y > 2.)
        {
            self.fx.away.insert(self.main);
        }
        let load = if !self.chats[i].loaded
            || self.chats[i]
                .updated
                .is_none_or(|t| t.elapsed().as_secs() > 120)
        {
            self.refresh(i)
        } else {
            Task::none()
        };
        Task::batch([
            load,
            self.roster(i),
            self.read(i),
            self.seek(i),
            self.pin_messages(message_pins::Op::Refresh(i)),
            operation::focus("compose"),
        ])
    }
    pub(super) fn find_chat(&mut self, source: Id) -> Task<Msg> {
        if self.desktop.narrow {
            self.desktop.open = false;
            self.desktop.transition = None;
        }
        let focus = if source == self.main {
            Task::none()
        } else {
            window::gain_focus(self.main)
        };
        Task::batch([
            focus,
            operation::focus("search"),
            operation::select_all("search"),
        ])
    }
    pub(super) fn first_chat(&mut self) -> Task<Msg> {
        if let Some(&i) = self.filtered().first() {
            self.search.clear();
            return Task::batch([
                self.sidebar.reveal(
                    self.filtered()
                        .iter()
                        .position(|x| *x == i)
                        .unwrap_or_default(),
                ),
                self.update(Msg::Select(i)),
            ]);
        }
        if !self.search.trim().is_empty() {
            if self.desktop.rail_results.is_none() {
                self.search_loaded(self.epoch, self.desktop.rail_serial);
            }
            if let Some(hit) = self.desktop.rail_results.as_ref().and_then(|s| {
                s.hits
                    .iter()
                    .find(|h| !self.chats[h.chat].archived && !self.chats[h.chat].is_erased(&h.mid))
            }) {
                let msg = Msg::SelectResult(hit.chat, hit.mid.clone());
                self.search.clear();
                return self.update(msg);
            }
        }
        Task::none()
    }
    pub(super) fn next_chat(&mut self, backward: bool) -> Task<Msg> {
        let list = self.filtered();
        if !list.is_empty() {
            let index = list
                .iter()
                .position(|i| self.desktop.open && *i == self.current)
                .map(|p| {
                    if backward {
                        (p + list.len() - 1) % list.len()
                    } else {
                        (p + 1) % list.len()
                    }
                })
                .unwrap_or(if backward { list.len() - 1 } else { 0 });
            if !self.search.trim().is_empty() {
                self.desktop.expand_chats = true;
            }
            return Task::batch([
                self.sidebar.reveal(index),
                self.update(Msg::Select(list[index])),
            ]);
        }
        Task::none()
    }
    pub(super) fn pop_out(&mut self) -> Task<Msg> {
        self.active.service.check_live();
        if let Some((&id, _)) = self.windows.iter().find(|&(_, i)| *i == self.current) {
            return window::gain_focus(id);
        }
        let mut pop = settings(false);
        if let Some(min) = &mut pop.min_size {
            min.width *= self.look.zoom();
            min.height *= self.look.zoom();
        }
        let (id, open) = branding::open(pop);
        self.windows.insert(id, self.current);
        let open = open.then(move |id| window::scale_factor(id).map(move |s| Msg::Scale(id, s)));
        if self.chats[self.current].unread > 0 {
            return Task::batch([
                open,
                self.desktop_action(Command::CatchUp(id, self.current)),
            ]);
        }
        open
    }
}
