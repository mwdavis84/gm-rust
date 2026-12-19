use super::*;
#[tokio::test]
async fn pin_sync_preserves_local_slots_when_missing_chats_return() {
    use organization::Change::*;
    let mut app = local().await;
    for i in [0, 4, 1] {
        dispatch(
            &mut app,
            Msg::Organize(Menu(Some((i, iced::Point::ORIGIN)))),
        )
        .await;
        dispatch(&mut app, Msg::Organize(Pin)).await;
    }
    app.chats[1].archived = true;
    dispatch(&mut app, Msg::Organize(ComparePins)).await;
    let pending = app.update(Msg::Organize(PublishPins));
    app.chats[1].archived = false;
    run(&mut app, pending).await;
    assert_eq!(
        app.loaded_pins(),
        ["local-1", "local-4", app.chats[0].id.as_str(), "local-2"]
    );
    app.chats[1].archived = true;
    dispatch(&mut app, Msg::Organize(ComparePins)).await;
    dispatch(&mut app, Msg::Organize(RestorePins)).await;
    app.chats[1].archived = false;
    assert_eq!(app.loaded_pins()[0], "local-1");
}
#[tokio::test]
async fn chat_pin_sync_previews_unseen_slots_and_keeps_offline_edits_on_failure() {
    use organization::{Change::*, PinSync};
    let mut app = local().await;
    let svc = app.active.service.clone();
    let initial = svc.chat_pins().await.unwrap();
    for (i, op) in [(0, Pin), (4, Pin), (4, Move(false))] {
        dispatch(
            &mut app,
            Msg::Organize(Menu(Some((i, iced::Point::ORIGIN)))),
        )
        .await;
        dispatch(&mut app, Msg::Organize(op)).await;
    }
    assert_eq!(app.loaded_pins(), [app.chats[0].id.as_str(), "local-4"]);
    assert_eq!(svc.chat_pins().await.unwrap(), initial);
    dispatch(&mut app, Msg::Organize(ComparePins)).await;
    let _ = app.view(app.main);
    let Some(PinSync::Review { merged, .. }) = &app.organization.sync else {
        panic!()
    };
    assert_eq!(
        merged,
        &[app.chats[0].id.as_str(), "unseen", "local-4", "local-2"]
    );
    dispatch(&mut app, Msg::Organize(CancelPins)).await;
    assert_eq!(svc.chat_pins().await.unwrap(), initial);
    dispatch(&mut app, Msg::Organize(ComparePins)).await;
    dispatch(&mut app, Msg::Organize(PublishPins)).await;
    let saved = svc.chat_pins().await.unwrap();
    assert_eq!(
        saved,
        [app.chats[0].id.as_str(), "unseen", "local-4", "local-2"]
    );
    assert_eq!(
        app.loaded_pins(),
        [app.chats[0].id.as_str(), "local-4", "local-2"]
    );
    dispatch(&mut app, Msg::Organize(CancelPins)).await;
    dispatch(
        &mut app,
        Msg::Organize(Menu(Some((4, iced::Point::ORIGIN)))),
    )
    .await;
    dispatch(&mut app, Msg::Organize(Pin)).await;
    dispatch(&mut app, Msg::Organize(ComparePins)).await;
    let Some(PinSync::Review { removed, .. }) = &app.organization.sync else {
        panic!()
    };
    assert_eq!(removed, &["local-4"]);
    svc.replace_chat_pins(&saved, &initial).await.unwrap();
    dispatch(&mut app, Msg::Organize(PublishPins)).await;
    assert!(matches!(app.organization.sync, Some(PinSync::Error(_))));
    assert_eq!(app.loaded_pins(), [app.chats[0].id.as_str(), "local-2"]);
    assert_eq!(svc.chat_pins().await.unwrap(), initial);
    dispatch(&mut app, Msg::Organize(ComparePins)).await;
    dispatch(&mut app, Msg::Organize(RestorePins)).await;
    assert_eq!(
        app.loaded_pins(),
        ["local-4", app.chats[0].id.as_str(), "local-2"]
    );
    let task = app.update(Msg::Organize(ComparePins));
    dispatch(&mut app, Msg::Organize(CancelPins)).await;
    run(&mut app, task).await;
    assert!(app.organization.sync.is_none());
}
