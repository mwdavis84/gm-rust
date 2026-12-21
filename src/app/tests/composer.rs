use super::*;

#[tokio::test]
async fn sending_keeps_existing_rows_still_until_they_scroll_up() {
    use iced::advanced::{renderer::Headless, widget};
    use iced_runtime::user_interface::{Cache, UserInterface};

    // The origin of the scrollable content moves with the existing rows.
    #[derive(Default)]
    struct Timeline(Option<f32>);
    impl widget::Operation for Timeline {
        fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn widget::Operation)) {
            visit(self);
        }
        fn scrollable(
            &mut self,
            id: Option<&widget::Id>,
            bounds: iced::Rectangle,
            _: iced::Rectangle,
            translation: iced::Vector,
            _: &mut dyn widget::operation::Scrollable,
        ) {
            if id == Some(&widget::Id::new("thread")) {
                self.0 = Some(bounds.y - translation.y);
            }
        }
    }

    let mut renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.into(), Some("tiny-skia"))
        .await
        .unwrap();
    for (width, compact, delayed) in [
        (420., true, true),
        (950., false, false),
        (1280., false, true),
    ] {
        let mut app = local().await;
        let _ = app.update(Msg::Desk(Command::Size(app.main, width)));
        app.look.compact = compact;
        let mut cache = Cache::new();
        let mut position = |app: &App, settled: bool| {
            let mut ui = UserInterface::build(
                app.view(app.main),
                iced::Size::new(width, 640.),
                std::mem::take(&mut cache),
                &mut renderer,
            );
            if settled {
                let later = std::time::Instant::now() + std::time::Duration::from_secs(1);
                let _ = ui.update(
                    &[iced::Event::Window(iced::window::Event::RedrawRequested(
                        later,
                    ))],
                    iced::mouse::Cursor::Unavailable,
                    &mut renderer,
                    &mut iced::advanced::clipboard::Null,
                    &mut vec![],
                );
            }
            let mut timeline = Timeline::default();
            ui.operate(&renderer, &mut timeline);
            cache = ui.into_cache();
            timeline.0.unwrap()
        };
        let _ = app.update(Msg::Draft(0, "On my way".into()));
        let before = position(&app, false);
        let send = app.update(Msg::Send(0));
        let mut pending = position(&app, false);
        assert!((pending - before).abs() <= 1., "{before} -> {pending}");
        if delayed {
            // A slow send can settle before the server acknowledges it.
            pending = position(&app, true);
        }
        run(&mut app, send).await;
        let confirmed = position(&app, false);
        assert!(
            (confirmed - pending).abs() <= 1.,
            "{pending} -> {confirmed}"
        );
        assert!(position(&app, true) < before);
    }
}

#[tokio::test]
async fn image_and_like_are_persisted_by_the_active_service() {
    let mut app = local().await;
    let photo = app.chats[0]
        .entries
        .iter()
        .find_map(|e| e.media.clone())
        .unwrap();
    let _ = app.update(Msg::Attach(app.epoch, 0, vec![Ok(photo)]));
    let older = app.update(Msg::Older(app.epoch, 0));
    run(&mut app, older).await;
    let n = app.chats[0].entries.len();
    for msg in [
        Msg::React(0, app.chats[0].entries[0].id.clone(), Icon::default()),
        Msg::Send(0),
        Msg::Send(0),
        Msg::Refresh(0),
    ] {
        let task = app.update(msg);
        run(&mut app, task).await;
    }
    assert!(app.chats[0].entries[0].reactions[0].mine);
    assert!(app.chats[0].attachments.is_empty());
    assert!(app.chats[0].entries.back().unwrap().media.is_some());
    assert_eq!(app.chats[0].entries.len(), n + 1);
}

#[tokio::test]
async fn picker_replaces_then_removes_my_reaction_without_changing_other_votes() {
    let mut app = local().await;
    let i = app.chats[0]
        .entries
        .iter()
        .position(|e| !e.reactions.is_empty())
        .unwrap();
    let id = app.chats[0].entries[i].id.clone();
    let picker = app.update(Msg::Picker(app.main, Some(id.clone())));
    run(&mut app, picker).await;
    assert_eq!(app.packs[0].labels.len(), 2);
    for count in [3, 2] {
        let task = app.update(Msg::React(0, id.clone(), Icon::Power(0, 0)));
        run(&mut app, task).await;
        let r = &app.chats[0].entries[i].reactions;
        assert_eq!(r.len(), count);
        assert_eq!(r[0].count, 2);
        assert_eq!(r[1].count, 2);
        assert_eq!(r.iter().filter(|r| r.mine).count(), count - 2);
    }
}
#[tokio::test]
async fn draft_entered_while_sending_is_kept() {
    let mut app = local().await;
    let _ = app.update(Msg::Insert(0, Icon::Power(0, 1)));
    let task = app.update(Msg::Send(0));
    let _ = app.update(Msg::Draft(0, "next".into()));
    run(&mut app, task).await;
    assert_eq!(app.chats[0].draft, "next");
    assert_eq!(app.chats[0].entries.back().unwrap().body, ":gm_0_1:");
}

#[tokio::test]
async fn selecting_a_real_member_tracks_edits_and_protects_against_stale_mentions() {
    let mut app = local().await;
    let t = app.update(Msg::Draft(0, "Hi @ma".into()));
    run(&mut app, t).await;
    let maya = app.chats[0].candidates()[0].clone();
    assert_eq!(maya.name, "Maya Chen");
    let _ = app.update(Msg::Mention(app.main, 0, maya));
    assert_eq!(app.chats[0].draft, "Hi @Maya Chen ");
    app.chats[0].caret.set(Some((0, 0)));
    let _ = app.update(Msg::Insert(0, Icon::Power(0, 0)));
    let c = &app.chats[0];
    assert_eq!(&c.draft[c.mentions[0].range.clone()], "@Maya Chen");
    let _ = app.update(Msg::Draft(0, ":gm_0_0:Hi @Max Chen ".into()));
    assert!(app.chats[0].mentions.is_empty());
}

#[tokio::test]
async fn repeated_powerups_insert_at_caret_without_closing_search() {
    let mut app = local().await;
    let id = app.main;
    let _ = app.update(Msg::Draft(0, "ab".into()));
    app.chats[0].caret.set(Some((1, 1)));
    let open = app.update(Msg::Picker(id, None));
    run(&mut app, open).await;
    let _ = app.update(Msg::EmojiSearch("ridge".into()));
    for i in 0..2 {
        let _ = app.update(Msg::Insert(0, Icon::Power(0, i)));
    }
    assert_eq!(app.chats[0].draft, "a:gm_0_0::gm_0_1:b");
    assert_eq!(app.fx.picker_search, "ridge");
    assert!(app.picker.is_some());
    let _ = app.update(Msg::Dismiss);
    assert!(app.picker.is_none());
}

#[tokio::test]
async fn joined_rows_expand_and_deletion_notices_target_the_original() {
    use chat_service::{Live, MessageKind as K};
    let mut app = local().await;
    for n in 0..10 {
        let mut incoming = event(&app, 0, &format!("join{n}"));
        if let Msg::Live(_, Live::Message(_, m)) = &mut incoming {
            m.kind = K::Joined;
            m.body = format!("Person {n} joined");
        }
        dispatch(&mut app, incoming).await;
    }
    let c = &app.chats[0];
    assert_eq!(c.entries[c.entries.len() - 10].span, 10);
    assert_eq!(c.entries.back().unwrap().span, 0);
    dispatch(&mut app, Msg::Expand(0, "join0".into())).await;
    let c = &app.chats[0];
    assert!(c.entries[c.entries.len() - 10].expanded);
    let before = c.entries.len();
    let mut notice = event(&app, 0, "deleted-entry");
    let target = c.entries[0].id.clone();
    if let Msg::Live(_, Live::Message(_, m)) = &mut notice {
        m.kind = K::Deletion(target.clone())
    }
    dispatch(&mut app, notice).await;
    assert_eq!(app.chats[0].entries.len(), before);
    assert_eq!(app.chats[0].entries[0].kind, K::Deleted);
    assert_eq!(app.chats[0].entries[0].id, target);
}
#[tokio::test]
async fn replies_preserve_powerups_and_sends_jump_even_when_away() {
    let mut app = local().await;
    let id = app.main;
    let raw = "Look :gm_0_1:";
    dispatch(&mut app, Msg::Draft(0, raw.into())).await;
    dispatch(&mut app, Msg::Scrolled(id, 0, true, false)).await;
    dispatch(&mut app, Msg::Send(0)).await;
    assert_eq!(app.fx.jumps[&id].1, None);
    let mut reply = app.chats[0].entries.back().unwrap().clone();
    assert_eq!(reply.as_reply().text, raw);
    reply.media = Some(Media::Illustration(app.chats[0].avatar.unwrap()));
    assert!(reply.as_reply().attachment);
    for (w, wide) in [(1199., false), (1200., true)] {
        dispatch(&mut app, Msg::Desk(Command::Size(id, w))).await;
        assert_eq!(app.desktop.wide, wide);
    }
}

#[tokio::test]
async fn pending_message_independent_progress_and_retry_draft() {
    let mut app = local().await;
    let before = app.chats[0].entries.len();
    let image = Media::Illustration(app.chats[0].avatar.unwrap());
    app.chats[0].attachments = vec![image; 2];
    app.chats[0].draft = "Notes".into();
    let _inflight = app.update(Msg::Send(0));
    let p = app.chats[0].pending.as_ref().unwrap();
    assert_eq!(p.entry.body, "Notes");
    assert_eq!(app.chats[0].entries.len(), before);
    assert_eq!(p.entry.extra_images.len(), 1);
    p.progress.transferred(0, 100, 100);
    assert_eq!(p.progress.percent(0), 99);
    p.progress.finish(0);
    p.progress.transferred(1, 1, 4);
    assert_eq!((p.progress.percent(0), p.progress.percent(1)), (100, 25));
    let _ = app.update(Msg::Draft(0, "Next".into()));
    let _ = app.update(Msg::Written(app.epoch, 0, Err("offline".into())));
    let c = &app.chats[0];
    assert!(!c.writing && c.pending.is_none());
    assert_eq!(c.draft, "Next");
    assert!(c.attachments.is_empty());
    let failed = &c.failure.as_ref().unwrap().draft;
    assert_eq!(failed.body, "Notes");
    assert_eq!(failed.images.len(), 2);
    assert_eq!(c.entries.len(), before);
}
#[tokio::test]
async fn push_confirmation_beats_http_without_duplicate_or_restored_draft() {
    let mut app = local().await;
    let start = app.chats[0].entries.len();
    let draft = Draft {
        body: "Hello".into(),
        ..Default::default()
    };
    app.chats[0].draft = draft.body.clone();
    let _http = app.update(Msg::Send(0));
    app.chats[0]
        .pending
        .as_ref()
        .unwrap()
        .progress
        .set_guid("abc".into());
    let mut echo = app
        .active
        .service
        .send(&app.chats[0].id, draft)
        .await
        .unwrap();
    echo.source_guid = Some("abc".into());
    let _ = app.arrival(0, echo);
    assert!(app.chats[0].pending.is_none());
    let _ = app.update(Msg::Written(app.epoch, 0, Err("timeout".into())));
    assert!(app.chats[0].draft.is_empty());
    assert_eq!(app.chats[0].entries.len(), start + 1);
}

mod locations;
