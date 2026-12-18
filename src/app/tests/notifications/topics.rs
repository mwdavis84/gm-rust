use super::*;
#[tokio::test]
async fn topics_route_history_drafts_and_alerts_by_child_in_both_windows() {
    let mut app = local().await;
    let sink = Arc::new(Sink::default());
    app.desktop.notifier = Some(Queue::new(sink.clone()));
    dispatch(&mut app, Msg::Search("Weekend plans".into())).await;
    let mut matches = app.filtered();
    matches.sort_unstable();
    assert_eq!(matches.len(), 2);
    let (a, b) = (matches[0], matches[1]);
    assert_ne!(app.chats[a].id, app.chats[b].id);
    assert_eq!(app.chats[a].unread, 2);
    assert_eq!(app.chats[b].unread, 1);
    let event = event(&app, b, "announcement");
    dispatch(&mut app, event).await;
    assert_eq!(sink.delivered.lock().unwrap()[0].title, app.chats[b].name);
    assert_eq!(app.chats[b].unread, 2);
    dispatch(&mut app, Msg::Select(a)).await;
    assert!(app.chats[a].can_post(&app.active.me.id));
    assert!(
        app.chats[a]
            .entries
            .back()
            .unwrap()
            .body
            .contains("Blue Ridge")
    );
    dispatch(&mut app, Msg::Draft(a, "Meet at nine".into())).await;
    let _ = app.update(Msg::Pop);
    let pop = *app.windows.keys().next().unwrap();
    dispatch(&mut app, Msg::Select(b)).await;
    assert_eq!(app.index(pop), a);
    assert!(!app.chats[b].can_post(&app.active.me.id));
    assert!(app.chats[b].draft.is_empty());
    dispatch(&mut app, Msg::Draft(b, "Denied".into())).await;
    dispatch(&mut app, Msg::Send(b)).await;
    assert!(!app.chats[b].writing);
    assert_eq!(app.chats[b].draft, "Denied");
    dispatch(&mut app, Msg::Send(a)).await;
    assert_eq!(app.chats[a].entries.back().unwrap().body, "Meet at nine");
    assert!(
        !app.chats[b]
            .entries
            .iter()
            .any(|m| m.body == "Meet at nine")
    );
    assert!(app.chats[0].draft.is_empty());
    dispatch(&mut app, Msg::Select(70)).await;
    assert!(app.chats[70].can_post(&app.active.me.id));
    let _ = app.invalidate_topics(0);
    assert!(!app.chats[70].can_post(&app.active.me.id));
    let rows = app.active.service.conversations().await.unwrap();
    let mut missing = rows.clone();
    missing.retain(|r| r.id != app.chats[b].id);
    let _ = app.merge_groups(missing);
    assert!(app.chats[b].archived);
    let _ = app.merge_groups(rows);
    assert!(!app.chats[b].archived);
    assert_eq!(app.chats[b].draft, "Denied");
    assert!(
        app.active
            .service
            .send(
                &app.chats[b].id,
                Draft {
                    body: "Denied".into(),
                    ..Default::default()
                }
            )
            .await
            .is_err()
    );
}
