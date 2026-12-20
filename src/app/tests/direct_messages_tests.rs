use super::*;

#[tokio::test]
async fn new_chat_menu_dismisses_and_routes_to_the_selected_picker() {
    use desktop::Panel;
    let mut app = local().await;
    let main = app.main;
    let open = || Msg::Desk(Command::NewChatAt(iced::Point::new(250., 53.)));
    let choose = |msg| Msg::RailAction(Box::new(msg));
    let generation = app.desktop.recipient_generation;
    dispatch(&mut app, open()).await;
    let _ = app.view(main);
    assert!(matches!(app.desktop.panel, Some((_, Panel::NewChat(_), _))));
    dispatch(&mut app, Msg::Escape(main)).await;
    assert!(app.desktop.panel.is_none());
    dispatch(&mut app, open()).await;
    dispatch(&mut app, Msg::Desk(Command::Size(main, 650.))).await;
    assert!(app.desktop.panel.is_none());
    dispatch(&mut app, open()).await;
    dispatch(&mut app, choose(Msg::CreateGroup(creation::Op::Open))).await;
    assert!(matches!(
        app.desktop.panel,
        Some((_, Panel::CreateGroup(_), _))
    ));
    assert_eq!(app.desktop.recipient_generation, generation);
    dispatch(&mut app, Msg::Desk(Command::Close)).await;
    dispatch(&mut app, open()).await;
    dispatch(&mut app, choose(Msg::Recipient(recipient::Edit::Open))).await;
    assert!(matches!(
        app.desktop.panel,
        Some((_, Panel::Recipient(_), _))
    ));
    assert_eq!(app.desktop.recipient_generation, generation + 1);
}

#[tokio::test]
async fn picker_opens_one_empty_dm_and_keeps_rejected_draft() {
    use recipient::Edit::*;
    let mut app = local().await;
    dispatch(&mut app, Msg::Desk(Command::Back)).await;
    let before = app.chats.len();
    for _ in 0..2 {
        dispatch(&mut app, Msg::Recipient(Open)).await;
        dispatch(&mut app, Msg::Recipient(Search(" aVeRY ".into()))).await;
        dispatch(&mut app, Msg::Recipient(First)).await;
        assert_eq!(app.chats.len(), before + 1);
        assert_eq!(app.current, before);
        assert_eq!(app.chats[before].name, "Avery Tate");
        assert!(app.chats[before].entries.is_empty());
        assert!(
            app.active
                .service
                .history(&app.chats[before].id)
                .await
                .unwrap()
                .is_empty()
        );
    }
    let _ = app.update(Msg::Draft(before, "Hello".into()));
    let _pending = app.update(Msg::Send(before));
    let _ = app.update(Msg::Written(app.epoch, before, Err("DM rejected".into())));
    let failure = app.chats[before].failure.as_ref().unwrap();
    assert_eq!(failure.draft.body, "Hello");
    assert_eq!(failure.reason, "DM rejected");
    assert!(app.chats[before].entries.is_empty());
}

#[tokio::test]
async fn picker_ignores_closed_requests_and_works_without_contacts() {
    use recipient::{Edit::*, Match, Source};
    let mut app = local().await;
    let old = app.update(Msg::Recipient(Open));
    let _ = app.update(Msg::Escape(app.main));
    let _new = app.update(Msg::Recipient(Open));
    let _ = app.update(Msg::Recipient(Loaded(
        app.epoch,
        app.desktop.recipient_generation,
        Err("Unavailable".into()),
    )));
    run(&mut app, old).await;
    let Some((_, desktop::Panel::Recipient(p), _)) = &app.desktop.panel else {
        panic!()
    };
    assert!(matches!(p.contacts, Some(Err(_))));
    let rows = app.recipients(p);
    assert!(
        !rows
            .iter()
            .any(|m| matches!(m,Match::Peer(u) if u.id==app.active.me.id))
    );
    assert_eq!(
        rows.iter()
            .filter(|m| matches!(m,Match::Peer(u) if u.name=="Maya Chen"))
            .count(),
        1
    );
    for edit in [
        Browse(Source::Groups),
        Search("blue ridge".into()),
        First,
        Search("MaYa".into()),
        First,
    ] {
        dispatch(&mut app, Msg::Recipient(edit)).await;
    }
    assert_eq!(app.current, 4);
    assert!(app.desktop.panel.is_none());
}

#[tokio::test]
async fn picker_refreshes_visible_roster_without_loading_group_history() {
    use recipient::{Edit, Source};
    let mut app = local().await;
    dispatch(&mut app, Msg::Desk(Command::Back)).await;
    dispatch(&mut app, Msg::Recipient(Edit::Open)).await;
    dispatch(&mut app, Msg::Recipient(Edit::Browse(Source::Roster(0)))).await;
    let snapshot = app.chats[0].snapshot;
    let rows = app.active.service.conversations().await.unwrap();
    let refresh = app.merge_groups(rows);
    assert!(app.chats[0].loading_members);
    run(&mut app, refresh).await;
    assert!(app.chats[0].members.is_some());
    assert_eq!(app.chats[0].snapshot, snapshot);
    assert!(!app.desktop.open);
}
