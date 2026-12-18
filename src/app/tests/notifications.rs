use super::*;
use crate::notifications::{Notice, Notifier, Queue};
#[derive(Default)]
struct Sink {
    delivered: std::sync::Mutex<Vec<Notice>>,
    visible: std::sync::Mutex<Vec<String>>,
}
impl Notifier for Arc<Sink> {
    fn sign_out(&mut self) -> Result<(), String> {
        self.visible.lock().unwrap().clear();
        Ok(())
    }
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
async fn private_notifications_filter_mentions_and_revoke_pending_on_sign_out() {
    use alerts::{Edit, Mode, Preview};
    let mut app = local().await;
    let sink = Arc::new(Sink::default());
    app.desktop.notifier = Some(Queue::new(sink.clone()));
    for edit in [
        Edit::Open(None),
        Edit::Preview(Preview::Private),
        Edit::Sound(true),
        Edit::Mode(Mode::Direct),
        Edit::Apply,
    ] {
        dispatch(&mut app, Msg::Alerts(edit)).await;
    }
    let normal = event(&app, 1, "ordinary");
    dispatch(&mut app, normal).await;
    assert!(sink.delivered.lock().unwrap().is_empty());
    let mention = |app: &App, key: &str| {
        let mut msg = event(app, 1, key);
        if let Msg::Live(_, chat_service::Live::Message(_, m)) = &mut msg {
            m.mentions.push(Mention {
                user_id: app.active.me.id.clone(),
                range: 0..1,
            });
            m.author.photo = Some("fixture://private".into());
        }
        msg
    };
    let msg = mention(&app, "ping");
    dispatch(&mut app, msg).await;
    {
        let notices = sink.delivered.lock().unwrap();
        assert_eq!(notices.len(), 1);
        let n = &notices[0];
        assert_eq!(n.title, branding::NAME);
        assert_eq!(n.preview, "New message");
        assert!(n.silent && !n.show_avatar && n.photo.is_none());
    }
    let pending = app.update(mention(&app, "in flight"));
    app.previous = Some((app.active.clone(), vec![]));
    let cleanup = app.leave();
    run(&mut app, cleanup).await;
    run(&mut app, pending).await;
    assert!(sink.visible.lock().unwrap().is_empty());
    assert_eq!(sink.delivered.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn sign_out_after_inbox_failure_clears_previous_deliveries() {
    let mut app = local().await;
    let sink = Arc::new(Sink::default());
    sink.visible.lock().unwrap().push("previous".into());
    app.desktop.notifier = Some(Queue::new(sink.clone()));
    app.pending = Some(app.active.clone());
    app.welcome = true;
    dispatch(&mut app, Msg::Logout).await;
    dispatch(&mut app, Msg::ConfirmLogout(true)).await;
    assert!(app.pending.is_none());
    assert!(sink.visible.lock().unwrap().is_empty());
}

#[tokio::test]
async fn replies_to_my_posts_and_sender_only_previews() {
    use alerts::{Edit, Mode, Preview};
    let mut app = local().await;
    let sink = Arc::new(Sink::default());
    app.desktop.notifier = Some(Queue::new(sink.clone()));
    let id = app.main;
    dispatch(&mut app, Msg::Focused(id, false)).await;
    for edit in [
        Edit::Open(Some(0)),
        Edit::Mode(Mode::Direct),
        Edit::Apply,
        Edit::Open(None),
        Edit::Preview(Preview::Sender),
        Edit::Apply,
    ] {
        dispatch(&mut app, Msg::Alerts(edit)).await;
    }
    let mut msg = event(&app, 0, "reply");
    if let Msg::Live(_, chat_service::Live::Message(_, m)) = &mut msg {
        m.reply = Some(chat_service::Reply {
            id: app.chats[0]
                .entries
                .iter()
                .find(|e| e.mine)
                .unwrap()
                .id
                .clone(),
            ..Default::default()
        });
    }
    dispatch(&mut app, msg).await;
    let notices = sink.delivered.lock().unwrap();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].title, "Kai");
    assert_eq!(notices[0].preview, "New message");
    assert!(!notices[0].show_avatar);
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

mod topics;

#[tokio::test]
async fn notification_choices_leave_the_draft_intact_until_apply() {
    use alerts::{Edit, Mode, Selector};
    let mut app = local().await;
    let id = app.main;
    for edit in [
        Edit::Open(None),
        Edit::Mode(Mode::Muted),
        Edit::Start("invalid".into()),
        Edit::Apply,
        Edit::Expand(Selector::Delivery),
        Edit::Expand(Selector::Content),
    ] {
        dispatch(&mut app, Msg::Alerts(edit)).await;
    }
    let _ = app.view(id);
    assert!(
        matches!(&app.desktop.panel,Some((_,desktop::Panel::Alerts(f),_)) if f.selector==Some(Selector::Content))
    );
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(
        matches!(&app.desktop.panel,Some((_,desktop::Panel::Alerts(f),_)) if f.selector.is_none() && !f.error.is_empty() && f.start=="invalid" && f.rule.mode==Mode::Muted)
    );
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(app.desktop.panel.is_none());
    assert!(app.layout().alerts.global.mode == Mode::All);
}
