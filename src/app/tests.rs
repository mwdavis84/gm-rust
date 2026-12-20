use super::*;
use iced::futures::StreamExt;
use std::sync::Arc;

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

fn event(app: &App, i: usize, id: &str) -> Msg {
    let message = Message {
        edited: None,
        source_guid: None,
        place: None,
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
        voice_notes: vec![],
        reactions: vec![],
        media: None,
        extra_images: vec![],
    };
    Msg::Live(
        app.epoch,
        chat_service::Live::Message(app.chats[i].id.clone(), Box::new(message)),
    )
}

async fn dispatch(app: &mut App, msg: Msg) {
    let t = app.update(msg);
    run(app, t).await;
}

mod group_likes_tests;

mod account;
mod account_sharing;
mod campus;
mod chat_pins_tests;
mod composer;
mod delivery;
mod direct_messages_tests;
mod former_groups_tests;
mod groups;
mod highlights_tests;
mod history;
mod invite_links_tests;
mod media;
mod message_pins_tests;
mod moderation_tests;
mod notifications;
mod photo_editor_tests;
mod plans;
mod presence;
mod profiles_tests;
mod session;
mod video_export_tests;
mod windows;
