use super::*;
use chat_service::{Live, MessageKind as K, Revision};
use edits::Op as Edit;
use sending::Op as Recovery;

fn post(app: &App, id: &str, body: &str) -> Message {
    let Msg::Live(_, Live::Message(_, mut m)) = event(app, 0, id) else {
        unreachable!()
    };
    m.body = body.into();
    *m
}

fn push(app: &mut App, i: usize, m: Message) {
    let _ = app.update(Msg::Live(
        app.epoch,
        Live::Message(app.chats[i].id.clone(), Box::new(m)),
    ));
}

#[tokio::test]
async fn edit_notices_target_only_one_row_across_cache_refresh_and_popout() {
    let mut app = local().await;
    let _ = app.update(Msg::Pop);
    let pop = *app.windows.keys().next().unwrap();
    let mut a = post(&app, "a", "Meet at 6");
    a.reactions.push(Reaction {
        icon: Icon::default(),
        mine: true,
        count: 1,
        users: vec![app.active.me.id.clone()],
    });
    a.reply = Some(chat_service::Reply {
        id: "base".into(),
        ..Default::default()
    });
    a.media = Some(Media::Illustration(app.chats[0].avatar.unwrap()));
    let b = post(&app, "b", "Meet at 6");
    let mut edit = post(&app, "notice", "Meet at 7");
    edit.kind = K::Edit("a".into());
    edit.edited = Some(Revision { at: 7, sequence: 2 });
    let c = &mut app.chats[0];
    c.loading = true;
    c.loaded = false;
    let _ = app.cached_history(0, vec![a.clone(), b.clone(), edit.clone()]);
    assert_eq!(app.chats[0].entries.len(), 2);
    assert_eq!(app.chats[0].entries[0].body, "Meet at 7");
    let _ = app.history_loaded(0, Ok(vec![a.clone(), b.clone()]));
    let _ = app.update(Msg::Select(1));
    let tail = app.chats[0].tail;
    let mut late = edit.clone();
    late.edited = Some(Revision { at: 7, sequence: 1 });
    late.body = "Intermediate".into();
    push(&mut app, 0, edit.clone());
    push(&mut app, 0, late);
    let mut newer = edit.clone();
    newer.edited = Some(Revision { at: 8, sequence: 3 });
    newer.body = "Meet at 8".into();
    push(&mut app, 0, newer.clone());
    push(&mut app, 0, edit.clone());
    push(&mut app, 0, newer);
    let c = &app.chats[app.index(pop)];
    assert_eq!(c.tail, tail);
    assert_eq!(c.entries.len(), 2);
    let e = &c.entries[0];
    assert_eq!(e.body, "Meet at 8");
    assert_eq!(e.edited.unwrap().at, 8);
    assert_eq!(e.name, "Kai");
    assert_eq!(e.timestamp, a.timestamp);
    assert_eq!(e.reactions.len(), 1);
    assert_eq!(e.reply.as_ref().unwrap().id, "base");
    assert!(e.media.is_some());
    assert_eq!(e.height.get(), [None, None]);
    assert_eq!(c.entries[1].body, "Meet at 6");
    assert!(c.entries[1].edited.is_none());
    let _ = app.view(pop);
    app.chats[0].deleted("a");
    edit.edited = Some(Revision {
        at: 10,
        sequence: 4,
    });
    push(&mut app, 0, edit);
    let _ = app.history_loaded(0, Ok(vec![a, b]));
    let e = &app.chats[0].entries[0];
    assert_eq!(e.kind, K::Deleted);
    assert!(e.edited.is_none() && e.media.is_none());
}

#[tokio::test]
async fn pending_revision_survives_paging_without_crossing_conversations() {
    let mut app = local().await;
    let a = post(&app, "outside", "before");
    let mut edit = post(&app, "notice", "after");
    edit.edited = Some(Revision { at: 3, sequence: 1 });
    edit.kind = K::Edit(a.id.clone());
    push(&mut app, 0, edit);
    let _ = app.update(Msg::Desk(Command::Quote(
        app.epoch,
        0,
        a.id.clone(),
        Some(Box::new(a.clone())),
    )));
    assert_eq!(app.chats[0].quotes[&a.id].text, "after");
    let _ = app.history_loaded(1, Ok(vec![a.clone()]));
    assert_eq!(app.chats[1].entries[0].body, "before");
    let cursor = app.chats[0].entries[0].id.clone();
    let _ = app.page_loaded(0, cursor, Ok(vec![a]));
    assert_eq!(app.chats[0].entries[0].body, "after");
}

#[tokio::test]
async fn edit_caption_retains_media_mentions_reply_reactions_and_next_draft() {
    let mut app = local().await;
    let id = app.main;
    let c = &mut app.chats[0];
    c.draft = "@Maya :gm_0_1:".into();
    c.mentions.push(Mention {
        user_id: "user".into(),
        range: 0..5,
    });
    c.reply = Some(c.entries.back().unwrap().as_reply());
    c.attachments.push(Media::Illustration(c.avatar.unwrap()));
    dispatch(&mut app, Msg::Send(0)).await;
    let mid = app.chats[0].entries.back().unwrap().id.clone();
    dispatch(&mut app, Msg::React(0, mid.clone(), Icon::default())).await;
    app.chats[0].draft = "another draft".into();
    assert!(app.can_correct(0, &mid));
    let open = Msg::Correct(0, Edit::Open(id, Some(mid.clone())));
    dispatch(&mut app, open.clone()).await;
    dispatch(&mut app, Msg::Correct(0, Edit::Input("cancel me".into()))).await;
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(app.chats[0].correction.is_none());
    dispatch(&mut app, open).await;
    let _ = app.view(id);
    for op in [Edit::Input("Hi @Maya :gm_0_1:".into()), Edit::Save(id)] {
        dispatch(&mut app, Msg::Correct(0, op)).await;
    }
    assert!(app.chats[0].correction.is_none());
    dispatch(&mut app, Msg::Refresh(0)).await;
    let e = app.chats[0].entries.back().unwrap();
    assert_eq!(e.body, "Hi @Maya :gm_0_1:");
    assert!(e.edited.is_some() && e.reply.is_some() && e.media.is_some());
    assert_eq!(e.mentions[0].range, 3..8);
    assert_eq!(e.reactions.len(), 1);
    assert_eq!(app.chats[0].draft, "another draft");
    app.chats[0].entries.back_mut().unwrap().timestamp -= 901;
    assert!(!app.can_correct(0, &mid));
    assert!(app.active.service.supports_edits(true));
}

#[tokio::test]
async fn lost_ack_then_late_echo_or_history_never_reposts_or_merges_drafts() {
    for history in [false, true] {
        let mut app = local().await;
        let epoch = app.epoch;
        let mut echo = post(&app, "confirmed", "first");
        echo.author = app.active.me.clone();
        echo.source_guid = Some("send-id".into());
        app.chats[0].draft = "first".into();
        let _ = app.update(Msg::Send(0));
        app.chats[0]
            .pending
            .as_ref()
            .unwrap()
            .progress
            .set_guid("send-id".into());
        app.chats[0].draft = "next".into();
        dispatch(&mut app, Msg::Written(epoch, 0, Err("timeout".into()))).await;
        dispatch(&mut app, Msg::Recover(0, Recovery::Retry)).await;
        assert!(app.chats[0].failure.as_ref().unwrap().progress.uncertain());
        let _ = app.view(app.main);
        let _ = app.update(Msg::Recover(0, Recovery::Check));
        if history {
            let _ = app.history_loaded(0, Ok(vec![echo.clone()]));
        } else {
            let _ = app.history_loaded(0, Err("offline".into()));
            assert!(!app.chats[0].failure.as_ref().unwrap().checked);
            let _ = app.history_loaded(0, Ok(vec![]));
            assert!(app.chats[0].failure.as_ref().unwrap().checked);
        }
        push(&mut app, 0, echo.clone());
        push(&mut app, 0, echo);
        dispatch(&mut app, Msg::Recover(0, Recovery::Retry)).await;
        let c = &app.chats[0];
        assert!(c.failure.is_none() && c.pending.is_none());
        assert_eq!(c.draft, "next");
        assert_eq!(c.entries.iter().filter(|e| e.body == "first").count(), 1);
        assert!(
            !app.active
                .service
                .history(&c.id)
                .await
                .unwrap()
                .iter()
                .any(|m| m.body == "first")
        );
    }
}

#[tokio::test]
async fn recovery_is_explicit_and_preserves_the_new_composer() {
    let mut app = local().await;
    let id = app.main;
    for discard in [false, true] {
        app.chats[0].draft = "failed".into();
        let _ = app.update(Msg::Send(0));
        app.chats[0].draft = "next".into();
        let _ = app.update(Msg::Written(app.epoch, 0, Err("Offline".into())));
        for op in [
            Edit::Open(id, None),
            Edit::Input("corrected".into()),
            Edit::Save(id),
        ] {
            dispatch(&mut app, Msg::Correct(0, op)).await;
        }
        dispatch(&mut app, Msg::Recover(0, Recovery::Discard)).await;
        if discard {
            dispatch(&mut app, Msg::Recover(0, Recovery::Confirm)).await;
        } else {
            dispatch(&mut app, Msg::Recover(0, Recovery::Cancel)).await;
            dispatch(&mut app, Msg::Recover(0, Recovery::Retry)).await;
        }
        assert_eq!(app.chats[0].draft, "next");
        assert!(app.chats[0].failure.is_none());
        assert_eq!(
            app.chats[0]
                .entries
                .iter()
                .filter(|e| e.body == "corrected")
                .count(),
            1
        );
    }
    let c = &mut app.chats[0];
    let image = Media::Illustration(c.avatar.unwrap());
    c.attachments = vec![image.clone(), image, Media::Remote("test".into())];
    assert!(c.duplicate_draft());
    let _ = app.update(Msg::Reorder(0, 0, 2));
    assert!(matches!(&app.chats[0].attachments[0], Media::Remote(_)));
    app.chats[0].draft = "a".repeat(1001);
    let _ = app.update(Msg::Send(0));
    assert!(app.chats[0].pending.is_none());
    assert_eq!(chat_service::message_len("🙂:gm_0_1:"), 2);
}

#[tokio::test]
async fn manual_retry_reuses_the_id_and_stops_on_an_echo_during_upload() {
    let mut app = local().await;
    app.chats[0].draft = "Lost ack".into();
    let _ = app.update(Msg::Send(0));
    app.chats[0]
        .pending
        .as_ref()
        .unwrap()
        .progress
        .set_guid("same".into());
    let _ = app.update(Msg::Written(app.epoch, 0, Err("timeout".into())));
    let _ = app.history_loaded(0, Ok(vec![]));
    let _ = app.update(Msg::Recover(0, Recovery::Retry));
    let progress = app.chats[0].pending.as_ref().unwrap().progress.clone();
    assert_eq!(progress.guid(), Some("same"));
    let mut echo = post(&app, "one", "Lost ack");
    echo.source_guid = Some("same".into());
    push(&mut app, 0, echo.clone());
    assert!(progress.uncertain());
    echo.author = app.active.me.clone();
    echo.id = "two".into();
    push(&mut app, 0, echo);
    assert!(!progress.uncertain());
    let _ = app.update(Msg::Written(app.epoch, 0, Err("Already sent".into())));
    assert!(app.chats[0].failure.is_none());
}

#[test]
fn announcement_admin_edit_window_is_bounded() {
    use chat_service::edit_allowed;
    assert!(edit_allowed(100, 999, false));
    assert!(!edit_allowed(100, 1000, false));
    assert!(edit_allowed(100, 1000, true));
    assert!(!edit_allowed(100, 100 + 30 * 86400, true));
    assert!(!edit_allowed(100, 99, true));
}

#[tokio::test]
async fn edit_my_dm_from_a_popout_and_keep_the_next_draft() {
    let mut app = local().await;
    let i = app.chats.iter().position(|c| !c.group).unwrap();
    dispatch(&mut app, Msg::Select(i)).await;
    let incoming = &app.chats[i].entries.back().unwrap().id;
    assert!(!app.can_correct(i, incoming));
    app.chats[i].draft = "See you Friday".into();
    dispatch(&mut app, Msg::Send(i)).await;
    let mid = app.chats[i].entries.back().unwrap().id.clone();
    assert!(app.can_correct(i, &mid));
    let _ = app.update(Msg::Pop);
    let pop = *app.windows.keys().next().unwrap();
    app.chats[i].draft = "Separate draft".into();
    dispatch(&mut app, Msg::Select(0)).await;
    for op in [
        Edit::Open(pop, Some(mid.clone())),
        Edit::Input("See you Saturday".into()),
        Edit::Save(pop),
    ] {
        dispatch(&mut app, Msg::Correct(i, op)).await;
    }
    assert!(app.chats[i].correction.is_none());
    dispatch(&mut app, Msg::Refresh(i)).await;
    let c = &app.chats[i];
    assert_eq!(c.entries.back().unwrap().id, mid);
    assert_eq!(c.entries.back().unwrap().body, "See you Saturday");
    assert!(c.entries.back().unwrap().edited.is_some());
    assert_eq!(c.draft, "Separate draft");
    assert_eq!(app.current, 0);
    let _ = app.view(pop);
}
