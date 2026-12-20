use super::*;
mod pin_sync;
pub use pin_sync::PinSync;

#[cfg(test)]
mod tests {
    use super::*;
    use Change::*;

    fn change(app: &mut App, i: usize, op: Change) {
        let _ = app.update(Msg::Organize(Menu(Some((i, iced::Point::ORIGIN)))));
        let _ = app.update(Msg::Organize(op));
    }

    #[tokio::test]
    async fn context_menu_anchors_after_scrolling_without_selecting_chat() {
        let mut app = super::super::tests::local().await;
        let _ = app.update(Msg::SidebarScrolled(180., 300.));
        let open = || Msg::Organize(Menu(Some((1, iced::Point::new(92., 418.)))));
        let _ = app.update(open());
        assert_eq!(
            app.organization.menu,
            Some((1, iced::Point::new(92., 238.)))
        );
        assert_eq!(app.current, 0);
        let _ = app.update(Msg::Escape(app.main));
        assert!(app.organization.menu.is_none());
        assert_eq!(app.sidebar.offset, 180.);
        let _ = app.update(open());
        let _ = app.update(Msg::Organize(Pin));
        assert!(app.layout().rank(&app.chats[1]).is_some());
        assert!(app.organization.menu.is_none());
    }

    #[tokio::test]
    async fn counts_search_and_cycle_follow_the_active_filter() {
        let mut app = super::super::tests::local().await;
        for (n, filter) in [
            Filter::All,
            Filter::Unread,
            Filter::Direct,
            Filter::Groups,
            Filter::Archive,
        ]
        .into_iter()
        .enumerate()
        {
            let _ = app.update(Msg::Organize(Show(filter)));
            assert_eq!(app.filtered().len(), app.inbox_counts()[n]);
        }
        let _ = app.update(Msg::Organize(Show(Filter::Direct)));
        let direct = app.filtered();
        assert!(direct.len() >= 2);
        for &i in &direct {
            assert!(!app.chats[i].group);
        }
        for i in [direct[0], direct[1]] {
            let _ = app.update(Msg::Next(false));
            assert_eq!(app.current, i);
        }
        let _ = app.update(Msg::Next(true));
        assert_eq!(app.current, direct[0]);
        let _ = app.update(Msg::Search("MaYa".into()));
        assert_eq!(app.filtered(), vec![4]);
        assert_eq!(app.inbox_counts()[0], 1);
        let _ = app.update(Msg::Organize(Show(Filter::Groups)));
        assert!(app.filtered().is_empty());
        let _ = app.update(Msg::Next(false));
        assert_eq!(app.current, direct[0]);
    }

    #[tokio::test]
    async fn loading_old_history_without_an_inbox_preview_keeps_the_archive() {
        let mut app = super::super::tests::local().await;
        let mut entry = app.chats[4].entries.pop_back().unwrap();
        let id = app.chats[4].id.clone();
        let uid = app.active.me.id.clone();
        change(&mut app, 4, Archive);
        entry.timestamp = chrono::Utc::now().timestamp() - 3600;
        app.organization.layout_mut(&uid).check(&id, Some(&entry));
        assert_eq!(app.inbox_counts()[4], 1);
        entry.timestamp += 3601;
        app.organization.layout_mut(&uid).check(&id, Some(&entry));
        assert_eq!(app.inbox_counts()[4], 0);
    }

    #[tokio::test]
    async fn restart_restores_order_folders_and_archive_until_a_new_head() {
        let mut app = super::super::tests::local().await;
        app.chats[4].draft = "private draft".into();
        change(&mut app, 4, Pin);
        change(&mut app, 0, Pin);
        change(&mut app, 4, Move(true));
        assert_eq!(&app.filtered()[..2], &[4, 0]);
        change(&mut app, 4, File(Folder::Work));
        change(&mut app, 4, Archive);
        assert!(!app.filtered().contains(&4));
        assert!(app.chats[4].has_draft());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inbox.json");
        crate::preferences::write_json(&path, &app.organization.accounts).unwrap();
        assert!(
            !std::fs::read_to_string(&path)
                .unwrap()
                .contains("private draft")
        );
        let uid = app.active.me.id.clone();
        app.organization = Organization::read(Some(&path));
        app.organization.activate(&uid, &app.chats);
        assert_eq!(app.inbox_counts()[4], 1);
        let _ = app.organize(Show(Filter::Archive));
        assert_eq!(app.filtered(), vec![4]);
        change(&mut app, 4, Archive);
        let _ = app.organize(Show(Filter::In(Folder::Work)));
        assert_eq!(app.filtered(), vec![4]);
        change(&mut app, 4, Pin);
        assert_eq!(app.layout().rank(&app.chats[4]), None);
        app.organization = Organization::read(Some(&path));
        app.chats[4].entries.back_mut().unwrap().id = "next".into();
        app.organization.activate(&uid, &app.chats);
        assert_eq!(&app.filtered()[..2], &[4, 0]);
        app.chats[0].archived = true;
        change(&mut app, 0, Archive);
        assert!(!app.filtered().contains(&0));
        assert!(!app.chats[0].can_post(&uid));
        app.organization.activate("other", &app.chats);
        assert!(app.organization.accounts["other"].pins.is_empty());
    }
}
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Hash)]
pub enum Folder {
    #[default]
    None,
    Work,
    Friends,
    Teams,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub enum Filter {
    #[default]
    All,
    Unread,
    Direct,
    Groups,
    In(Folder),
    Archive,
}

#[derive(Clone, Copy)]
pub enum Change {
    Show(Filter),
    Menu(Option<(usize, iced::Point)>),
    ComparePins,
    CancelPins,
    PublishPins,
    RestorePins,
    Pin,
    Move(bool),
    File(Folder),
    Archive,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Layout {
    #[serde(default)]
    pub alerts: alerts::Settings,
    pins: Vec<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub backgrounds: HashMap<String, appearance::Backdrop>,
    folders: HashMap<String, Folder>,
    #[serde(default)]
    pub bookmarks: Vec<(String, String)>,
    archived: HashMap<String, (Option<String>, i64)>,
    #[serde(default)]
    unpinned: std::collections::HashSet<String>,
}

#[derive(Default)]
pub struct Organization {
    pub sync: Option<PinSync>,
    serial: u64,
    pub filter: Filter,
    pub menu: Option<(usize, iced::Point)>,
    accounts: HashMap<String, Layout>,
}

impl Organization {
    pub fn load(enabled: bool) -> Self {
        let path = enabled
            .then(crate::preferences::path)
            .flatten()
            .map(|p| p.with_file_name("inbox.json"));
        Self::read(path.as_deref())
    }
    fn read(path: Option<&std::path::Path>) -> Self {
        let accounts = path
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            accounts,
            ..Self::default()
        }
    }
    pub fn save(&self) {
        if let Some(p) = crate::preferences::path()
            && let Err(e) =
                crate::preferences::write_json(&p.with_file_name("inbox.json"), &self.accounts)
        {
            eprintln!("Could not save inbox settings: {e}");
        }
    }
    pub fn activate(&mut self, account: &str, chats: &[Chat]) {
        self.menu = None;
        self.sync = None;
        self.filter = Filter::All;
        let layout = self.accounts.entry(account.to_owned()).or_default();
        for c in chats {
            layout.check(&c.id, c.latest());
        }
    }
    pub(super) fn clear_bookmarks(&mut self, account: &str) {
        if let Some(layout) = self.accounts.get_mut(account) {
            layout.bookmarks.clear()
        }
    }
    pub fn layout_mut(&mut self, account: &str) -> &mut Layout {
        self.accounts.get_mut(account).expect("active inbox")
    }
}

impl Layout {
    pub fn check(&mut self, id: &str, head: Option<&Entry>) {
        if let Some((previous, time)) = self.archived.get(id)
            && let Some(entry) = head
            && previous.as_ref() != Some(&entry.id)
            && entry.timestamp >= *time
        {
            self.archived.remove(id);
        }
    }
    pub(super) fn restore(&mut self, id: &str) {
        self.archived.remove(id);
    }
    pub fn rank(&self, c: &Chat) -> Option<usize> {
        self.pins.iter().position(|id| id == &c.id)
    }
    pub fn folder(&self, c: &Chat) -> Folder {
        self.folders.get(&c.id).copied().unwrap_or_default()
    }
    pub fn matches(&self, c: &Chat, filter: Filter) -> bool {
        !c.archived
            && self.archived.contains_key(&c.id) == (filter == Filter::Archive)
            && match filter {
                Filter::All | Filter::Archive => true,
                Filter::Unread => c.unread > 0,
                Filter::Direct => !c.group,
                Filter::Groups => c.group,
                Filter::In(folder) => self.folder(c) == folder,
            }
    }
}

impl Chat {
    pub fn has_draft(&self) -> bool {
        self.failure.is_some()
            || self.pin.is_some()
            || !self.draft.trim().is_empty()
            || !self.attachments.is_empty()
            || self.reply.is_some()
    }
}

impl App {
    pub fn inbox_counts(&self) -> [usize; 5] {
        let term = self.search.trim().to_lowercase();
        let mut counts = [0usize; 5];
        for c in &self.chats {
            if c.archived || !c.matches_search(&term) {
                continue;
            }
            if self.layout().matches(c, Filter::Archive) {
                counts[4] += 1;
                continue;
            }
            counts[0] += 1;
            counts[1] += usize::from(c.unread > 0);
            counts[if c.group { 3 } else { 2 }] += 1;
        }
        counts
    }

    pub fn layout(&self) -> &Layout {
        &self.organization.accounts[&self.active.me.id]
    }
    pub fn organize(&mut self, change: Change) -> Task<Msg> {
        use Change::*;
        if matches!(change, ComparePins | CancelPins | PublishPins | RestorePins) {
            return self.pin_sync(change);
        }
        if self.organization.sync.is_some() {
            return Task::none();
        }
        match change {
            Show(filter) => {
                self.organization.filter = filter;
                self.organization.menu = None;
                return self.sidebar.jump(0.);
            }
            Menu(target) => {
                // Row events use scroll content coordinates. The overlay uses window coordinates.
                self.organization.menu = target
                    .filter(|&(i, _)| self.chats.get(i).is_some_and(|c| !c.archived))
                    .map(|(i, point)| (i, point - iced::Vector::new(0., self.sidebar.offset)));
            }
            _ => {
                let Some((i, _)) = self.organization.menu.take() else {
                    return Task::none();
                };
                let c = &self.chats[i];
                if c.archived {
                    return Task::none();
                }
                let visible = self.filtered();
                let layout = self.organization.layout_mut(&self.active.me.id);
                match change {
                    Pin => {
                        if let Some(rank) = layout.rank(c) {
                            layout.pins.remove(rank);
                            layout.unpinned.insert(c.id.clone());
                        } else {
                            layout.unpinned.remove(&c.id);
                            layout.pins.insert(0, c.id.clone());
                        }
                    }
                    Move(up) => {
                        if let Some(rank) = layout.rank(c)
                            && let Some(other) = visible
                                .iter()
                                .filter_map(|&j| layout.rank(&self.chats[j]))
                                .filter(|&r| if up { r < rank } else { r > rank })
                                .min_by_key(|r| r.abs_diff(rank))
                        {
                            layout.pins.swap(rank, other);
                        }
                    }
                    File(Folder::None) => {
                        layout.folders.remove(&c.id);
                    }
                    File(folder) => {
                        layout.folders.insert(c.id.clone(), folder);
                    }
                    Archive => {
                        if layout.archived.remove(&c.id).is_none() {
                            layout.archived.insert(
                                c.id.clone(),
                                // A missing preview may hide old history. Only newer messages restore it.
                                c.latest().map_or_else(
                                    || (None, chrono::Utc::now().timestamp()),
                                    |e| (Some(e.id.clone()), e.timestamp),
                                ),
                            );
                        }
                    }
                    _ => unreachable!(),
                }
                if let Some(pos) = self.filtered().iter().position(|&j| j == i) {
                    return self.sidebar.reveal(pos);
                }
                return self.sidebar.jump(0.);
            }
        }
        Task::none()
    }
}
