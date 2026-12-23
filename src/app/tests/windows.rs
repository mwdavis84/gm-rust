use super::*;
#[tokio::test]
async fn main_and_popout_windows_use_crabme_branding() {
    let mut app = local().await;
    assert_eq!(app.title(app.main), "CrabMe");
    let _ = app.update(Msg::Pop);
    let (&popout, &i) = app.windows.iter().next().unwrap();
    assert_eq!(
        app.title(popout),
        format!("{}  ·  CrabMe", app.chats[i].name)
    );
    for main in [true, false] {
        let (pixels, size) = settings(main).icon.unwrap().into_raw();
        assert_eq!(size.width, size.height);
        assert!(pixels.as_chunks::<4>().0.iter().any(|rgba| rgba[3] == 255));
    }
}

#[test]
fn sidebar_bounds_work_independently_of_conversation_count() {
    let mut sidebar = Sidebar {
        offset: 0.,
        height: 8. * ROW_HEIGHT,
    };
    let _ = sidebar.reveal(9999);
    assert_eq!(sidebar.offset, 9992. * ROW_HEIGHT);
    let _ = sidebar.reveal(0);
    assert_eq!(sidebar.offset, 0.);
}

#[tokio::test]
async fn filtering_keeps_message_cache_and_resets_the_scroll_position() {
    let mut app = local().await;
    let before = app.chats[0].revision;
    let _ = app.update(Msg::SidebarScrolled(200., 300.));
    let _ = app.update(Msg::Search("MaYa".into()));
    assert_eq!(app.filtered(), vec![4]);
    assert_eq!(app.sidebar.offset, 0.);
    assert_eq!(app.chats[0].revision, before);
    let task = app.update(Msg::React(
        0,
        app.chats[0].entries[0].id.clone(),
        Icon::default(),
    ));
    run(&mut app, task).await;
    assert!(app.chats[0].revision > before);
}

#[tokio::test]
async fn search_selects_first_match_and_cycles_in_both_directions() {
    let mut app = local().await;
    let _ = app.update(Msg::Search("  fAMiLy ".into()));
    assert_eq!(app.filtered(), vec![2]);
    let _ = app.update(Msg::First);
    assert_eq!(app.current, 2);
    assert!(app.search.is_empty());
    let _ = app.update(Msg::Next(true));
    assert_eq!(app.current, 1);
    assert_eq!(app.chats[1].unread, 2);
    let _ = app.update(Msg::Next(false));
    assert_eq!(app.current, 2);
    let _ = app.update(Msg::Search("no such chat".into()));
    let _ = app.update(Msg::Next(false));
    assert_eq!(app.current, 2);
}

#[tokio::test]
async fn popouts_share_drafts_and_keep_their_conversation() {
    let mut app = local().await;
    let _ = app.update(Msg::Pop);
    let _ = app.update(Msg::Pop);
    assert_eq!(app.windows.len(), 1);
    let popped = *app.windows.keys().next().unwrap();
    let _ = app.update(Msg::Draft(0, "see you there".into()));
    let _ = app.update(Msg::Select(1));
    assert_eq!(app.index(popped), 0);
    let send = app.update(Msg::Send(app.index(popped)));
    run(&mut app, send).await;
    assert_eq!(app.chats[0].entries.back().unwrap().body, "see you there");
    assert!(app.chats[0].draft.is_empty());
    let _ = app.update(Msg::Closed(popped));
    assert!(app.windows.is_empty());
}

#[tokio::test]
async fn desktop_slide_only_runs_when_opening_or_closing_the_chat_area() {
    for width in [950., 1280.] {
        let mut app = local().await;
        let main = app.main;
        let _ = app.update(Msg::Desk(Command::Size(main, width)));
        let back = || Msg::Desk(Command::Back);
        let _ = app.update(back());
        assert!(!app.desktop.open);
        assert_eq!(app.desktop.transition.unwrap().1, 0.);
        let _ = app.view(main);
        app.desktop.transition.as_mut().unwrap().0 -= std::time::Duration::from_secs(1);
        assert_eq!(app.desktop.slide_offset(), -1.);
        let _ = app.update(Msg::Tick);
        assert!(app.desktop.transition.is_none());
        let _ = app.update(Msg::Select(0));
        assert_eq!(app.desktop.transition.unwrap().1, 1.);
        assert!(app.desktop.open);
        let _ = app.view(main);
        let _ = app.update(Msg::Select(1));
        assert_eq!(app.current, 1);
        assert_eq!(app.desktop.slide_offset(), 0.);
        assert!(app.desktop.transition.is_none());
        let _ = app.update(back());
        app.desktop.transition.as_mut().unwrap().0 -= std::time::Duration::from_millis(35);
        let before = app.desktop.slide_offset();
        let _ = app.update(Msg::Select(1));
        let from = app.desktop.transition.unwrap().1;
        assert!(before < 0. && from >= -before && from <= 1.);
    }
}

#[tokio::test]
async fn profile_shared_groups_and_narrow_dm_navigation() {
    let mut app = local().await;
    let id = app.main;
    let peer = app.chats[0]
        .members
        .as_ref()
        .unwrap()
        .iter()
        .find(|u| u.id != app.active.me.id)
        .unwrap()
        .clone();
    dispatch(&mut app, Msg::Desk(Command::Size(id, 599.))).await;
    dispatch(&mut app, Msg::Desk(Command::Profile(id, peer.clone()))).await;
    assert!(
        app.desktop.shared[&peer.id]
            .as_ref()
            .unwrap()
            .iter()
            .any(|g| g.id == app.chats[0].id)
    );
    dispatch(&mut app, Msg::Desk(Command::Dm(id, peer.clone()))).await;
    let i = app.current;
    assert_eq!(app.chats[i].peer.as_ref(), Some(&peer.id));
    assert!(!app.chats[i].group);
    dispatch(&mut app, Msg::Draft(i, "Test DM".into())).await;
    dispatch(&mut app, Msg::Send(i)).await;
    assert_eq!(app.filtered()[0], i);
    assert_eq!(app.chats[i].entries.back().unwrap().body, "Test DM");
    dispatch(&mut app, Msg::Desk(Command::Back)).await;
    assert!(!app.desktop.open && app.desktop.transition.is_some());
    dispatch(&mut app, Msg::Desk(Command::Size(id, 600.))).await;
    assert!(!app.desktop.narrow);
    dispatch(&mut app, Msg::Desk(Command::MarkAll)).await;
    assert!(app.chats.iter().all(|c| c.unread == 0));
}

#[test]
fn context_menu_key_and_shift_f10_open_the_message_menu() {
    use iced::event::Status::Ignored;
    let id = Id::unique();
    let none = keyboard::Modifiers::empty();
    let key = |k, m| shortcut(id, Key::Named(k), m, Ignored);
    assert!(matches!(key(Named::ContextMenu, none), Some(Msg::KeyMenu(w)) if w == id));
    assert!(matches!(
        key(Named::F10, keyboard::Modifiers::SHIFT),
        Some(Msg::KeyMenu(w)) if w == id
    ));
    assert!(key(Named::F10, none).is_none());
}

#[tokio::test]
async fn keyboard_menu_opens_at_the_focused_row_and_closes_on_reaction() {
    let mut app = local().await;
    let id = app.main;
    let e = app.chats[0]
        .entries
        .iter()
        .rev()
        .find(|e| e.can_reply())
        .unwrap();
    let (mid, text) = (e.id.clone(), e.menu_text());
    let at = iced::Point::new(58., 124.);
    let _ = app.update(Msg::MenuAt(id, "missing".into(), at));
    assert!(app.fx.menu.is_none());
    let _ = app.update(Msg::MenuAt(id, mid.clone(), at));
    assert!(
        matches!(&app.fx.menu, Some((w, point, activity::Menu::Message { mid: key, body, media: None }))
        if *w == id && *point == at && key == &mid && body == &text)
    );
    // A second key press while the menu is open leaves it where it is.
    let _ = app.update(Msg::KeyMenu(id));
    assert!(app.fx.menu.as_ref().is_some_and(|m| m.1 == at));
    let _ = app.update(Msg::Escape(id));
    assert!(app.fx.menu.is_none());
    let _ = app.update(Msg::MenuAt(id, mid.clone(), at));
    let icon = app.chats[0].default_reaction.clone();
    let task = app.update(Msg::React(0, mid, icon));
    assert!(app.fx.menu.is_none());
    run(&mut app, task).await;
}
