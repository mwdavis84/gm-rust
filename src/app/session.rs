use super::*;

impl App {
    /// Sign out of every open account, forgetting remembered sign-ins, and
    /// return to the welcome screen.
    pub(super) fn leave(&mut self) -> Task<Msg> {
        // Forget the remembered sign-in of every account being left.
        let leaving: Vec<Service> = self
            .pending
            .iter()
            .map(|a| a.service.clone())
            .chain(self.previous.is_some().then(|| self.active.service.clone()))
            .collect();
        let forget = Task::batch(
            leaving
                .into_iter()
                .map(|s| Task::future(async move { s.sign_out().await }).discard()),
        );
        self.confirm_logout = false;
        self.welcome = true;
        self.legal = None;
        self.agreed = false;
        for account in self
            .pending
            .iter()
            .chain(self.previous.is_some().then_some(&self.active))
        {
            self.organization.clear_bookmarks(&account.me.id);
        }
        if self.preferences.is_some() {
            self.organization.save()
        }
        self.pending = None;
        self.status.clear();
        if let Some((account, chats)) = self.previous.take() {
            self.epoch += 1;
            self.desktop.reset();
            self.fx = Default::default();
            self.layers = Default::default();
            self.pool = Pool::default();
            self.picker = None;
            self.pack = 0;
            self.packs.clear();
            self.catalog_pending = false;
            self.active = account;
            self.chats = chats;
            self.organization.activate(&self.active.me.id, &self.chats);
            self.current = 0;
            self.search.clear();
            for c in &mut self.chats {
                c.loading = false;
                c.writing = false;
                c.correction = None;
                c.sending = None;
                c.pending = None;
                c.reviews.clear();
                c.rendering = false;
                c.edit_error.clear();
                c.gallery.refresh();
                c.preparing = 0;
                c.loading_members = false;
                c.paging = false;
                c.loaded = false;
            }
            let cleanup = self.notify_desktop(crate::notifications::Request::SignOut);
            return Task::batch([forget, cleanup, self.sidebar.jump(0.), self.close_popouts()]);
        }
        Task::batch([
            forget,
            self.notify_desktop(crate::notifications::Request::SignOut),
        ])
    }

    pub(super) fn groups_loaded(&mut self, result: Result<Inbox, String>) -> Task<Msg> {
        self.busy = false;
        match result {
            Ok(inbox) => {
                let groups = inbox.rows;
                let Some(account) = self.pending.take() else {
                    return Task::none();
                };
                let chats = groups
                    .into_iter()
                    .map(|c| Chat::from_info(c, &account.me.id))
                    .collect();
                self.welcome = false;
                self.agreed = false;
                self.previous = Some((
                    std::mem::replace(&mut self.active, account),
                    std::mem::replace(&mut self.chats, chats),
                ));
                self.epoch += 1;
                self.desktop.reset();
                self.fx = Default::default();
                self.layers = Default::default();
                self.pool = Pool::default();
                self.picker = None;
                self.pack = 0;
                self.packs.clear();
                self.catalog_pending = false;
                self.current = 0;
                self.search.clear();
                self.organization.activate(&self.active.me.id, &self.chats);
                self.status = inbox.warning;
                return Task::batch([
                    self.sidebar.jump(0.),
                    self.close_popouts(),
                    self.open_startup_invite(),
                    self.refresh_requests(),
                ]);
            }

            Err(e) => self.status = e,
        }
        Task::none()
    }

    pub(super) fn login(&mut self) -> Task<Msg> {
        if let Some(connect) = self.connect {
            self.status = "Finish sign-in in your browser.".into();
            self.busy = true;
            return Task::perform(
                async move { Account::open(connect().await?).await },
                Msg::Auth,
            );
        }

        Task::none()
    }

    pub(super) fn resumed(&mut self, resume: chat_service::Resume) -> Task<Msg> {
        match resume {
            chat_service::Resume::Ready(service) => {
                return Task::perform(Account::open(service), Msg::Auth);
            }
            chat_service::Resume::SignedOut => {
                self.busy = false;
                self.status.clear();
                return self.notify_desktop(crate::notifications::Request::SignOut);
            }
            chat_service::Resume::Offline(_) => {
                self.busy = false;
                self.status =
                        "Couldn’t reach GroupMe. Your sign-in is saved. Check your connection, then choose Sign in to try again."
                            .into();
            }
        }
        Task::none()
    }

    pub(super) fn authenticated(&mut self, result: Result<Account, String>) -> Task<Msg> {
        self.busy = false;
        match result {
            Ok(account) => {
                self.pending = Some(account);
                self.status.clear();
                return self.update(Msg::LoadGroups);
            }
            Err(e) => self.status = e,
        }

        Task::none()
    }

    pub(super) fn load_groups(&mut self) -> Task<Msg> {
        if let Some(account) = self.pending.clone() {
            self.busy = true;
            self.status = "Loading conversations…".into();
            return Task::perform(desktop::inbox(account.service), Msg::Groups);
        }

        Task::none()
    }
}
