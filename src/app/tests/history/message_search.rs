use super::*;
pub(super) fn search_state(app: &App) -> &search::Search {
    let Some((_, desktop::Panel::Search(s), _)) = &app.desktop.panel else {
        panic!("search closed")
    };
    s
}
#[tokio::test]
async fn caption_search_cancels_late_page_then_jumps_to_context() {
    use search::{Edit::*, Field, Flag};
    let mut app = local().await;
    let id = app.main;
    for edit in [
        Open(id),
        Input(Field::Text, "Stone bridge".into()),
        Toggle(Flag::Attachment),
        Run,
    ] {
        dispatch(&mut app, Msg::FindMessage(edit)).await;
    }
    assert!(search_state(&app).hits.is_empty());
    let late = app.update(Msg::FindMessage(Older));
    assert!(search_state(&app).scanning);
    for edit in [Cancel, Input(Field::Text, "no such caption".into()), Run] {
        dispatch(&mut app, Msg::FindMessage(edit)).await;
    }
    let fresh = app.update(Msg::FindMessage(Older));
    run(&mut app, late).await;
    assert!(search_state(&app).scanning);
    assert!(search_state(&app).hits.is_empty());
    let _ = app.update(Msg::FindMessage(Cancel));
    run(&mut app, fresh).await;
    assert!(search_state(&app).status.contains("Stopped"));
    for edit in [Input(Field::Text, "Stone bridge".into()), Run, Older] {
        dispatch(&mut app, Msg::FindMessage(edit)).await;
    }
    let hits = &search_state(&app).hits;
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].snippet[1], "stone bridge");
    let mid = hits[0].mid.clone();
    assert!(!app.chats[0].known.contains(&mid));
    app.chats[0].page_error = true;
    dispatch(&mut app, Msg::FindMessage(Jump(0, mid.clone()))).await;
    assert!(app.chats[0].known.contains(&mid));
    assert_eq!(app.fx.jumps[&id].1.as_ref(), Some(&mid));
}
#[tokio::test]
async fn older_search_excludes_deletions_and_targets_across_pages() {
    use search::Edit::*;
    let mut app = local().await;
    let id = app.main;
    let c = &app.chats[0];
    let mut page = app
        .active
        .service
        .older(&c.id, &c.entries[0].id)
        .await
        .unwrap();
    let older = app.active.service.older(&c.id, &page[0].id).await.unwrap();
    let visible = older.last().unwrap().id.clone();
    let hidden = [
        page[0].id.clone(),
        older[0].id.clone(),
        page[1].id.clone(),
        page[2].id.clone(),
    ];
    for (n, mid) in hidden[..2].iter().enumerate() {
        page[n + 1].kind = chat_service::MessageKind::Deletion(mid.clone());
    }
    for edit in [Open(id), Run, Older] {
        let _ = app.update(Msg::FindMessage(edit));
    }
    for rows in [page, older] {
        let serial = search_state(&app).generation;
        let _ = app.update(Msg::FindMessage(Page(app.epoch, serial, Ok(rows))));
        let _ = app.update(Msg::FindMessage(Older));
    }
    let hits = &search_state(&app).hits;
    assert!(hits.iter().any(|h| h.mid == visible));
    assert!(!hits.iter().any(|h| hidden.contains(&h.mid)));
}

#[tokio::test]
async fn loaded_search_filters_and_cross_chat_jump() {
    use search::{Edit::*, Field, Flag};
    let mut app = local().await;
    let id = app.main;
    let e = app.chats[1].entries.back_mut().unwrap();
    e.body = "İstanbul 🎟 Ticket".into();
    e.urls.push("https://example.com".into());
    e.mentions.push(Mention {
        user_id: "fixture".into(),
        range: 0..1,
    });
    let date = DateTime::from_timestamp(e.timestamp, 0)
        .unwrap()
        .with_timezone(&Local)
        .date_naive();
    for edit in [
        Open(id),
        Scope,
        Input(Field::Text, "ticket".into()),
        Input(Field::Sender, "jules".into()),
        Input(Field::Date, crate::regional::REGION.date(date)),
        Toggle(Flag::Link),
        Toggle(Flag::Mention),
        Run,
    ] {
        dispatch(&mut app, Msg::FindMessage(edit)).await;
    }
    let s = search_state(&app);
    assert!(!s.more);
    assert_eq!(s.hits.len(), 1);
    assert_eq!(s.hits[0].snippet[1], "Ticket");
    let mid = s.hits[0].mid.clone();
    dispatch(&mut app, Msg::FindMessage(Jump(1, mid.clone()))).await;
    assert_eq!(app.current, 1);
    assert_eq!(app.fx.jumps[&id].1.as_ref(), Some(&mid));
    assert!(app.chats[1].unread > 0);
}

#[tokio::test]
async fn rail_search_matches_both_and_ignores_late_queries() {
    let mut app = local().await;
    let _ = app.update(Msg::Search("old".into()));
    let late = app.desktop.rail_serial;
    app.chats[0].entries.back_mut().unwrap().body = "Family plans".into();
    let _ = app.update(Msg::Search("Family".into()));
    assert_eq!(app.filtered(), vec![2]);
    let _ = app.update(Msg::SearchLoaded(app.epoch, late));
    assert!(app.desktop.rail_results.is_none());
    let _ = app.update(Msg::SearchLoaded(app.epoch, app.desktop.rail_serial));
    assert!(
        app.desktop
            .rail_results
            .as_ref()
            .unwrap()
            .hits
            .iter()
            .any(|h| h.chat == 0)
    );
    let _ = app.update(Msg::FindMessage(search::Edit::Open(app.main)));
    assert_eq!(search_state(&app).text, "Family");
    assert!(search_state(&app).chat.is_none());
    let _ = app.update(Msg::Escape(app.main));
    let _ = app.update(Msg::Search(String::new()));
    assert!(app.desktop.rail_results.is_none());
}
