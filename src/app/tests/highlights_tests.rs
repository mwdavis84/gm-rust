use super::session::{AnotherService, reopened};
use super::*;
#[tokio::test]
async fn highlight_mentions_follow_member_ids_after_emoji_and_keyboard_selection() {
    use highlights::{Op, msg};
    let mut app = local().await;
    let w = app.main;
    app.chats[0].members = Some(
        (0..6)
            .map(|n| User {
                id: format!("member-{n}"),
                name: "Alex".into(),
                photo: None,
            })
            .collect(),
    );
    dispatch(&mut app, Msg::Draft(0, "🎈 @al".into())).await;
    dispatch(&mut app, Msg::Suggest(w, true)).await;
    let _ = app.view(w);
    let selected = app.chats[0].completion(w, 0);
    dispatch(&mut app, selected).await;
    let c = &app.chats[0];
    assert!(c.name_collision(&c.members.as_ref().unwrap()[5]));
    let m = &c.mentions[0];
    assert_eq!(m.user_id, "member-5");
    assert_eq!(&c.draft[m.range.clone()], "@Alex");
    let open = msg(Op::Mention(w, 0, m.user_id.clone()));
    // The initial selection identifies the member before profile details arrive.
    let details = app.update(open);
    assert!(
        matches!(&app.desktop.panel,Some((_,desktop::Panel::Profile(u),_)) if u.id=="member-5")
    );
    run(&mut app, details).await;
}

#[tokio::test]
async fn activity_tracks_loaded_threads_reactions_deleted_bookmarks_and_jumps() {
    use highlights::{Feed::*, Op, msg};
    let mut app = local().await;
    let w = app.main;
    let _ = app.preview_highlights(0);
    let mentions = app.highlights(&Mentions, 0);
    assert_eq!(mentions.len(), 3);
    let mid = mentions[0].mid.to_string();
    let chat = mentions[0].chat.to_string();
    let root = mentions[0].entry.unwrap().root().to_owned();
    assert_eq!(app.highlights(&Replies, 0).len(), 3);
    let thread = Thread(0, root.clone());
    assert_eq!(app.highlights(&thread, 0).len(), 4);
    dispatch(&mut app, msg(Op::Toggle(chat.clone(), mid.clone()))).await;
    dispatch(&mut app, Msg::Select(2)).await;
    dispatch(&mut app, Msg::Pop).await;
    let pop = *app.windows.keys().next().unwrap();
    dispatch(&mut app, msg(Op::Jump(pop, 0, mid.clone()))).await;
    assert_eq!(app.current, 0);
    assert_eq!(app.fx.jumps[&w].1.as_ref(), Some(&mid));
    let post = app.chats[0]
        .entries
        .iter_mut()
        .find(|e| e.id == root)
        .unwrap();
    post.timestamp = Local::now().timestamp() - 2 * 86400;
    post.reactions = vec![Reaction {
        icon: Icon::default(),
        count: 12,
        mine: true,
        users: vec![],
    }];
    for feed in [Given, Received, Top] {
        assert!(app.highlights(&feed, 7).iter().any(|h| h.mid == root));
        assert!(!app.highlights(&feed, 1).iter().any(|h| h.mid == root));
    }
    assert_eq!(app.highlights(&Top, 7)[0].mid, root);
    app.chats[0].entries.retain(|e| e.id != root);
    assert!(app.highlights(&thread, 0)[0].entry.is_none());
    assert!(app.highlights(&Replies, 0).is_empty());
    app.chats[0].deleted(&mid);
    let saved = app.highlights(&Saved, 0);
    assert!(saved[0].deleted && saved[0].entry.is_none());
    assert_eq!(app.highlights(&Mentions, 0).len(), 2);
    dispatch(&mut app, msg(Op::Toggle(chat, mid))).await;
    assert!(app.highlights(&Saved, 0).is_empty());
}
#[tokio::test]
async fn bookmarks_store_only_ids_and_clear_on_signout() {
    use highlights::{Op, msg};
    let mut app =
        reopened(|| Box::pin(async { chat_service::Resume::Ready(Arc::new(AnotherService)) }))
            .await;
    dispatch(&mut app, Msg::Select(0)).await;
    let chat = app.chats[0].id.clone();
    dispatch(&mut app, msg(Op::Toggle(chat.clone(), "a".into()))).await;
    assert!(app.bookmarked(&chat, "a"));
    let json = serde_json::to_string(&app.layout().bookmarks).unwrap();
    assert!(!json.contains("Sent by"));
    dispatch(&mut app, Msg::Logout).await;
    dispatch(&mut app, Msg::ConfirmLogout(true)).await;
    assert!(app.organization.layout_mut("abc").bookmarks.is_empty());
    app.organization
        .layout_mut("abc")
        .bookmarks
        .push((chat, "a".into()));
    app.pending = Some(Account::open(Arc::new(AnotherService)).await.unwrap());
    let leave = app.leave();
    run(&mut app, leave).await;
    assert!(app.organization.layout_mut("abc").bookmarks.is_empty());
}

#[tokio::test]
async fn activity_thread_keeps_filters_and_limit_when_paging() {
    use highlights::{Feed, Filter, Op, msg};
    let mut app = local().await;
    let id = app.main;
    dispatch(&mut app, msg(Op::Show(id, Feed::Received, 7, 60))).await;
    dispatch(&mut app, msg(Op::Menu(Filter::Period))).await;
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(matches!(
        app.desktop.panel,
        Some((_, desktop::Panel::Highlights(_, 7, 60, None, _), _))
    ));
    for limit in [30, 60] {
        dispatch(
            &mut app,
            msg(Op::Show(id, Feed::Thread(0, "seed-0".into()), 0, limit)),
        )
        .await;
        assert!(matches!(
            &app.desktop.panel,
            Some((
                _,
                desktop::Panel::Highlights(
                    _,
                    _,
                    _,
                    _,
                    Some(highlights::Origin {
                        feed: Feed::Received,
                        days: 7,
                        limit: 60
                    })
                ),
                _
            ))
        ));
    }
}
