use super::*;
#[tokio::test]
async fn former_groups_keep_removals_pending_and_denials_out_of_the_inbox() {
    use chat_service::Eligibility;
    use former::Op;
    let mut app = local().await;
    let id = app.main;
    let count = app.chats.len();
    dispatch(&mut app, Msg::Former(Op::Open)).await;
    let _ = app.view(id);
    dispatch(&mut app, Msg::Former(Op::Search("walkS".into()))).await;
    assert_eq!(
        app.desktop.former.filtered().next().unwrap().eligibility,
        Eligibility::Pending
    );
    assert_eq!(app.desktop.former.filtered().count(), 1);
    dispatch(&mut app, Msg::Former(Op::Search(String::new()))).await;
    for key in ["past-1", "past-2", "past-3"] {
        dispatch(&mut app, Msg::Former(Op::Review(Some(key.into())))).await;
        assert!(app.desktop.former.confirm.is_none());
    }
    dispatch(&mut app, Msg::Former(Op::Review(Some("past-4".into())))).await;
    dispatch(&mut app, Msg::Former(Op::Confirm)).await;
    assert_eq!(
        app.desktop.former.groups[4].eligibility,
        Eligibility::Denied
    );
    assert_eq!(app.chats.len(), count);
    dispatch(&mut app, Msg::Former(Op::Review(Some("past-0".into())))).await;
    dispatch(&mut app, Msg::Former(Op::Review(None))).await;
    dispatch(&mut app, Msg::Former(Op::Confirm)).await;
    assert_eq!(app.chats.len(), count);
    dispatch(&mut app, Msg::Former(Op::Review(Some("past-0".into())))).await;
    let _ = app.view(id);
    dispatch(&mut app, Msg::Former(Op::Confirm)).await;
    assert_eq!(app.chats.len(), count + 1);
    assert_eq!(app.chats[app.current].id, "past-0");
    assert!(
        app.active
            .service
            .group_info("past-0")
            .await
            .unwrap()
            .find(&app.active.me.id)
            .is_some()
    );
    let left = app.chats[2].id.clone();
    app.active
        .service
        .change_group(&left, chat_service::GroupChange::Leave)
        .await
        .unwrap();
    // A departure on another device may leave a stale inbox entry.
    dispatch(&mut app, Msg::Former(Op::Open)).await;
    assert!(app.desktop.former.groups.iter().any(|g| g.id == left));
    app.chats[2].archived = true;
    dispatch(&mut app, Msg::Former(Op::Review(Some(left)))).await;
    dispatch(&mut app, Msg::Former(Op::Confirm)).await;
    assert_eq!(app.current, 2);
    assert!(!app.chats[2].archived);
    assert_eq!(app.chats.len(), count + 1);
}
