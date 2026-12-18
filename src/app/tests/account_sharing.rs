use super::*;
#[tokio::test]
async fn sharing_needs_confirmation_and_replaces_qr() {
    use profile::{
        Edit,
        details::{Op, msg},
    };
    let mut app = local().await;
    dispatch(&mut app, Msg::AccountEdit(Edit::Open)).await;
    dispatch(&mut app, msg(Op::Open(true))).await;
    let original = app.active.service.showcase().await.unwrap().share;
    dispatch(&mut app, msg(Op::ConfirmSharing(true))).await;
    dispatch(&mut app, msg(Op::ConfirmSharing(false))).await;
    dispatch(&mut app, msg(Op::ToggleSharing)).await;
    assert_eq!(app.active.service.showcase().await.unwrap().share, original);
    dispatch(&mut app, msg(Op::ConfirmSharing(true))).await;
    let _pending = app.update(msg(Op::ToggleSharing));
    let epoch = app.epoch;
    let serial = app.desktop.account.serial;
    dispatch(&mut app, msg(Op::Declined(epoch, serial))).await;
    let f = app.desktop.account.details.as_ref().unwrap();
    assert!(f.qr.is_some() && f.draft.share == original);
    dispatch(&mut app, msg(Op::ConfirmSharing(true))).await;
    dispatch(&mut app, msg(Op::ToggleSharing)).await;
    let f = app.desktop.account.details.as_ref().unwrap();
    assert!(f.qr.is_none() && f.draft.share.is_none() && f.draft.can_toggle);
    dispatch(&mut app, msg(Op::ConfirmSharing(true))).await;
    dispatch(&mut app, msg(Op::ToggleSharing)).await;
    let f = app.desktop.account.details.as_ref().unwrap();
    assert!(f.qr.is_some() && f.draft.share != original);
}
#[tokio::test]
async fn account_details_preserve_omissions_rejections_and_stale_reads() {
    use profile::{
        Edit,
        details::{Op, msg},
    };
    let mut app = local().await;
    dispatch(&mut app, Msg::AccountEdit(Edit::Open)).await;
    dispatch(&mut app, msg(Op::Open(false))).await;
    let before = app.active.service.showcase().await.unwrap();
    dispatch(&mut app, msg(Op::Bio(String::new()))).await;
    dispatch(&mut app, msg(Op::Save)).await;
    let saved = app.active.service.showcase().await.unwrap();
    assert_eq!(saved.bio.as_deref(), Some(""));
    assert_eq!(saved.song, before.song);
    assert_eq!(saved.share, before.share);
    dispatch(&mut app, msg(Op::Left(1))).await;
    dispatch(&mut app, msg(Op::Save)).await;
    let gallery = app
        .active
        .service
        .showcase()
        .await
        .unwrap()
        .gallery
        .unwrap();
    assert!(
        matches!(gallery.first(),Some(Media::Illustration(bytes)) if *bytes==include_bytes!("../../../crates/local/assets/trail.svg"))
    );
    dispatch(&mut app, msg(Op::Remove(0))).await;
    dispatch(&mut app, msg(Op::Save)).await;
    assert!(
        app.desktop
            .account
            .details
            .as_ref()
            .unwrap()
            .status
            .contains("three")
    );
    dispatch(&mut app, msg(Op::Back)).await;
    dispatch(&mut app, msg(Op::Open(false))).await;
    dispatch(&mut app, msg(Op::Bio("unsaved".into()))).await;
    app.desktop.account.saving = true;
    let serial = app.desktop.account.serial;
    let epoch = app.epoch;
    dispatch(
        &mut app,
        msg(Op::Loaded(epoch, serial, Err("Denied".into()))),
    )
    .await;
    let f = app.desktop.account.details.as_ref().unwrap();
    assert_eq!(f.status, "Denied");
    assert_eq!(f.original.as_ref().unwrap().bio.as_deref(), Some(""));
    assert_eq!(f.draft.bio.as_deref(), Some("unsaved"));
    app.desktop.account.saving = true;
    let sparse = chat_service::Showcase {
        bio: Some("unsaved".into()),
        ..Default::default()
    };
    dispatch(&mut app, msg(Op::Loaded(epoch, serial, Ok((sparse, None))))).await;
    let f = app.desktop.account.details.as_ref().unwrap();
    assert_eq!(f.draft.song, before.song);
    assert_eq!(f.draft.gallery.as_ref().unwrap().len(), 3);
    assert!(f.draft.share.is_none());
    dispatch(&mut app, msg(Op::Back)).await;
    dispatch(&mut app, msg(Op::Open(true))).await;
    dispatch(&mut app, msg(Op::Loaded(epoch, serial, Err("late".into())))).await;
    let f = app.desktop.account.details.as_ref().unwrap();
    assert!(f.qr.is_some() && f.status.is_empty());
}
