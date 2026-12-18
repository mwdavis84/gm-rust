use super::*;
#[tokio::test]
async fn account_editor_keeps_membership_and_rejects_stale_results() {
    use profile::Edit;
    let mut app = local().await;
    let group = app.chats[0].id.clone();
    let old = app.active.me.clone();
    let service = app.active.service.clone();
    service
        .change_group(
            &group,
            chat_service::GroupChange::Personal {
                nickname: Some("Trail".into()),
                avatar: Some(Bytes::from_static(b"trail")),
            },
        )
        .await
        .unwrap();
    let membership = service
        .group_info(&group)
        .await
        .unwrap()
        .find(&old.id)
        .unwrap()
        .user
        .clone();
    assert_eq!(membership.name, "Trail");
    assert!(membership.photo.is_some());
    dispatch(&mut app, Msg::AccountEdit(Edit::Open)).await;
    let _ = app.view(app.main);
    dispatch(&mut app, Msg::AccountEdit(Edit::Name("Single".into()))).await;
    dispatch(&mut app, Msg::AccountEdit(Edit::Save)).await;
    assert!(!app.desktop.account.error.is_empty());
    assert_eq!(service.profile().await.unwrap(), old);
    dispatch(
        &mut app,
        Msg::AccountEdit(Edit::Name("Jamie Morgan".into())),
    )
    .await;
    let epoch = app.epoch;
    let serial = app.desktop.account.serial;
    app.desktop.account.picking = true;
    let photo = Media::Encoded("demo".into(), Bytes::from_static(b"photo"));
    dispatch(
        &mut app,
        Msg::AccountEdit(Edit::Photo(epoch, serial, Ok(Some(photo)))),
    )
    .await;
    let _ = app.view(app.main);
    let _ = app.update(Msg::AccountEdit(Edit::Save));
    dispatch(
        &mut app,
        Msg::AccountEdit(Edit::Saved(epoch, serial, Err("Declined".into()))),
    )
    .await;
    assert_eq!(app.active.me, old);
    assert_eq!(app.desktop.account.error, "Declined");
    assert!(app.desktop.account.photo.is_some());
    let write = app.update(Msg::AccountEdit(Edit::Save));
    dispatch(&mut app, Msg::Desk(Command::Close)).await;
    run(&mut app, write).await;
    assert_eq!(app.active.me.name, "Jamie Morgan");
    assert_eq!(service.profile().await.unwrap(), app.active.me);
    assert_eq!(
        service
            .image(app.active.me.photo.as_deref().unwrap())
            .await
            .unwrap(),
        Bytes::from_static(b"photo")
    );
    assert_eq!(
        service
            .group_info(&group)
            .await
            .unwrap()
            .find(&old.id)
            .unwrap()
            .user,
        membership
    );
    dispatch(&mut app, Msg::AccountEdit(Edit::Open)).await;
    let next = app.desktop.account.serial;
    app.desktop.account.saving = true;
    dispatch(
        &mut app,
        Msg::AccountEdit(Edit::Saved(epoch + 1, next, Ok(old))),
    )
    .await;
    assert_eq!(app.active.me.name, "Jamie Morgan");
}

mod contact_safety;
