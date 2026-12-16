use super::*;
use iced::futures::StreamExt;
use std::sync::Arc;

#[test]
fn sidebar_bounds_work_independently_of_conversation_count() {
    let mut sidebar = Sidebar {
        offset: 0.,
        height: 8. * ROW_HEIGHT,
    };
    assert_eq!(sidebar.range(0), 0..0);
    assert_eq!(sidebar.range(8), 0..8);
    assert_eq!(sidebar.range(10_000), 0..13);
    let _ = sidebar.reveal(9999);
    assert_eq!(sidebar.range(10_000), 9987..10_000);
    let _ = sidebar.reveal(0);
    assert_eq!(sidebar.offset, 0.);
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
    let task = app.update(Msg::Like(0, 0));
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
async fn local() -> App {
    let account = Account::open(Arc::new(local_service::LocalService::default()))
        .await
        .unwrap();
    let list = account.service.conversations().await.unwrap();
    let (mut app, task) = App::boot(account, list, None);
    run(&mut app, task).await;
    app
}

struct AnotherService;

#[async_trait::async_trait]
impl chat_service::ChatService for AnotherService {
    async fn profile(&self) -> Result<User, String> {
        Ok(User {
            id: "abc".into(),
            name: "Test user".into(),
        })
    }
    async fn conversations(&self) -> Result<Vec<Conversation>, String> {
        Ok(vec![Conversation {
            id: "not-a-number".into(),
            name: "Test room".into(),
            kind: Kind::Direct,
            latest: None,
            avatar: None,
            unread: 2,
        }])
    }
    async fn history(&self, id: &str) -> Result<Vec<Message>, String> {
        assert_eq!(id, "not-a-number");
        Ok(vec![Message {
            id: "a".into(),
            author: self.profile().await?,
            body: "Sent by Test user".into(),
            media: None,
            liked: false,
            timestamp: 1,
        }])
    }
}

#[tokio::test]
async fn swap_services_and_drop_late_responses() {
    let mut app = local().await;
    let _ = app.update(Msg::Draft(0, "local draft".into()));
    app.connect = Some(|| Box::pin(async { Ok(Arc::new(AnotherService) as Service) }));
    let login = app.update(Msg::Login);
    run(&mut app, login).await;
    let switch = app.update(Msg::LoadGroups);
    run(&mut app, switch).await;
    assert_eq!(app.active.me.id, "abc");
    assert_eq!(app.chats[0].entries[0].body, "Sent by Test user");
    assert!(app.chats[0].entries[0].mine);
    let _ = app.update(Msg::Draft(0, "blocked".into()));
    assert!(app.chats[0].draft.is_empty());
    let old = app.epoch;
    let logout = app.update(Msg::Logout);
    run(&mut app, logout).await;
    let _ = app.update(Msg::History(old, 0, Err("stale".into())));
    assert!(app.chats[0].notice.is_empty());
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
    let _ = app.update(Msg::Attach(app.epoch, 0, Ok(Some(photo))));
    let n = app.chats[0].entries.len();
    for msg in [Msg::Like(0, 0), Msg::Send(0), Msg::Send(0), Msg::Refresh(0)] {
        let task = app.update(msg);
        run(&mut app, task).await;
    }
    assert!(app.chats[0].entries[0].liked);
    assert!(app.chats[0].attachment.is_none());
    assert!(app.chats[0].entries.last().unwrap().media.is_some());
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
    assert_eq!(app.chats[1].unread, 0);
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
    assert_eq!(app.chats[0].entries.last().unwrap().body, "see you there");
    assert!(app.chats[0].draft.is_empty());
    let _ = app.update(Msg::Closed(popped));
    assert!(app.windows.is_empty());
}
