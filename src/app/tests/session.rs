use super::*;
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

pub(super) async fn reopened(reopen: Reopen) -> App {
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

pub(super) struct AnotherService;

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
            edited: None,
            source_guid: None,
            place: None,
            other_attachment: false,
            kind: Default::default(),
            reply: None,
            links: vec![],
            voice_notes: vec![],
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
