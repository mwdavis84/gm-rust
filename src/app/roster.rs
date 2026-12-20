use super::*;

impl App {
    pub(super) fn members_loaded(
        &mut self,
        i: usize,
        r: Result<Box<chat_service::GroupInfo>, String>,
    ) -> Task<Msg> {
        let c = &mut self.chats[i];
        c.loading_members = false;
        if c.archived {
            return Task::none();
        }
        if std::mem::take(&mut c.topic_dirty) {
            return self.roster(i);
        }
        match r {
            Ok(mut m) => {
                use chat_service::Role;
                if c.topic.is_none() {
                    c.subtitle = if m.members.len() == 1 {
                        "1 member".into()
                    } else {
                        format!("{} members", m.members.len())
                    };
                }
                if c.topic.is_none() && !m.name.is_empty() {
                    c.name = m.name.clone();
                    c.search_key = c.name.to_lowercase();
                    c.photo = m.photo.clone();
                    if c.photo.is_some() {
                        c.avatar = None;
                    }
                }
                c.members = Some(m.members.iter().map(|m| m.user.clone()).collect());
                // Keep mention suggestions in service order. Sort the roster once
                // per refresh so filtering the list never has to sort it again.
                m.members.sort_by_cached_key(|member| {
                    let rank = match member.role {
                        Role::Owner => 0,
                        Role::Admin => 1,
                        Role::Member => 2,
                    };
                    (rank, member.user.name.to_lowercase())
                });
                // A live roster refresh can remove access while an admin tab is open.
                if matches!(self.desktop.panel, Some((_, desktop::Panel::Members(j), _)) if i == j)
                    && self.desktop.manage.page.roster()
                    && !m.admin(&self.active.me.id)
                {
                    self.desktop.manage.restrict_to_current();
                }
                if c.topic.is_none() && !m.admin(&self.active.me.id) {
                    self.desktop.requests.record(&c.id, 0);
                }
                c.details = Some(*m);
                c.revision += 1;
                if cfg!(debug_assertions) && std::env::args().any(|s| s == "--preview") {
                    if std::env::args().any(|s| s == "--local")
                        && std::env::args().any(|s| s == "--group-like")
                    {
                        return self.signals(signals::Op::Open(self.main, i));
                    }
                    let page = std::env::args().find_map(|s| match s.as_str() {
                        "--invite" => Some(manage::Page::Invite),
                        "--admission" if self.desktop.manage.page != manage::Page::Admission => {
                            Some(manage::Page::Admission)
                        }
                        "--requests" if self.desktop.manage.page != manage::Page::Requests => {
                            Some(manage::Page::Requests)
                        }
                        "--former" => Some(manage::Page::Former),
                        "--banned" => Some(manage::Page::Banned),
                        _ => None,
                    });
                    if let Some(page) = page {
                        return self.manage(manage::Edit::Open(self.main, i, page));
                    }
                }
            }
            Err(e) => {
                if c.topic.is_some() {
                    c.details = None;
                }
                c.query = None;
                c.notice = e
            }
        }
        Task::none()
    }
}
