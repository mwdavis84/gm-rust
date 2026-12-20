use super::*;
#[tokio::test]
async fn first_open_keeps_inbox_order_while_stale_history_is_visible() {
    let mut app = local().await;
    let i = 1;
    let history = app.active.service.history(&app.chats[i].id).await.unwrap();
    let mut stale = history.last().unwrap().clone();
    stale.id = "yesterday".into();
    stale.timestamp -= 86400 * 30;
    stale.body = "Cached message".into();
    let original = app.chats[i].inbox_preview().unwrap().id.clone();
    let order = app.filtered();
    let _loading = app.update(Msg::Select(i));
    assert_eq!(app.filtered(), order);
    let _ = app.update(Msg::Cached(app.epoch, i, vec![stale]));
    // Delay the network response until we've checked the intermediate UI state.
    assert_eq!(app.chats[i].entries.back().unwrap().id, "yesterday");
    assert_eq!(app.chats[i].inbox_preview().unwrap().id, original);
    assert_eq!(app.filtered(), order);
    let _ = app.update(Msg::History(app.epoch, i, Ok(history)));
    assert_eq!(app.filtered(), order);
    assert!(matches!(app.chats[i].inbox_head, InboxHead::Timeline));
}

#[tokio::test]
async fn first_open_offline_preserves_preview_until_a_live_message_arrives() {
    let mut app = local().await;
    let i = 2;
    let latest = app.chats[i].inbox_preview().unwrap().id.clone();
    let mut old = app.active.service.history(&app.chats[i].id).await.unwrap();
    old.pop();
    assert!(!old.is_empty());
    let order = app.filtered();
    let _loading = app.update(Msg::Select(i));
    let _ = app.update(Msg::Cached(app.epoch, i, old));
    let _ = app.update(Msg::History(app.epoch, i, Err("offline".into())));
    assert_eq!(app.filtered(), order);
    assert_eq!(app.chats[i].inbox_preview().unwrap().id, latest);
    let _ = app.update(Msg::FindMessage(search::Edit::Open(app.main)));
    let _ = app.update(Msg::FindMessage(search::Edit::Run));
    assert!(
        message_search::search_state(&app)
            .hits
            .iter()
            .any(|h| h.mid == latest)
    );
    let _ = app.update(Msg::Escape(app.main));
    let _ = app.read(i);
    assert!(app.chats[i].last_read.is_none());
    let _ = app.update(event(&app, i, "new"));
    assert_eq!(app.filtered()[0], i);
    assert_eq!(app.chats[i].inbox_preview().unwrap().id, "new");
}

#[tokio::test]
async fn first_open_empty_summary_does_not_resurrect_old_inbox_activity() {
    let mut app = local().await;
    let i = 1;
    let cache = app.active.service.history(&app.chats[i].id).await.unwrap();
    app.chats[i].entries.clear();
    let order = app.filtered();
    let _loading = app.update(Msg::Select(i));
    let _ = app.update(Msg::Cached(app.epoch, i, cache));
    assert_eq!(app.filtered(), order);
    assert!(app.chats[i].inbox_preview().is_none());
    let _ = app.update(event(&app, i, "during-load"));
    let _ = app.update(Msg::History(app.epoch, i, Ok(vec![])));
    assert_eq!(app.filtered()[0], i);
    assert_eq!(app.chats[i].inbox_preview().unwrap().id, "during-load");
}

#[tokio::test]
async fn history_is_cursor_based_and_single_flight() {
    let mut app = local().await;
    let initial = app.chats[0].entries[0].id.clone();
    let task = app.update(Msg::Older(app.epoch, 0));
    let duplicate = app.update(Msg::Older(app.epoch, 0));
    run(&mut app, duplicate).await;
    assert!(app.chats[0].paging);
    assert_eq!(app.chats[0].entries.len(), PAGE);
    run(&mut app, task).await;
    assert_eq!(app.chats[0].entries[PAGE].id, initial);
    for _ in 0..55 {
        let task = app.update(Msg::Older(app.epoch, 0));
        run(&mut app, task).await;
    }
    let c = &app.chats[0];
    assert_eq!(c.entries.len(), 2005);
    assert!(!c.more);
    let ids: std::collections::HashSet<_> = c.entries.iter().map(|m| &m.id).collect();
    assert_eq!(ids.len(), 2005);
}

#[tokio::test]
async fn live_event_echo_and_unread_state_follow_the_viewport() {
    let mut app = local().await;
    let id = app.main;
    let n = app.chats[0].entries.len();
    let _ = app.update(Msg::Scrolled(id, 0, true, false));
    let m = event(&app, 0, "first");
    let _ = app.update(m.clone());
    let _ = app.update(m);
    assert_eq!(app.chats[0].entries.len(), n + 1);
    assert_eq!(app.chats[0].unread, 1);
    assert!(app.fx.away.contains(&id));
    assert_eq!(app.chats[0].tail, 1);
    let t = app.update(Msg::Scrolled(id, 0, false, false));
    run(&mut app, t).await;
    assert_eq!(app.chats[0].last_read.as_deref(), Some("first"));
    assert_eq!(app.chats[0].unread, 0);
    let _ = app.update(Msg::Focused(id, false));
    let _ = app.update(event(&app, 0, "second"));
    assert_eq!(app.chats[0].unread, 1);
    let _ = app.update(Msg::Focused(id, true));
    assert_eq!(app.chats[0].unread, 0);
    let before = app.chats[3].unread;
    let _ = app.update(event(&app, 3, "other"));
    assert_eq!(app.chats[3].unread, before + 1);
    assert_eq!(app.filtered()[0], 3);
    assert_eq!(app.chats[3].entries.back().unwrap().name, "Kai");
    assert_eq!(app.current, 0);
}

#[tokio::test]
async fn late_history_cannot_discard_push_or_restore_old_account() {
    let mut app = local().await;
    let refresh = app.update(Msg::Refresh(0));
    let _ = app.update(event(&app, 0, "live"));
    run(&mut app, refresh).await;
    let c = &app.chats[0];
    assert_eq!(c.entries.back().unwrap().id, "live");
    assert_eq!(c.entries.iter().filter(|e| e.id == "live").count(), 1);
    let stale = event(&app, 0, "old");
    app.epoch += 1;
    let _ = app.update(stale);
    assert_eq!(app.chats[0].entries.back().unwrap().id, "live");
}

#[tokio::test]
async fn manual_refresh_keeps_drafts_and_selection() {
    let mut app = local().await;
    let _ = app.update(Msg::Draft(0, "in progress".into()));
    let _ = app.update(Msg::Pull(true));
    let task = app.update(Msg::Sync);
    assert!(app.fx.refreshing && !app.fx.pulling);
    run(&mut app, task).await;
    assert!(!app.fx.refreshing);
    assert_eq!(app.chats[app.current].draft, "in progress");
}

#[tokio::test]
async fn quote_jump_and_delete_require_permission_and_confirmation() {
    let mut a = local().await;
    let id = a.main;
    let parent = a.chats[0]
        .entries
        .iter()
        .rev()
        .find(|e| !e.mine)
        .unwrap()
        .id
        .clone();
    a.chats[0].details.as_mut().unwrap().admin_delete = false;
    dispatch(&mut a, Msg::Desk(Command::Delete(id, 0, parent.clone()))).await;
    assert!(a.desktop.panel.is_none());
    dispatch(&mut a, Msg::Desk(Command::Reply(id, 0, parent.clone()))).await;
    dispatch(&mut a, Msg::Draft(0, "A reply".into())).await;
    dispatch(&mut a, Msg::Send(0)).await;
    assert!(a.chats[0].reply.is_none());
    let reply = a.chats[0].entries.back().unwrap();
    assert_eq!(reply.reply.as_ref().unwrap().id, parent);
    let mid = reply.id.clone();
    dispatch(&mut a, Msg::Desk(Command::Jump(id, 0, parent.clone()))).await;
    assert_eq!(a.fx.jumps[&id].1.as_ref(), Some(&parent));
    dispatch(&mut a, Msg::Desk(Command::Delete(id, 0, mid.clone()))).await;
    dispatch(&mut a, Msg::Desk(Command::Close)).await;
    assert!(a.chats[0].known.contains(&mid));
    dispatch(&mut a, Msg::Desk(Command::Delete(id, 0, mid.clone()))).await;
    dispatch(&mut a, Msg::Desk(Command::Confirm)).await;
    assert!(
        a.chats[0]
            .entries
            .iter()
            .any(|m| m.id == mid && m.kind == chat_service::MessageKind::Deleted)
    );
    assert!(
        a.active
            .service
            .history(&a.chats[0].id)
            .await
            .unwrap()
            .iter()
            .any(|m| m.id == mid && m.kind == chat_service::MessageKind::Deleted)
    )
}
#[tokio::test]
async fn jump_cancel_late_page_return_and_deleted_target_preserve_unread() {
    let mut app = local().await;
    let id = app.main;
    let chat = app.chats[0].id.clone();
    let mut mid = app.chats[0].entries[0].id.clone();
    for _ in 0..3 {
        mid = app.active.service.older(&chat, &mid).await.unwrap()[0]
            .id
            .clone();
    }
    app.fx.offsets.borrow_mut().insert((id, 0), 312.);
    app.fx.away.insert(id);
    app.chats[0].unread = 4;
    let jump = || Msg::Desk(Command::Jump(id, 0, mid.clone()));
    let request = app.update(jump());
    assert!(app.desktop.seeking.contains_key(&id));
    let _ = app.update(Msg::Escape(id));
    run(&mut app, request).await;
    assert!(!app.fx.jumps.contains_key(&id));
    assert_eq!(app.chats[0].entries.len(), PAGE * 2);
    dispatch(&mut app, jump()).await;
    assert_eq!(app.chats[0].entries.len(), PAGE * 4);
    assert_eq!(app.fx.jumps[&id].1.as_ref(), Some(&mid));
    dispatch(&mut app, Msg::Desk(Command::Return(id))).await;
    assert_eq!(app.fx.restore[&id], 312.);
    app.chats[0].deleted(&mid);
    dispatch(&mut app, jump()).await;
    assert!(app.fx.jump_error[&id].contains("deleted"));
    let late = app
        .active
        .service
        .history(&chat)
        .await
        .unwrap()
        .pop()
        .unwrap();
    dispatch(
        &mut app,
        Msg::Desk(Command::Quote(0, 0, mid.clone(), Some(Box::new(late)))),
    )
    .await;
    assert_eq!(app.chats[0].quotes[&mid].text, "Message deleted");
    assert_eq!(app.chats[0].unread, 4);
}

#[tokio::test]
async fn unread_boundary_pages_and_local_reminder_survives_reselection() {
    let mut app = local().await;
    let id = app.main;
    app.chats[0].unread = (PAGE + 5) as u32;
    dispatch(&mut app, Msg::Select(0)).await;
    let c = &app.chats[0];
    assert_eq!(c.boundary.as_ref(), Some(&c.entries[PAGE - 5].id));
    assert_eq!(c.unread, (PAGE + 5) as u32);
    let mid = c.entries[PAGE].id.clone();
    let _ = app.update(Msg::Pop);
    let pop = *app.windows.keys().next().unwrap();
    assert!(app.fx.away.contains(&pop));
    assert_eq!(app.fx.jumps[&pop].1, app.chats[0].boundary);
    dispatch(&mut app, Msg::Desk(Command::MarkUnread(id, 0, mid.clone()))).await;
    dispatch(&mut app, Msg::Select(2)).await;
    dispatch(&mut app, Msg::Select(0)).await;
    assert_eq!(app.fx.jumps[&id].1.as_ref(), Some(&mid));
    dispatch(&mut app, Msg::Bottom(id)).await;
    dispatch(&mut app, Msg::Scrolled(id, 0, true, true)).await;
    dispatch(&mut app, Msg::Scrolled(id, 0, true, false)).await;
    assert!(app.chats[0].reminder.is_some());
    dispatch(&mut app, Msg::Bottom(id)).await;
    dispatch(&mut app, Msg::Scrolled(id, 0, false, false)).await;
    assert_eq!(app.chats[0].unread, 0);
    assert!(app.chats[0].boundary.is_none());
}

#[tokio::test]
async fn quote_jump_pages_until_the_original_is_loaded() {
    let mut app = local().await;
    let c = &app.chats[0];
    let id = app.main;
    let older = app
        .active
        .service
        .older(&c.id, &c.entries[0].id)
        .await
        .unwrap();
    let mid = older[0].id.clone();
    dispatch(&mut app, Msg::Desk(Command::Jump(id, 0, mid.clone()))).await;
    assert!(app.chats[0].known.contains(&mid));
    assert_eq!(app.fx.jumps[&id].1.as_ref(), Some(&mid));
    assert!(app.desktop.seeking.is_empty());
    assert_eq!(app.chats[0].entries.len(), 2 * PAGE);
}

#[tokio::test]
async fn a_reaction_popover_remains_anchored_on_reentry() {
    let mut app = local().await;
    let id = app.main;
    let msg = Msg::Hover(id, 0, "anchor".into(), Icon::default(), true);
    let start = iced::Point::new(80., 90.);
    app.fx
        .pointers
        .borrow_mut()
        .insert(id, (start, Default::default()));
    dispatch(&mut app, msg.clone()).await;
    app.fx
        .pointers
        .borrow_mut()
        .insert(id, (iced::Point::new(120., 90.), Default::default()));
    dispatch(&mut app, msg).await;
    assert_eq!(app.fx.hover.unwrap().1, start);
}

mod message_search;
