use super::*;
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

mod topics;
