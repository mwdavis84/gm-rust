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
async fn only_explicit_latest_incoming_receipt() {
    use crate::app::presence::Action;
    let mut app = local().await;
    dispatch(&mut app, Msg::Select(1)).await;
    let epoch = app.epoch;
    let mid = app.chats[1].receipt_target().unwrap().id.clone();
    dispatch(&mut app, Msg::Desk(Command::MarkAll)).await;
    let send = |m| Msg::Presence(epoch, 1, Action::Send(m));
    dispatch(&mut app, send("stale".into())).await;
    assert!(app.chats[1].presence.result.is_none());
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
    dispatch(&mut app, Msg::Presence(epoch, 1, Action::Display(true))).await;
    app.seen(id, own);
    assert!(app.chats[1].activity_label().starts_with("Seen"));
    dispatch(&mut app, send(mid.clone())).await;
    assert_eq!(app.chats[1].presence.result, Some((mid, "Receipt shared")));
}
