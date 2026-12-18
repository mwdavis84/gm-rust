use super::*;
use iced::futures::StreamExt;
use std::sync::Arc;

#[tokio::test]
async fn visible_activity_expires_and_releases_last_popout() {
    let mut app = local().await;
    let group = app.chats[0].id.clone();
    let now = std::time::Instant::now();
    app.incoming_activity(
        group.clone(),
        "fixture".into(),
        now + std::time::Duration::from_secs(5),
    );
    assert!(app.chats[0].activity_label().contains("typing"));
    app.expire(now + std::time::Duration::from_secs(5));
    assert_eq!(app.chats[0].activity_label(), app.chats[0].subtitle);
    let _ = app.update(Msg::Pop);
    let win = *app.windows.keys().next().unwrap();
    assert_eq!(app.visible_activity(), vec![(group.clone(), false)]);
    let _ = app.update(Msg::Desk(Command::Back));
    assert_eq!(app.visible_activity(), vec![(group, false)]);
    let _ = app.update(Msg::Closed(win));
    assert!(app.visible_activity().is_empty());
}
#[tokio::test]
async fn only_explicit_latest_incoming_receipt() {
    use presence::Action;
    let mut app = local().await;
    dispatch(&mut app, Msg::Select(1)).await;
    let epoch = app.epoch;
    let mid = app.chats[1].receipt_target().unwrap().id.clone();
    dispatch(&mut app, Msg::Desk(Command::MarkAll)).await;
    let send = |m| Msg::Presence(epoch, 1, Action::Send(m));
    dispatch(&mut app, send("stale".into())).await;
    assert!(app.chats[1].presence.result.is_none());
    let own = app.chats[1]
        .entries
        .iter()
        .rev()
        .find(|e| e.mine)
        .unwrap()
        .id
        .clone();
    let id = app.chats[1].id.clone();
    app.seen(id.clone(), own.clone());
    assert!(app.chats[1].presence.seen.is_none());
    dispatch(&mut app, Msg::Presence(epoch, 1, Action::Display(true))).await;
    app.seen(id, own);
    assert!(app.chats[1].activity_label().starts_with("Seen"));
    dispatch(&mut app, send(mid.clone())).await;
    assert_eq!(app.chats[1].presence.result, Some((mid, "Receipt shared")));
}

#[tokio::test]
async fn main_and_popout_windows_use_crabme_branding() {
    let mut app = local().await;
    assert_eq!(app.title(app.main), "CrabMe");
    let _ = app.update(Msg::Pop);
    let (&popout, &i) = app.windows.iter().next().unwrap();
    assert_eq!(
        app.title(popout),
        format!("{}  ·  CrabMe", app.chats[i].name)
    );
    for main in [true, false] {
        let (pixels, size) = settings(main).icon.unwrap().into_raw();
        assert_eq!(size.width, size.height);
        assert!(pixels.as_chunks::<4>().0.iter().any(|rgba| rgba[3] == 255));
    }
}

#[test]
fn sidebar_bounds_work_independently_of_conversation_count() {
    let mut sidebar = Sidebar {
        offset: 0.,
        height: 8. * ROW_HEIGHT,
    };
    let _ = sidebar.reveal(9999);
    assert_eq!(sidebar.offset, 9992. * ROW_HEIGHT);
    let _ = sidebar.reveal(0);
    assert_eq!(sidebar.offset, 0.);
}

#[cfg(windows)]
#[tokio::test]
async fn closing_a_loading_video_discards_late_results() {
    let mut app = local().await;
    let id = app.main;
    let clip = Media::Clip(
        chat_service::Bytes::from_static(b"\0\0\0\x18ftypmp42"),
        None,
    );
    let pending = app.update(Msg::View(viewer::Action::Play(id, 0, clip)));
    assert!(app.layers.playing(id));
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(!app.layers.playing(id));
    run(&mut app, pending).await;
    assert!(!app.layers.playing(id));
}

#[tokio::test]
async fn filtering_keeps_message_cache_and_resets_the_scroll_position() {
    let mut app = local().await;
    let before = app.chats[0].revision;
    let _ = app.update(Msg::SidebarScrolled(200., 300.));
    let _ = app.update(Msg::Search("MaYa".into()));
    assert_eq!(app.filtered(), vec![4]);
    assert_eq!(app.sidebar.offset, 0.);
    assert_eq!(app.chats[0].revision, before);
    let task = app.update(Msg::React(
        0,
        app.chats[0].entries[0].id.clone(),
        Icon::default(),
    ));
    run(&mut app, task).await;
    assert!(app.chats[0].revision > before);
}

async fn run(app: &mut App, task: Task<Msg>) {
    let mut tasks = vec![task];
    while let Some(task) = tasks.pop() {
        if let Some(mut stream) = iced_runtime::task::into_stream(task) {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(msg) = action {
                    tasks.push(app.update(msg));
                }
            }
        }
    }
}
pub(super) async fn local() -> App {
    let account = Account::open(Arc::new(local_service::LocalService::default()))
        .await
        .unwrap();
    let list = account.service.conversations().await.unwrap();
    let (mut app, task) = App::boot(account, list, None);
    run(&mut app, task).await;
    let select = app.update(Msg::Select(0));
    run(&mut app, select).await;
    app
}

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

#[tokio::test]
async fn empty_start_requires_consent_and_returns_to_welcome() {
    let account = Account::open(Arc::new(local_service::SignedOut))
        .await
        .unwrap();
    let list = account.service.conversations().await.unwrap();
    assert!(list.is_empty());
    let (mut app, task) = App::boot(
        account,
        list,
        Some(|| Box::pin(async { Ok(Arc::new(AnotherService) as Service) })),
    );
    run(&mut app, task).await;
    assert!(app.welcome);
    let _ = app.view(app.main);
    for policy in [Policy::Privacy, Policy::Terms] {
        dispatch(&mut app, Msg::Legal(Some(policy))).await;
        let _ = app.view(app.main);
        dispatch(&mut app, Msg::Legal(None)).await;
    }
    dispatch(&mut app, Msg::Login).await;
    assert!(app.welcome && app.previous.is_none());
    dispatch(&mut app, Msg::Agree(true)).await;
    dispatch(&mut app, Msg::Login).await;
    assert!(!app.welcome && app.previous.is_some());
    let main = app.main;
    dispatch(&mut app, Msg::ConfirmLogout(true)).await;
    assert!(!app.welcome);
    dispatch(&mut app, Msg::Logout).await;
    assert!(app.confirm_logout && app.previous.is_some());
    dispatch(&mut app, Msg::Escape(main)).await;
    assert!(!app.confirm_logout && !app.welcome);
    dispatch(&mut app, Msg::Logout).await;
    dispatch(&mut app, Msg::ConfirmLogout(false)).await;
    assert!(!app.confirm_logout && app.previous.is_some());
    dispatch(&mut app, Msg::Logout).await;
    dispatch(&mut app, Msg::ConfirmLogout(true)).await;
    assert!(app.welcome && !app.agreed && app.chats.is_empty());
    let _ = app.view(app.main);
}

static SIGNED_OUT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

async fn reopened(reopen: Reopen) -> App {
    let account = Account::open(Arc::new(local_service::SignedOut))
        .await
        .unwrap();
    let (mut app, task) = App::boot_with(
        account,
        vec![],
        Some(|| Box::pin(async { Ok(Arc::new(AnotherService) as Service) })),
        Some(reopen),
    );
    assert!(app.welcome && app.busy);
    run(&mut app, task).await;
    app
}

#[tokio::test]
async fn remembered_sign_in_opens_chats_and_sign_out_forgets_it() {
    let mut app =
        reopened(|| Box::pin(async { chat_service::Resume::Ready(Arc::new(AnotherService)) }))
            .await;
    assert!(!app.welcome && !app.busy && app.previous.is_some());
    assert_eq!(app.active.me.id, "abc");
    let before = SIGNED_OUT.load(std::sync::atomic::Ordering::SeqCst);
    dispatch(&mut app, Msg::Logout).await;
    dispatch(&mut app, Msg::ConfirmLogout(true)).await;
    assert!(app.welcome);
    assert!(SIGNED_OUT.load(std::sync::atomic::Ordering::SeqCst) > before);
}

#[tokio::test]
async fn service_ending_the_session_signs_out() {
    let mut app =
        reopened(|| Box::pin(async { chat_service::Resume::Ready(Arc::new(AnotherService)) }))
            .await;
    let epoch = app.epoch;
    // A report from an account that is no longer open is ignored.
    dispatch(
        &mut app,
        Msg::Live(epoch + 1, chat_service::Live::SignedOut),
    )
    .await;
    assert!(!app.welcome && app.previous.is_some());
    let before = SIGNED_OUT.load(std::sync::atomic::Ordering::SeqCst);
    dispatch(&mut app, Msg::Live(epoch, chat_service::Live::SignedOut)).await;
    assert!(app.welcome && app.previous.is_none() && !app.confirm_logout);
    assert!(app.status.contains("Sign in again"));
    assert!(SIGNED_OUT.load(std::sync::atomic::Ordering::SeqCst) > before);
}

#[tokio::test]
async fn missing_or_unreachable_sign_in_stays_on_welcome() {
    let app = reopened(|| Box::pin(async { chat_service::Resume::SignedOut })).await;
    assert!(app.welcome && !app.busy && app.status.is_empty());
    let mut app =
        reopened(|| Box::pin(async { chat_service::Resume::Offline("down".into()) })).await;
    assert!(app.welcome && !app.busy && app.status.contains("try again"));
    // Sign in retries through the normal path once terms are accepted.
    dispatch(&mut app, Msg::Agree(true)).await;
    dispatch(&mut app, Msg::Login).await;
    assert!(!app.welcome && app.previous.is_some());
}

struct AnotherService;

#[async_trait::async_trait]
impl chat_service::ChatService for AnotherService {
    async fn sign_out(&self) {
        SIGNED_OUT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    async fn profile(&self) -> Result<User, String> {
        Ok(User {
            id: "abc".into(),
            name: "Test user".into(),
            photo: None,
        })
    }
    async fn conversations(&self) -> Result<Vec<Conversation>, String> {
        Ok(vec![Conversation {
            peer: None,
            id: "not-a-number".into(),
            name: "Test room".into(),
            kind: Kind::Direct,
            latest: None,
            avatar: None,
            photo: None,
            default_reaction: Icon::default(),
            unread: 2,
        }])
    }
    async fn history(&self, id: &str) -> Result<Vec<Message>, String> {
        assert_eq!(id, "not-a-number");
        Ok(vec![Message {
            source_guid: None,
            other_attachment: false,
            kind: Default::default(),
            reply: None,
            links: vec![],
            id: "a".into(),
            author: self.profile().await?,
            body: "Sent by Test user".into(),
            media: None,
            reactions: vec![],
            mentions: vec![],
            extra_images: vec![],
            timestamp: 1,
        }])
    }
}

#[tokio::test]
async fn swap_services_and_drop_late_responses() {
    let mut app = local().await;
    let _ = app.update(Msg::Draft(0, "local draft".into()));
    app.connect = Some(|| Box::pin(async { Ok(Arc::new(AnotherService) as Service) }));
    app.welcome = true;
    let _ = app.update(Msg::Login);
    assert!(!app.busy);
    let _ = app.update(Msg::Agree(true));
    let login = app.update(Msg::Login);
    run(&mut app, login).await;

    assert_eq!(app.active.me.id, "abc");
    assert!(!app.desktop.open);
    let select = app.update(Msg::Select(0));
    run(&mut app, select).await;
    assert_eq!(app.chats[0].entries[0].body, "Sent by Test user");
    assert!(app.chats[0].entries[0].mine);
    let _ = app.update(Msg::Draft(0, "blocked".into()));
    assert!(app.chats[0].draft.is_empty());
    let old = app.epoch;
    dispatch(&mut app, Msg::Logout).await;
    let logout = app.update(Msg::ConfirmLogout(true));
    run(&mut app, logout).await;
    let _ = app.update(Msg::History(old, 0, Err("stale".into())));
    assert!(app.chats[0].notice.is_empty());
    assert!(app.welcome);
    assert_eq!(app.chats[0].draft, "local draft");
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
async fn search_selects_first_match_and_cycles_in_both_directions() {
    let mut app = local().await;
    let _ = app.update(Msg::Search("  fAMiLy ".into()));
    assert_eq!(app.filtered(), vec![2]);
    let _ = app.update(Msg::First);
    assert_eq!(app.current, 2);
    assert!(app.search.is_empty());
    let _ = app.update(Msg::Next(true));
    assert_eq!(app.current, 1);
    assert_eq!(app.chats[1].unread, 2);
    let _ = app.update(Msg::Next(false));
    assert_eq!(app.current, 2);
    let _ = app.update(Msg::Search("no such chat".into()));
    let _ = app.update(Msg::Next(false));
    assert_eq!(app.current, 2);
}

#[tokio::test]
async fn popouts_share_drafts_and_keep_their_conversation() {
    let mut app = local().await;
    let _ = app.update(Msg::Pop);
    let _ = app.update(Msg::Pop);
    assert_eq!(app.windows.len(), 1);
    let popped = *app.windows.keys().next().unwrap();
    let _ = app.update(Msg::Draft(0, "see you there".into()));
    let _ = app.update(Msg::Select(1));
    assert_eq!(app.index(popped), 0);
    let send = app.update(Msg::Send(app.index(popped)));
    run(&mut app, send).await;
    assert_eq!(app.chats[0].entries.back().unwrap().body, "see you there");
    assert!(app.chats[0].draft.is_empty());
    let _ = app.update(Msg::Closed(popped));
    assert!(app.windows.is_empty());
}
#[cfg(windows)]
#[tokio::test]
async fn trim_handles_constrain_scrubbing_and_can_restore_the_original() {
    use super::uploads::{Grip, Op};
    use crate::prepare::Review;
    let mut app = local().await;
    app.layers.editing = Some((app.main, 0));
    app.layers.player = Some(crate::player::Player::new(app.main, 1));
    app.chats[0]
        .reviews
        .push_back(Review::Movie(crate::trim::Cut {
            path: Arc::new(tempfile::NamedTempFile::new().unwrap().into_temp_path()),
            size: 1234,
            duration: 6000,
            width: 1280,
            height: 720,
            start: 0,
            end: 6000,
            compress: false,
        }));
    for (part, time, start, end, position) in [
        (Grip::Start, 1000, 1000, 6000, 1000),
        (Grip::End, 3500, 1000, 3500, 3500),
        (Grip::Playhead, 5000, 1000, 3500, 3500),
        (Grip::Playhead, 0, 1000, 3500, 1000),
        (Grip::Start, 5000, 3499, 3500, 3499),
        (Grip::End, 0, 3499, 3500, 3500),
        (Grip::Start, 0, 0, 3500, 0),
        (Grip::End, 6000, 0, 6000, 6000),
    ] {
        let _ = app.update(Msg::Review(Op::Scrub(part, time)));
        let Review::Movie(cut) = &app.chats[0].reviews[0] else {
            unreachable!()
        };
        assert_eq!((cut.start, cut.end), (start, end));
        assert_eq!(cut.changed(), (start, end) != (0, 6000));
        let player = app.layers.player.as_ref().unwrap();
        assert_eq!(player.state.lock().unwrap().elapsed, position);
    }
}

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
async fn gallery_files_reload_filter_download_and_jump_to_older_source() {
    use viewer::Action;
    let mut app = local().await;
    let id = app.main;
    for i in [0, 1] {
        dispatch(&mut app, Msg::Select(i)).await;
        let key = app.chats[i].id.clone();
        app.chats[i].gallery.refresh();
        dispatch(&mut app, Msg::View(Action::Gallery(id))).await;
        dispatch(&mut app, Msg::View(Action::Files(id, Some("ROUTE".into())))).await;
        let _ = app.view(id);
        let gallery = &app.chats[i].gallery;
        assert!(!gallery.items.is_empty());
        let files = gallery.matching_files(&app.layers.file_filters[&id]);
        assert_eq!(files.len(), 1);
        let Media::File {
            source: chat_service::FileSource::Remote(file),
            size,
            name,
        } = &files[0].image
        else {
            panic!()
        };
        let bytes = app.active.service.download_file(&key, file).await.unwrap();
        assert_eq!(bytes.len() as u64, *size);
        assert_eq!(
            suggested_document_name(name.clone()),
            "Blue Ridge route.txt"
        );
        assert!(
            app.active
                .service
                .download_file(&key, "expired")
                .await
                .is_err()
        );
        assert_eq!(gallery.files.len(), 3);
        let mid = files[0].message.as_ref().unwrap().id.clone();
        let epoch = app.epoch;
        dispatch(
            &mut app,
            Msg::FileSaved(epoch, i, Err("File unavailable".into())),
        )
        .await;
        assert!(app.chats[i].gallery.save_error.is_some());
        dispatch(&mut app, Msg::FileSaved(epoch, i, Ok(()))).await;
        assert!(app.chats[i].gallery.save_error.is_none());
        assert!(!app.chats[i].entries.iter().any(|e| e.id == mid));
        dispatch(&mut app, Msg::View(Action::Jump(id, mid.clone()))).await;
        assert!(!app.layers.file_filters.contains_key(&id));
        assert!(app.chats[i].entries.iter().any(|e| e.id == mid));
        assert_eq!(app.fx.jumps[&id].1.as_ref(), Some(&mid));
    }
    for name in ["../report.txt", "report.EXE", "..", "c:stream"] {
        assert_eq!(suggested_document_name(name.into()), "attachment.download");
    }
}

#[tokio::test]
async fn attachment_limit_remove_send_and_view_from_gallery() {
    let mut app = local().await;
    let id = app.main;
    let image = Media::Illustration(app.chats[0].avatar.unwrap());
    let _ = app.update(Msg::Attach(app.epoch, 0, vec![Ok(image); 11]));
    assert_eq!(app.chats[0].attachments.len(), 10);
    let _ = app.update(Msg::Remove(0, 4));
    let task = app.update(Msg::Send(0));
    run(&mut app, task).await;
    assert!(app.chats[0].attachments.is_empty());
    assert_eq!(app.chats[0].entries.back().unwrap().extra_images.len(), 8);
    let task = app.update(Msg::View(viewer::Action::Gallery(id)));
    run(&mut app, task).await;
    assert!(app.layers.galleries.contains(&id));
    let first = &app.chats[0].gallery;
    assert_eq!(first.items.len() + first.files.len(), 40);
    assert_eq!(first.files.len(), 3);
    for _ in 0..5 {
        let task = app.update(Msg::View(viewer::Action::More(app.epoch, 0)));
        run(&mut app, task).await;
    }
    let g = &app.chats[0].gallery;
    assert!(g.done);
    assert_eq!(g.items.len(), 122);
    let media = g.items[0].image.clone();
    let _ = app.update(Msg::View(viewer::Action::Show(id, media)));
    let _ = app.update(Msg::View(viewer::Action::Zoom(id, 1.25)));
    assert_eq!(app.layers.images[&id].scale, 1.25);
    let _ = app.update(Msg::Escape(id));
    assert!(app.layers.galleries.contains(&id));
    let _ = app.update(Msg::Escape(id));
    assert!(!app.layers.open(id));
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
fn event(app: &App, i: usize, id: &str) -> Msg {
    let message = Message {
        source_guid: None,
        other_attachment: false,
        kind: Default::default(),
        reply: None,
        id: id.into(),
        author: User {
            id: "other".into(),
            name: "Kai".into(),
            photo: None,
        },
        timestamp: Local::now().timestamp(),
        body: "A live message".into(),
        mentions: vec![],
        links: vec![],
        reactions: vec![],
        media: None,
        extra_images: vec![],
    };
    Msg::Live(
        app.epoch,
        chat_service::Live::Message(app.chats[i].id.clone(), Box::new(message)),
    )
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
async fn gallery_jump_uses_cancellable_history_navigation() {
    let mut app = local().await;
    let id = app.main;
    let open = app.update(Msg::View(viewer::Action::Gallery(id)));
    run(&mut app, open).await;
    let item = &app.chats[0].gallery.items[0];
    let entry = Entry::from_message(
        (**item.message.as_ref().unwrap()).clone(),
        &app.active.me.id,
    );
    let mid = entry.id.clone();
    let _ = app.update(Msg::View(viewer::Action::Post(
        id,
        item.image.clone(),
        Box::new(entry),
    )));
    let _ = app.update(Msg::View(viewer::Action::Toggle(id)));
    assert!(!app.layers.images[&id].caption);
    let _ = app.update(Msg::View(viewer::Action::Jump(id, "missing".into())));
    assert!(!app.layers.open(id));
    let _ = app.update(Msg::Escape(id));
    let _ = app.update(Msg::View(viewer::Action::Jump(id, mid.clone())));
    assert!(!app.layers.open(id));
    assert_eq!(app.fx.jumps[&id].1.as_ref(), Some(&mid));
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
async fn live_photo_updates_open_gallery_without_reloading_older_pages() {
    let mut app = local().await;
    let task = app.update(Msg::View(viewer::Action::Gallery(app.main)));
    run(&mut app, task).await;
    let before = app.chats[0].gallery.items.len();
    let mut incoming = event(&app, 0, "new-photo");
    if let Msg::Live(_, chat_service::Live::Message(_, m)) = &mut incoming {
        m.media = Some(Media::Illustration(app.chats[0].avatar.unwrap()));
    }
    let _ = app.update(incoming.clone());
    let _ = app.update(incoming);
    let g = &app.chats[0].gallery;
    assert_eq!(g.items.len(), before + 1);
    assert_eq!(g.items[0].message.as_ref().unwrap().id, "new-photo");
}
#[tokio::test]
async fn local_links_resolve_once_without_network() {
    let mut app = local().await;
    let key = "https://example.com/";
    let task = app.update(Msg::Preview(key.into()));
    run(&mut app, task).await;
    assert!(app.fx.previews[key].as_ref().unwrap().image.is_some());
    assert!(iced_runtime::task::into_stream(app.update(Msg::Preview(key.into()))).is_none());
}
async fn dispatch(app: &mut App, msg: Msg) {
    let t = app.update(msg);
    run(app, t).await;
}

use crate::notifications::{Notice, Notifier, Queue};
#[derive(Default)]
struct Sink {
    delivered: std::sync::Mutex<Vec<Notice>>,
    visible: std::sync::Mutex<Vec<String>>,
}
impl Notifier for Arc<Sink> {
    fn show(&mut self, n: Notice) -> Result<(), String> {
        self.visible.lock().unwrap().push(n.group.clone());
        self.delivered.lock().unwrap().push(n);
        Ok(())
    }
    fn clear(&mut self, groups: &[String]) -> Result<(), String> {
        self.visible.lock().unwrap().retain(|g| !groups.contains(g));
        Ok(())
    }
}

#[tokio::test]
async fn notifications_obey_the_focused_chat_and_deduplicate_live_events() {
    let mut app = local().await;
    let sink = Arc::new(Sink::default());
    app.desktop.notifier = Some(Queue::new(sink.clone()));
    let id = app.main;
    for msg in [
        event(&app, 0, "quiet"),
        Msg::Focused(id, false),
        event(&app, 0, "background"),
        Msg::Focused(id, true),
        event(&app, 1, "different"),
        event(&app, 1, "different"),
    ] {
        dispatch(&mut app, msg).await;
    }
    let pop = Id::unique();
    app.windows.insert(pop, 1);
    let m = event(&app, 1, "other window");
    dispatch(&mut app, m).await;
    let notices = sink.delivered.lock().unwrap();
    assert_eq!(notices.len(), 2);
    assert_eq!(notices[0].title, app.chats[0].name);
    assert!(notices[0].preview.contains("Kai: A live message"));
    assert_eq!(notices[1].title, app.chats[1].name);
    assert_eq!(*sink.visible.lock().unwrap(), [notices[1].group.clone()]);
}

#[tokio::test]
async fn notifications_clear_only_after_read_and_ignore_late_avatars() {
    let mut app = local().await;
    let sink = Arc::new(Sink::default());
    app.desktop.notifier = Some(Queue::new(sink.clone()));
    let id = app.main;
    for msg in [
        Msg::Scrolled(id, 0, true, false),
        Msg::Focused(id, false),
        event(&app, 0, "one"),
        event(&app, 0, "two"),
        event(&app, 1, "other"),
        Msg::Focused(id, true),
    ] {
        dispatch(&mut app, msg).await;
    }
    assert_eq!(sink.visible.lock().unwrap().len(), 3);
    dispatch(&mut app, Msg::Scrolled(id, 0, false, false)).await;
    let other = sink.delivered.lock().unwrap()[2].group.clone();
    assert_eq!(*sink.visible.lock().unwrap(), [other]);
    let late = app.update(event(&app, 1, "avatar loading"));
    dispatch(&mut app, Msg::Select(1)).await;
    assert!(!sink.visible.lock().unwrap().is_empty());
    dispatch(&mut app, Msg::Bottom(id)).await;
    dispatch(&mut app, Msg::Scrolled(id, 1, false, false)).await;
    dispatch(&mut app, Msg::Select(0)).await;
    assert!(sink.visible.lock().unwrap().is_empty());
    let next = event(&app, 1, "new unread");
    dispatch(&mut app, next).await;
    run(&mut app, late).await;
    assert_eq!(sink.visible.lock().unwrap().len(), 1);
    dispatch(&mut app, Msg::Desk(Command::MarkAll)).await;
    assert!(sink.visible.lock().unwrap().is_empty());
}

#[tokio::test]
async fn desktop_slide_only_runs_when_opening_or_closing_the_chat_area() {
    for width in [950., 1280.] {
        let mut app = local().await;
        let main = app.main;
        let _ = app.update(Msg::Desk(Command::Size(main, width)));
        let back = || Msg::Desk(Command::Back);
        let _ = app.update(back());
        assert!(!app.desktop.open);
        assert_eq!(app.desktop.transition.unwrap().1, 0.);
        let _ = app.view(main);
        app.desktop.transition.as_mut().unwrap().0 -= std::time::Duration::from_secs(1);
        assert_eq!(app.desktop.slide_offset(), -1.);
        let _ = app.update(Msg::Tick);
        assert!(app.desktop.transition.is_none());
        let _ = app.update(Msg::Select(0));
        assert_eq!(app.desktop.transition.unwrap().1, 1.);
        assert!(app.desktop.open);
        let _ = app.view(main);
        let _ = app.update(Msg::Select(1));
        assert_eq!(app.current, 1);
        assert_eq!(app.desktop.slide_offset(), 0.);
        assert!(app.desktop.transition.is_none());
        let _ = app.update(back());
        app.desktop.transition.as_mut().unwrap().0 -= std::time::Duration::from_millis(35);
        let before = app.desktop.slide_offset();
        let _ = app.update(Msg::Select(1));
        let from = app.desktop.transition.unwrap().1;
        assert!(before < 0. && from >= -before && from <= 1.);
    }
}

#[tokio::test]
async fn profile_shared_groups_and_narrow_dm_navigation() {
    let mut app = local().await;
    let id = app.main;
    let peer = app.chats[0]
        .members
        .as_ref()
        .unwrap()
        .iter()
        .find(|u| u.id != app.active.me.id)
        .unwrap()
        .clone();
    dispatch(&mut app, Msg::Desk(Command::Size(id, 599.))).await;
    dispatch(&mut app, Msg::Desk(Command::Profile(id, peer.clone()))).await;
    assert!(
        app.desktop.shared[&peer.id]
            .as_ref()
            .unwrap()
            .iter()
            .any(|g| g.id == app.chats[0].id)
    );
    dispatch(&mut app, Msg::Desk(Command::Dm(id, peer.clone()))).await;
    let i = app.current;
    assert_eq!(app.chats[i].peer.as_ref(), Some(&peer.id));
    assert!(!app.chats[i].group);
    dispatch(&mut app, Msg::Draft(i, "Test DM".into())).await;
    dispatch(&mut app, Msg::Send(i)).await;
    assert_eq!(app.filtered()[0], i);
    assert_eq!(app.chats[i].entries.back().unwrap().body, "Test DM");
    dispatch(&mut app, Msg::Desk(Command::Back)).await;
    assert!(!app.desktop.open && app.desktop.transition.is_some());
    dispatch(&mut app, Msg::Desk(Command::Size(id, 600.))).await;
    assert!(!app.desktop.narrow);
    dispatch(&mut app, Msg::Desk(Command::MarkAll)).await;
    assert!(app.chats.iter().all(|c| c.unread == 0));
}

#[tokio::test]
async fn quote_jump_and_delete_require_ownership_and_confirmation() {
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
#[tokio::test]
async fn roster_orders_roles_then_names_without_reordering_mentions() {
    use chat_service::Role::{Admin, Member, Owner};
    let mut app = local().await;
    let mut group = app.chats[0].details.clone().unwrap();
    let input = [
        (Member, "Zoe"),
        (Admin, "Sam"),
        (Owner, "Taylor"),
        (Member, "ben"),
        (Admin, "alex"),
    ];
    group.members.truncate(input.len());
    for (member, (role, name)) in group.members.iter_mut().zip(input) {
        member.role = role;
        member.user.name = name.into();
    }
    let msg = Msg::Members(app.epoch, 0, Ok(Box::new(group)));
    dispatch(&mut app, msg).await;
    let chat = &app.chats[0];
    let roster = &chat.details.as_ref().unwrap().members;
    assert_eq!(
        roster
            .iter()
            .map(|m| m.user.name.as_str())
            .collect::<Vec<_>>(),
        ["Taylor", "alex", "Sam", "ben", "Zoe"]
    );
    assert_eq!(chat.members.as_ref().unwrap()[0].name, "Zoe");
}

#[tokio::test]
async fn member_tabs_keep_the_panel_search_and_one_in_flight_request() {
    use manage::{Edit, Field, Page};
    let mut app = local().await;
    let main = app.main;
    dispatch(&mut app, Msg::Desk(Command::Members(main, 0))).await;
    let opened = app.desktop.panel.as_ref().unwrap().2;
    let generation = app.desktop.manage.generation;
    let go = |page| Msg::Manage(Edit::Go(page));
    dispatch(
        &mut app,
        Msg::Manage(Edit::Input(Field::Search, "Ri".into())),
    )
    .await;
    let pending = app.update(go(Page::Former));
    // Hold the first response while switching through all three tabs.
    for page in [Page::Banned, Page::People, Page::Former, Page::Banned] {
        dispatch(&mut app, go(page)).await;
        assert!(
            matches!(app.desktop.panel, Some((id, desktop::Panel::Members(0), t))
            if id == main && t == opened)
        );
        let f = &app.desktop.manage;
        assert!(f.page == page);
        assert_eq!(f.generation, generation);
        assert_eq!(f.query, "Ri");
        assert!(f.loading_former && f.former.is_none());
    }
    run(&mut app, pending).await;
    assert!(!app.desktop.manage.loading_former);
    assert!(app.desktop.manage.page == Page::Banned);
    let members = app.desktop.manage.former.as_ref().unwrap();
    assert!(
        members
            .iter()
            .any(|m| m.status == chat_service::Status::Banned)
    );
    assert!(
        members
            .iter()
            .any(|m| m.status == chat_service::Status::Left)
    );
    let _ = app.update(go(Page::Former));
    assert!(!app.desktop.manage.loading_former);
    assert!(app.desktop.manage.former.is_some());
}

#[tokio::test]
async fn reopening_members_rejects_old_responses_and_checks_permissions() {
    use manage::{Edit, Page};
    let mut app = local().await;
    let main = app.main;
    let open = || Msg::Desk(Command::Members(main, 0));
    let go = |page| Msg::Manage(Edit::Go(page));
    dispatch(&mut app, open()).await;
    let old = app.update(go(Page::Former));
    dispatch(&mut app, Msg::Desk(Command::Close)).await;
    dispatch(&mut app, open()).await;
    run(&mut app, old).await;
    assert!(app.desktop.manage.former.is_none());
    let pending = app.update(go(Page::Banned));
    let mut g = app.chats[0].details.clone().unwrap();
    g.members
        .iter_mut()
        .find(|m| m.user.id == app.active.me.id)
        .unwrap()
        .role = chat_service::Role::Member;
    let changed = Msg::Members(app.epoch, 0, Ok(Box::new(g)));
    dispatch(&mut app, changed).await;
    run(&mut app, pending).await;
    for page in [Page::Former, Page::Banned] {
        dispatch(&mut app, go(page)).await;
        assert!(app.desktop.manage.page == Page::People);
        assert!(app.desktop.manage.former.is_none());
    }
}

#[tokio::test]
async fn campus_save_survives_close_and_reports_denial() {
    use campus::{Op, msg};
    use chat_service::campus::Tab;
    let mut app = local().await;
    dispatch(&mut app, msg(Op::Browse(Tab::Profile))).await;
    dispatch(&mut app, msg(Op::Visibility("hidden".into()))).await;
    dispatch(&mut app, msg(Op::Review)).await;
    let _pending = app.update(msg(Op::Save));
    let epoch = app.epoch;
    let serial = app.desktop.campus_serial;
    dispatch(&mut app, Msg::Desk(Command::Close)).await;
    dispatch(&mut app, msg(Op::Browse(Tab::Profile))).await;
    assert!(app.desktop.panel.is_none() && app.desktop.campus_saving);
    dispatch(
        &mut app,
        msg(Op::Saved(epoch, serial, Err("Denied".into()))),
    )
    .await;
    assert!(!app.desktop.campus_saving && app.status.contains("Denied"));
}
#[tokio::test]
async fn campus_changes_are_explicit_and_validate_visibility() {
    use campus::{Op, msg};
    use chat_service::campus::{Query, Tab};
    let mut app = local().await;
    let query = Query {
        tab: Tab::Profile,
        ..Default::default()
    };
    let service = app.active.service.clone();
    dispatch(&mut app, msg(Op::Browse(Tab::Profile))).await;
    dispatch(&mut app, msg(Op::EditYear(String::new()))).await;
    dispatch(&mut app, msg(Op::Visibility("graduation_year".into()))).await;
    dispatch(&mut app, msg(Op::Review)).await;
    let Some((_, desktop::Panel::Campus(f), _)) = &app.desktop.panel else {
        panic!()
    };
    assert!(!f.confirm && !f.message.is_empty());
    dispatch(&mut app, msg(Op::Visibility("hidden".into()))).await;
    dispatch(&mut app, msg(Op::Review)).await;
    dispatch(&mut app, msg(Op::Cancel)).await;
    dispatch(&mut app, msg(Op::Save)).await;
    assert_eq!(
        service
            .campus(query.clone())
            .await
            .unwrap()
            .unwrap()
            .profile
            .unwrap()
            .visibility,
        "major"
    );
    dispatch(&mut app, msg(Op::Visibility("hidden".into()))).await;
    dispatch(&mut app, msg(Op::Review)).await;
    dispatch(&mut app, msg(Op::Save)).await;
    assert_eq!(
        service
            .campus(query)
            .await
            .unwrap()
            .unwrap()
            .profile
            .unwrap()
            .visibility,
        "hidden"
    );
}
#[tokio::test]
async fn campus_filters_ignore_stale_pages_and_picks_only_stage_visible_students() {
    use campus::{Op, msg};
    use chat_service::campus::Tab;
    use desktop::Panel;
    let mut app = local().await;
    let main = app.main;
    let late = app.update(msg(Op::Browse(Tab::Groups)));
    dispatch(&mut app, msg(Op::Switch(Tab::Students))).await;
    run(&mut app, late).await;
    let Some((_, Panel::Campus(f), _)) = &app.desktop.panel else {
        panic!()
    };
    assert_eq!(f.page.as_ref().unwrap().students.len(), 4);
    dispatch(&mut app, msg(Op::Major("3702".into()))).await;
    dispatch(&mut app, msg(Op::Year("2027".into()))).await;
    dispatch(&mut app, msg(Op::Search)).await;
    let Some((_, Panel::Campus(f), _)) = &app.desktop.panel else {
        panic!()
    };
    assert!(f.page.as_ref().unwrap().students.is_empty());
    dispatch(
        &mut app,
        Msg::Manage(manage::Edit::Open(main, 0, manage::Page::Invite)),
    )
    .await;
    dispatch(&mut app, msg(Op::Invite)).await;
    let serial = app.desktop.campus_serial;
    let Some((_, Panel::Campus(f), _)) = &app.desktop.panel else {
        panic!()
    };
    let uid = f.page.as_ref().unwrap().students[0].user.id.clone();
    dispatch(&mut app, msg(Op::Name("no match".into()))).await;
    dispatch(&mut app, msg(Op::Pick(serial, uid.clone()))).await;
    assert!(app.desktop.manage.selected.is_empty());
    dispatch(&mut app, msg(Op::Name("avery".into()))).await;
    dispatch(&mut app, msg(Op::Pick(serial - 1, uid.clone()))).await;
    assert!(app.desktop.manage.selected.is_empty());
    dispatch(&mut app, msg(Op::Pick(serial, uid.clone()))).await;
    assert!(matches!(app.desktop.panel, Some((_, Panel::Members(0), _))));
    assert_eq!(app.desktop.manage.selected.len(), 1);
    assert!(app.desktop.manage.confirm.is_none());
    assert!(
        app.active
            .service
            .group_info(&app.chats[0].id)
            .await
            .unwrap()
            .find(&uid)
            .is_none()
    );
}
#[tokio::test]
async fn group_management_is_scoped_and_requires_explicit_confirmation() {
    use chat_service::{GroupChange as C, MemberAction as A, Status};
    use manage::{Edit as E, Page};
    let mut app = local().await;
    let main = app.main;
    let group = app.chats[0].id.clone();
    let open = || Msg::Manage(E::Open(main, 0, Page::Settings));
    let review = |change| Msg::Manage(E::Review(Box::new(change)));
    let approve = || Msg::Manage(E::Approve);
    dispatch(&mut app, open()).await;
    dispatch(&mut app, review(C::Delete)).await;
    assert!(app.desktop.manage.confirm.is_some());
    dispatch(&mut app, Msg::Escape(main)).await;
    dispatch(&mut app, approve()).await;
    assert!(app.active.service.group_info(&group).await.is_ok());
    dispatch(
        &mut app,
        review(C::Details {
            name: Some("Trail club".into()),
            topic: Some("Meet at six".into()),
            avatar: None,
        }),
    )
    .await;
    assert_ne!(app.chats[0].name, "Trail club");
    dispatch(&mut app, approve()).await;
    assert_eq!(app.chats[0].name, "Trail club");
    assert_eq!(app.chats[0].details.as_ref().unwrap().topic, "Meet at six");
    dispatch(&mut app, open()).await;
    dispatch(&mut app, Msg::Manage(E::Go(Page::Invite))).await;
    let users = app
        .desktop
        .manage
        .people
        .clone()
        .unwrap()
        .into_iter()
        .filter(|u| app.chats[0].details.as_ref().unwrap().find(&u.id).is_none())
        .take(2)
        .collect::<Vec<_>>();
    for u in &users {
        dispatch(&mut app, Msg::Manage(E::Toggle(u.clone()))).await
    }
    assert_eq!(app.desktop.manage.selected.len(), 2);
    dispatch(&mut app, review(C::Add(users.clone()))).await;
    dispatch(&mut app, approve()).await;
    let target = app.chats[0]
        .details
        .as_ref()
        .unwrap()
        .find(&users[0].id)
        .unwrap()
        .clone();
    dispatch(&mut app, open()).await;
    dispatch(&mut app, Msg::Manage(E::Go(Page::Former))).await;
    let former = app.desktop.manage.former.as_ref().unwrap()[0].clone();
    dispatch(&mut app, review(C::Member(A::Ban, former))).await;
    dispatch(&mut app, approve()).await;
    assert_eq!(
        app.active.service.former(&group).await.unwrap()[0].status,
        Status::Banned
    );
    dispatch(&mut app, open()).await;
    dispatch(&mut app, review(C::Member(A::Transfer, target))).await;
    dispatch(&mut app, approve()).await;
    assert!(
        !app.chats[0]
            .details
            .as_ref()
            .unwrap()
            .owner(&app.active.me.id)
    );
    dispatch(&mut app, open()).await;
    dispatch(&mut app, review(C::Delete)).await;
    assert!(app.desktop.manage.confirm.is_none());
    dispatch(&mut app, review(C::Leave)).await;
    dispatch(&mut app, approve()).await;
    assert!(!app.filtered().contains(&0) && !app.desktop.open);
    assert!(app.active.service.group_info(&group).await.is_err());
}
#[tokio::test]
async fn admission_refresh_failure_blocks_cached_changes() {
    use manage::{Edit as E, Page};
    let mut app = local().await;
    let main = app.main;
    let before = app.chats[0].details.as_ref().unwrap().admission.clone();
    let mut after = before.clone();
    after.searchable = Some(true);
    let review = || {
        Msg::Manage(E::Review(Box::new(chat_service::GroupChange::Admission {
            before: before.clone(),
            after: after.clone(),
        })))
    };
    let _pending = app.update(Msg::Manage(E::Open(main, 0, Page::Admission)));
    dispatch(&mut app, review()).await;
    assert!(app.desktop.manage.confirm.is_none());
    let epoch = app.epoch;
    dispatch(
        &mut app,
        Msg::Members(epoch, 0, Err("Access denied".into())),
    )
    .await;
    let _ = app.view(main);
    dispatch(&mut app, review()).await;
    assert!(app.desktop.manage.confirm.is_none());
    dispatch(&mut app, Msg::Manage(E::Go(Page::Admission))).await;
    dispatch(&mut app, review()).await;
    assert!(app.desktop.manage.confirm.is_some());
    let other = app
        .chats
        .iter()
        .find(|c| c.group && c.id != app.chats[0].id && c.id != app.chats[2].id)
        .unwrap();
    assert!(app.active.service.join_requests(&other.id).await.is_err());
}
#[tokio::test]
async fn admission_and_join_requests_recheck_memberships_and_refresh() {
    use chat_service::GroupChange as C;
    use manage::{Edit as E, Page};
    let mut app = local().await;
    let main = app.main;
    let key = app.chats[0].id.clone();
    let review = |change| Msg::Manage(E::Review(Box::new(change)));
    dispatch(&mut app, Msg::Manage(E::Open(main, 0, Page::Admission))).await;
    let before = app.chats[0].details.as_ref().unwrap().admission.clone();
    let mut after = before.clone();
    after.searchable = Some(true);
    dispatch(
        &mut app,
        Msg::Manage(E::Policy(before.clone(), after.clone())),
    )
    .await;
    let _ = app.view(main);
    dispatch(
        &mut app,
        review(C::Admission {
            before,
            after: after.clone(),
        }),
    )
    .await;
    assert!(app.desktop.manage.confirm.is_some());
    dispatch(&mut app, Msg::Manage(E::Approve)).await;
    assert_eq!(app.chats[0].details.as_ref().unwrap().admission, after);
    dispatch(&mut app, Msg::Manage(E::Go(Page::Requests))).await;
    let requests = app.desktop.manage.requests.clone();
    assert_eq!(requests.len(), 2);
    for r in &requests {
        dispatch(&mut app, Msg::Manage(E::Choose(r.clone()))).await;
    }
    assert_eq!(app.desktop.manage.chosen.len(), 2);
    let _ = app.view(main);
    dispatch(
        &mut app,
        review(C::Decide {
            requests: requests.clone(),
            approve: true,
        }),
    )
    .await;
    app.active
        .service
        .change_group(
            &key,
            C::Decide {
                requests: vec![requests[0].clone()],
                approve: false,
            },
        )
        .await
        .unwrap();
    dispatch(&mut app, Msg::Manage(E::Approve)).await;
    assert!(app.desktop.manage.error.contains("pending"));
    assert!(
        app.chats[0]
            .details
            .as_ref()
            .unwrap()
            .find(&requests[1].user.id)
            .is_none()
    );
    dispatch(&mut app, Msg::Manage(E::Go(Page::Requests))).await;
    assert_eq!(app.desktop.manage.requests, requests[1..]);
    dispatch(
        &mut app,
        review(C::Decide {
            requests: requests[1..].to_vec(),
            approve: true,
        }),
    )
    .await;
    dispatch(&mut app, Msg::Manage(E::Approve)).await;
    assert!(app.desktop.manage.requests.is_empty());
    let g = app.chats[0].details.as_ref().unwrap();
    assert!(g.find(&requests[0].user.id).is_none());
    assert!(g.find(&requests[1].user.id).is_some());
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
async fn compose_poll_vote_revote_and_confirm_end_in_local_mode() {
    use chat_service::{MessageKind, Phase, PlanData, Section::Polls};
    use planning::{Field, Op, Page, Toggle, msg};
    let mut app = local().await;
    let w = app.main;
    dispatch(&mut app, Msg::Desk(Command::Info(w, 0))).await;
    assert!(matches!(
        app.desktop.panel,
        Some((_, desktop::Panel::Info(0), _))
    ));
    dispatch(&mut app, Msg::Desk(Command::Close)).await;
    assert!(app.desktop.panel.is_none());
    dispatch(&mut app, msg(Op::Open(w, 0, Polls, Page::Form))).await;
    dispatch(&mut app, msg(Op::Submit)).await;
    assert!(!app.desktop.planner.error.is_empty());
    for (field, value) in [
        (Field::Title, "Lunch?"),
        (Field::Choice(0), "Pizza"),
        (Field::Choice(1), "Ramen"),
    ] {
        dispatch(&mut app, msg(Op::Input(field, value.into()))).await;
    }
    dispatch(&mut app, msg(Op::Toggle(Toggle::Public))).await;
    dispatch(&mut app, msg(Op::Toggle(Toggle::Multi))).await;
    dispatch(&mut app, msg(Op::Submit)).await;
    assert!(app.desktop.panel.is_none());
    let MessageKind::Plan(key) = app.chats[0].entries.back().unwrap().kind.clone() else {
        panic!("missing poll")
    };
    assert_eq!(key.0, Polls);
    for choice in ["1", "2", "1"] {
        dispatch(&mut app, msg(Op::Vote(0, key.clone(), choice.into()))).await;
    }
    dispatch(
        &mut app,
        msg(Op::Open(w, 0, Polls, Page::Detail(key.1.clone()))),
    )
    .await;
    let PlanData::Poll(q) = &app.chats[0].board.items[&key].data else {
        panic!()
    };
    assert_eq!(q.selected, ["2"]);
    assert_eq!(q.options[1].count, Some(1));
    assert!(q.options[1].voters.is_empty());
    dispatch(&mut app, msg(Op::Confirm(true))).await;
    dispatch(&mut app, Msg::Escape(w)).await;
    dispatch(&mut app, msg(Op::Submit)).await;
    assert_eq!(app.chats[0].board.items[&key].state, Phase::Active);
    dispatch(&mut app, msg(Op::Confirm(true))).await;
    dispatch(&mut app, msg(Op::Submit)).await;
    dispatch(&mut app, msg(Op::Open(w, 0, Polls, Page::List))).await;
    assert_eq!(app.chats[0].board.items[&key].state, Phase::Past);
    assert!(
        app.chats[0]
            .board
            .items
            .values()
            .any(|x| x.state == Phase::Cancelled)
    );
}

#[tokio::test]
async fn calendar_loaded_occurrences_and_local_reminders() {
    use calendar::{Filter, Op, entries, msg};
    use chat_service::{Phase, PlanKey, Section};
    let mut app = local().await;
    assert!(app.chats[2].board.items.is_empty());
    dispatch(&mut app, msg(Op::Open(true))).await;
    assert!(app.chats[2].board.pending.is_empty());
    app.chats[0].unread = 1;
    let _ = app.read(0);
    assert_eq!(app.chats[0].unread, 1);
    assert!(!app.quiet(0));
    dispatch(&mut app, msg(Op::Open(false))).await;
    assert!(app.quiet(0));
    app.preview_calendar();
    let key = PlanKey(Section::Calendar, "ride".into());
    let mut copy = app.chats[0].board.items[&key].clone();
    copy.key.1 = "duplicate".into();
    app.chats[0]
        .board
        .items
        .insert(copy.key.clone(), copy.clone());
    app.chats[1].board.items.insert(copy.key.clone(), copy);
    app.chats[1].archived = true;
    let rows = entries(&app.chats);
    let weekly: Vec<_> = rows
        .iter()
        .filter(|r| r.event.series.as_deref() == Some("weekly"))
        .collect();
    assert_eq!(weekly.len(), 3);
    assert_ne!(weekly[0].event.spec.zone, weekly[1].event.spec.zone);
    assert_eq!(weekly[2].item.state, Phase::Cancelled);
    let start = weekly[0].event.spec.start;
    let occurrence = weekly[0].occurrence();
    let cal = &mut app.desktop.calendar;
    cal.filter = Filter::Unanswered;
    assert!(cal.matches(weekly[0], &app.chats[0], "me", start - 1200));
    cal.search = "no match".into();
    assert!(!cal.matches(weekly[0], &app.chats[0], "me", start - 1200));
    dispatch(&mut app, msg(Op::Series(Some((0, "weekly".into()))))).await;
    let _ = app.view(app.main);
    dispatch(&mut app, msg(Op::Remind(0, occurrence.clone()))).await;
    for t in [start - 601, start - 600, start - 599] {
        app.desktop.calendar.tick(&app.chats, t);
    }
    assert_eq!(app.desktop.calendar.alerts.len(), 1);
    dispatch(&mut app, msg(Op::Remind(0, occurrence))).await;
    app.chats[0]
        .board
        .items
        .get_mut(&PlanKey(Section::Calendar, "duplicate".into()))
        .unwrap()
        .state = Phase::Cancelled;
    app.desktop.calendar.tick(&app.chats, start - 500);
    assert!(app.desktop.calendar.reminders.is_empty());
    assert_eq!(app.desktop.calendar.alerts.len(), 1);
    dispatch(&mut app, msg(Op::Visit(0, key, true))).await;
    let f = &app.desktop.planner.form;
    assert_eq!(f.title, "Sunset trail ride");
    assert!(f.editing.is_none() && f.spec.reminders.is_empty() && f.cadence.is_none());
    assert!(!app.desktop.calendar.open);
}

#[tokio::test]
async fn calendar_rsvp_uses_source_without_switching_chats() {
    use chat_service::{PlanData, Rsvp, Section::Calendar};
    use planning::{Field, Op, Page, msg};
    let mut app = local().await;
    let w = app.main;
    dispatch(&mut app, Msg::Select(2)).await;
    for op in [
        Op::Open(w, 2, Calendar, Page::Form),
        Op::Input(Field::Title, "Dinner".into()),
        Op::Submit,
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    let item = app.chats[2]
        .board
        .items
        .values()
        .find(|p| p.title == "Dinner")
        .unwrap()
        .clone();
    let key = item.key.clone();
    app.chats[0].board.items.insert(key.clone(), item.clone());
    dispatch(&mut app, Msg::Select(0)).await;
    dispatch(&mut app, calendar::msg(calendar::Op::Open(true))).await;
    dispatch(
        &mut app,
        msg(Op::Answer(2, key.clone(), Some(Rsvp::Maybe), false)),
    )
    .await;
    assert_eq!(app.current, 0);
    assert_eq!(app.chats[0].board.items[&key], item);
    let PlanData::Event(e) = &app.chats[2].board.items[&key].data else {
        panic!()
    };
    assert_eq!(e.answer(&app.active.me.id), Some(Rsvp::Maybe));
    dispatch(&mut app, calendar::msg(calendar::Op::Source(2))).await;
    assert_eq!(app.current, 2);
}

#[tokio::test]
async fn calendar_inline_rsvp_create_edit_cancel_and_reopen() {
    use chat_service::{MessageKind, Phase, PlanData, Rsvp, Section::Calendar};
    use planning::{Field, Op, Page, Toggle, msg};
    let mut app = local().await;
    let w = app.main;
    for op in [
        Op::Open(w, 0, Calendar, Page::Form),
        Op::Input(Field::Title, "Game night".into()),
        Op::Toggle(Toggle::AllDay),
        Op::Reminder(0, Some(900)),
        Op::Input(Field::Capacity, "10".into()),
        Op::Toggle(Toggle::Waitlist),
        Op::Submit,
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    assert!(app.desktop.panel.is_none(), "{}", app.desktop.planner.error);
    let MessageKind::Plan(key) = app.chats[0].entries.back().unwrap().kind.clone() else {
        panic!("missing event")
    };
    for a in [
        Some(Rsvp::Declined),
        None,
        Some(Rsvp::Going),
        Some(Rsvp::Maybe),
    ] {
        dispatch(&mut app, msg(Op::Answer(0, key.clone(), a, false))).await;
        let PlanData::Event(e) = &app.chats[0].board.items[&key].data else {
            panic!()
        };
        assert_eq!(e.answer(&app.active.me.id), a);
        assert!(e.spec.all_day && e.spec.waitlist);
        assert_eq!(e.spec.reminders, [900]);
        assert!(e.spec.end > e.spec.start);
    }
    for op in [
        Op::Open(w, 0, Calendar, Page::Detail(key.1.clone())),
        Op::Edit,
        Op::Input(Field::Title, "Games and tacos".into()),
        Op::Submit,
        Op::Confirm(true),
        Op::Submit,
        Op::Open(w, 0, Calendar, Page::List),
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    let v = &app.chats[0].board.items[&key];
    assert_eq!(v.title, "Games and tacos");
    assert_eq!(v.state, Phase::Cancelled);
    assert!(
        app.active
            .service
            .change_plan(
                &app.chats[0].id,
                Some(&key.1),
                chat_service::PlanChange::Respond(Some(Rsvp::Going), false)
            )
            .await
            .is_err()
    );
}
#[tokio::test]
async fn recurring_event_distinguishes_one_occurrence_from_the_series() {
    use chat_service::{Cadence, Phase, PlanData, Rsvp, Section::Calendar};
    use planning::{Field, Op, Page, Toggle, msg};
    let mut app = local().await;
    let w = app.main;
    for op in [
        Op::Open(w, 0, Calendar, Page::Form),
        Op::Input(Field::Title, "Weekly ride".into()),
        Op::Repeat(Some(Cadence::Weekly)),
        Op::Input(Field::Count, "3".into()),
        Op::Submit,
        Op::Open(w, 0, Calendar, Page::List),
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    let keys = app.chats[0]
        .board
        .items
        .values()
        .filter(|p| p.title == "Weekly ride")
        .map(|p| p.key.clone())
        .collect::<Vec<_>>();
    assert_eq!(keys.len(), 3);
    dispatch(
        &mut app,
        msg(Op::Answer(0, keys[0].clone(), Some(Rsvp::Maybe), false)),
    )
    .await;
    for (i, key) in keys.iter().enumerate() {
        let PlanData::Event(e) = &app.chats[0].board.items[key].data else {
            panic!()
        };
        assert_eq!(
            e.answer(&app.active.me.id),
            Some(if i == 0 { Rsvp::Maybe } else { Rsvp::Going })
        );
    }
    dispatch(
        &mut app,
        msg(Op::Answer(0, keys[1].clone(), Some(Rsvp::Declined), true)),
    )
    .await;
    for key in &keys {
        let PlanData::Event(e) = &app.chats[0].board.items[key].data else {
            panic!()
        };
        assert_eq!(e.answer(&app.active.me.id), Some(Rsvp::Declined));
    }
    for op in [
        Op::Open(w, 0, Calendar, Page::Detail(keys[1].1.clone())),
        Op::Toggle(Toggle::Series),
        Op::Confirm(true),
        Op::Submit,
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    for k in keys {
        assert_eq!(app.chats[0].board.items[&k].state, Phase::Cancelled);
    }
}
#[tokio::test]
async fn schedule_picker_back_and_reminders() {
    use planning::{Field, Op, Page, msg};
    let mut app = local().await;
    let w = app.main;
    dispatch(
        &mut app,
        msg(Op::Open(w, 0, chat_service::Section::Calendar, Page::Form)),
    )
    .await;
    let original = app.desktop.planner.form.start_day.clone();
    for op in [
        Op::Picker(Field::StartDay),
        Op::Month(true),
        Op::Dismiss,
        Op::Reminder(0, Some(900)),
        Op::Reminder(1, Some(900)),
        Op::Reminder(1, Some(3600)),
        Op::Reminder(0, None),
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    assert_eq!(app.desktop.planner.form.start_day, original);
    assert_eq!(app.desktop.planner.form.spec.reminders, [3600]);
    let day = chrono::NaiveDate::from_ymd_opt(2040, 2, 29).unwrap();
    for op in [
        Op::Picker(Field::StartDay),
        Op::Day(day),
        Op::Picker(Field::StartTime),
        Op::Time(Some(23), Some(45)),
        Op::AcceptTime,
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    let f = &app.desktop.planner.form;
    assert_eq!(crate::regional::REGION.parse_day(&f.start_day), Some(day));
    assert_eq!(
        crate::regional::REGION.parse_day(&f.end_day),
        day.succ_opt()
    );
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
    assert_eq!(c.draft, "Notes Next");
    assert_eq!(c.attachments.len(), 2);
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
#[tokio::test]
async fn compression_requires_approval_and_only_affects_the_correct_draft() {
    use crate::app::uploads::Op;
    use crate::prepare::{Prepared, photo};
    let mut app = local().await;
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(10001, 12)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let original = png.into_inner();
    let item = photo(original.clone()).unwrap();
    assert!(matches!(item, Prepared::Review(_)));
    let _ = app.update(Msg::Prepared(
        app.epoch,
        0,
        vec![Ok(item.clone()), Ok(item)],
    ));
    assert!(app.chats[0].attachments.is_empty());
    assert_eq!(app.layers.editing, Some((app.main, 0)));
    let _ = app.update(Msg::Escape(app.main));
    assert_eq!(app.chats[0].reviews.len(), 1);
    let work = app.update(Msg::Review(Op::Apply(true)));
    assert!(app.chats[0].rendering);
    let _ = app.update(Msg::Select(1));
    run(&mut app, work).await;
    assert!(app.chats[1].attachments.is_empty());
    let Media::Encoded(_, bytes) = &app.chats[0].attachments[0] else {
        panic!()
    };
    assert!(image::load_from_memory(bytes).unwrap().width() < 10001);
    assert!(bytes.len() <= chat_service::MAX_IMAGE_BYTES);
    assert_eq!(image::load_from_memory(&original).unwrap().width(), 10001);
}

#[test]
fn context_menu_key_and_shift_f10_open_the_message_menu() {
    use iced::event::Status::Ignored;
    let id = Id::unique();
    let none = keyboard::Modifiers::empty();
    let key = |k, m| shortcut(id, Key::Named(k), m, Ignored);
    assert!(matches!(key(Named::ContextMenu, none), Some(Msg::KeyMenu(w)) if w == id));
    assert!(matches!(
        key(Named::F10, keyboard::Modifiers::SHIFT),
        Some(Msg::KeyMenu(w)) if w == id
    ));
    assert!(key(Named::F10, none).is_none());
}

#[tokio::test]
async fn keyboard_menu_opens_at_the_focused_row_and_closes_on_reaction() {
    let mut app = local().await;
    let id = app.main;
    let e = app.chats[0]
        .entries
        .iter()
        .rev()
        .find(|e| e.can_reply())
        .unwrap();
    let (mid, text) = (e.id.clone(), e.menu_text());
    let at = iced::Point::new(58., 124.);
    let _ = app.update(Msg::MenuAt(id, "missing".into(), at));
    assert!(app.fx.menu.is_none());
    let _ = app.update(Msg::MenuAt(id, mid.clone(), at));
    assert_eq!(app.fx.menu, Some((id, at, mid.clone(), text)));
    // A second key press while the menu is open leaves it where it is.
    let _ = app.update(Msg::KeyMenu(id));
    assert!(app.fx.menu.as_ref().is_some_and(|m| m.1 == at));
    let _ = app.update(Msg::Escape(id));
    assert!(app.fx.menu.is_none());
    let _ = app.update(Msg::MenuAt(id, mid.clone(), at));
    let icon = app.chats[0].default_reaction.clone();
    let task = app.update(Msg::React(0, mid, icon));
    assert!(app.fx.menu.is_none());
    run(&mut app, task).await;
}
