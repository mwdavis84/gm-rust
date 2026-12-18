use super::*;
#[tokio::test]
async fn pin_list_reopens_and_seeks_older_messages() {
    use message_pins::{Op, msg};
    let mut app = local().await;
    let id = app.main;
    let mid = app.chats[0].pins.rows[1].id.clone();
    assert!(!app.chats[0].known.contains(&mid));
    assert!(app.chats[0].pins.rows[2].deleted);
    dispatch(&mut app, msg(Op::Dismiss(id, 0))).await;
    dispatch(&mut app, msg(Op::Open(id, 0))).await;
    assert!(app.chats[0].pins.dismissed.is_some());
    dispatch(&mut app, msg(Op::Jump(id, 0, mid.clone()))).await;
    assert!(app.chats[0].known.contains(&mid));
    assert_eq!(app.fx.jumps[&id].1.as_ref(), Some(&mid));
    let c = &mut app.chats[0];
    c.entries.iter_mut().find(|e| e.id == mid).unwrap().kind = chat_service::MessageKind::Deleted;
    c.regroup();
    assert!(c.pins.rows[1].text.is_empty());
    dispatch(&mut app, msg(Op::Refresh(0))).await;
    let row = &app.chats[0].pins.rows[1];
    assert!(row.deleted && row.text.is_empty());
}

#[tokio::test]
async fn denied_pin_change_keeps_the_server_list() {
    use message_pins::{Op, msg};
    let mut app = local().await;
    let rows = app.chats[0].pins.rows.clone();
    let mid = rows[0].id.clone();
    let _task = app.update(msg(Op::Change(app.main, 0, mid.clone(), false)));
    let t = app.chats[0].pins.request.unwrap();
    let epoch = app.epoch;
    dispatch(
        &mut app,
        msg(Op::Done(
            epoch,
            0,
            t,
            Ok(rows),
            Some((mid.clone(), false, Err("Denied".into()))),
        )),
    )
    .await;
    let pins = &app.chats[0].pins;
    assert!(pins.has(&mid) && !pins.busy);
    assert_eq!(pins.error, "Denied");
}

#[tokio::test]
async fn dm_pins_reconcile_a_concurrent_unpin() {
    use message_pins::{Op, msg};
    let mut app = local().await;
    let id = app.main;
    dispatch(&mut app, Msg::Select(1)).await;
    let c = &app.chats[1];
    assert!(c.pins.loaded && c.pins.rows.is_empty());
    let mid = c.entries.back().unwrap().id.clone();
    dispatch(&mut app, msg(Op::Change(id, 1, mid.clone(), true))).await;
    assert!(app.chats[1].pins.has(&mid));
    app.active
        .service
        .set_message_pin(&app.chats[1].id, &mid, false)
        .await
        .unwrap();
    dispatch(&mut app, msg(Op::Change(id, 1, mid, false))).await;
    let pins = &app.chats[1].pins;
    assert!(pins.loaded && pins.rows.is_empty() && pins.error.is_empty());
    assert_eq!(app.chats[0].pins.rows.len(), 3);
}
