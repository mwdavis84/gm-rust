use super::*;
#[tokio::test]
async fn visible_activity_expires_and_releases_last_popout() {
    let mut app = local().await;
    let group = app.chats[0].id.clone();
    let now = std::time::Instant::now();
    app.incoming_activity(
        group.clone(),
        "fixture".into(),
        now + std::time::Duration::from_secs(5),
    );
    assert!(app.chats[0].activity_label().contains("typing"));
    app.expire(now + std::time::Duration::from_secs(5));
    assert_eq!(app.chats[0].activity_label(), app.chats[0].subtitle);
    let _ = app.update(Msg::Pop);
    let win = *app.windows.keys().next().unwrap();
    assert_eq!(app.visible_activity(), vec![(group.clone(), false)]);
    let _ = app.update(Msg::Desk(Command::Back));
    assert_eq!(app.visible_activity(), vec![(group, false)]);
    let _ = app.update(Msg::Closed(win));
    assert!(app.visible_activity().is_empty());
}
#[tokio::test]
async fn read_receipts_require_opt_in_and_clear_when_disabled() {
    let mut app = local().await;
    dispatch(&mut app, Msg::Select(1)).await;
    let epoch = app.epoch;
    let own = app.chats[1]
        .entries
        .iter()
        .rev()
        .find(|e| e.mine)
        .unwrap()
        .id
        .clone();
    let id = app.chats[1].id.clone();
    app.seen(id.clone(), own.clone());
    assert!(app.chats[1].presence.seen.is_none());
    dispatch(
        &mut app,
        Msg::Privacy(epoch, crate::app::presence::Preference::Display(true)),
    )
    .await;
    app.seen(id, own);
    assert!(app.chats[1].activity_label().starts_with("Read"));
    dispatch(
        &mut app,
        Msg::Privacy(epoch, crate::app::presence::Preference::Display(false)),
    )
    .await;
    assert!(app.chats[1].presence.seen.is_none());
}
#[tokio::test]
async fn settings_apply_across_chats_and_reset_with_session() {
    use crate::app::presence::Preference;
    let mut app = local().await;
    let epoch = app.epoch;
    let _ = app.update(Msg::Desk(Command::Settings));
    let _ = app.update(Msg::Privacy(epoch + 1, Preference::Share(true)));
    assert!(!app.desktop.privacy.share);
    let _ = app.update(Msg::Privacy(epoch, Preference::Share(true)));
    assert!(app.visible_activity()[0].1);
    let _ = app.update(Msg::Escape(app.main));
    assert!(app.desktop.panel.is_none());
    dispatch(&mut app, Msg::Select(1)).await;
    assert!(app.visible_activity()[0].1);
    app.desktop.reset();
    assert!(!app.desktop.privacy.share);
}
