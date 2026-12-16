use super::*;
use iced::futures::StreamExt;
use std::sync::Arc;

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
            photo: None,
        })
    }
    async fn conversations(&self) -> Result<Vec<Conversation>, String> {
        Ok(vec![Conversation {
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
    assert_eq!(app.chats[0].entries.back().unwrap().body, "see you there");
    assert!(app.chats[0].draft.is_empty());
    let _ = app.update(Msg::Closed(popped));
    assert!(app.windows.is_empty());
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
    assert_eq!(app.chats[0].gallery.items.len(), 40);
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
