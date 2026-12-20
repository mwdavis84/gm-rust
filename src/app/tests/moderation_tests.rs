use super::*;
use chat_service::{GroupChange, MemberAction, MessageKind, Role};
use desktop::Panel;

fn target(app: &App, i: usize) -> (String, User) {
    let e = app.chats[i]
        .entries
        .iter()
        .rev()
        .find(|e| e.can_reply() && app.removable(i, &e.author).is_some())
        .unwrap();
    (
        e.id.clone(),
        app.removable(i, &e.author).unwrap().1.user.clone(),
    )
}

#[tokio::test]
async fn admin_can_delete_without_removing_and_remove_without_deleting() {
    let mut app = local().await;
    let id = app.main;
    dispatch(&mut app, Msg::Select(2)).await;
    let (mid, user) = target(&app, 2);
    assert_eq!(
        app.chats[2]
            .details
            .as_ref()
            .unwrap()
            .find(&app.active.me.id)
            .unwrap()
            .role,
        Role::Admin
    );
    let owner = app.chats[2].entries.back().unwrap();
    assert!(app.deletable(2, &owner.id).is_some());
    assert!(app.removable(2, &owner.author).is_none());
    dispatch(&mut app, Msg::Desk(Command::Delete(id, 2, mid.clone()))).await;
    assert!(matches!(
        app.desktop.panel,
        Some((_, Panel::Moderate(2, _), _))
    ));
    dispatch(&mut app, Msg::Desk(Command::Confirm)).await;
    assert!(app.chats[2].erased.contains(&mid));
    assert!(app.removable(2, &user.id).is_some());

    let (other, user) = target(&app, 2);
    dispatch(&mut app, Msg::Desk(Command::Profile(id, user.clone()))).await;
    let _ = app.view(id);
    dispatch(
        &mut app,
        Msg::Desk(Command::RemoveFromGroup(id, 2, user.id.clone())),
    )
    .await;
    assert!(matches!(
        app.desktop.panel,
        Some((_, Panel::Moderate(2, _), _))
    ));
    let _ = app.view(id);
    dispatch(&mut app, Msg::Desk(Command::Confirm)).await;
    assert!(
        app.chats[2]
            .details
            .as_ref()
            .unwrap()
            .find(&user.id)
            .is_none()
    );
    assert!(app.deletable(2, &other).is_some());
    assert!(!app.chats[2].admin_busy);
}

#[tokio::test]
async fn combined_requires_confirmation_and_keeps_the_original_chat_after_switching() {
    let mut app = local().await;
    let id = app.main;
    let (mid, user) = target(&app, 0);
    let review = || Msg::Desk(Command::DeleteAndKick(id, 0, mid.clone()));
    dispatch(&mut app, review()).await;
    let _ = app.view(id);
    dispatch(&mut app, Msg::Desk(Command::Close)).await;
    dispatch(&mut app, Msg::Desk(Command::Confirm)).await;
    assert!(app.deletable(0, &mid).is_some() && app.removable(0, &user.id).is_some());
    dispatch(&mut app, review()).await;
    let task = app.update(Msg::Desk(Command::Confirm));
    dispatch(&mut app, Msg::Select(1)).await;
    run(&mut app, task).await;
    assert_eq!(app.current, 1);
    let c = &app.chats[0];
    assert!(c.erased.contains(&mid));
    assert!(c.details.as_ref().unwrap().find(&user.id).is_none());
    assert!(
        app.active
            .service
            .former(&c.id)
            .await
            .unwrap()
            .iter()
            .any(|m| m.user.id == user.id)
    );
    assert!(!c.writing && !c.admin_busy);
    let dm = app.chats[1].entries.back().unwrap();
    assert!(app.deletable(1, &dm.id).is_none() && app.removable(1, &dm.author).is_none());
}

#[tokio::test]
async fn topic_popout_deletes_in_topic_and_removes_from_parent() {
    let mut app = local().await;
    let topic = 68;
    dispatch(&mut app, Msg::Select(topic)).await;
    let (mid, user) = target(&app, topic);
    let _ = app.update(Msg::Pop);
    let pop = *app.windows.keys().next().unwrap();
    dispatch(&mut app, Msg::Select(1)).await;
    let review = || Msg::Desk(Command::DeleteAndKick(pop, topic, mid.clone()));
    dispatch(&mut app, review()).await;
    let _ = app.view(pop);
    dispatch(&mut app, Msg::Escape(pop)).await;
    assert!(app.desktop.panel.is_none());
    assert!(app.removable(topic, &user.id).is_some());
    dispatch(&mut app, review()).await;
    dispatch(&mut app, Msg::Desk(Command::Confirm)).await;
    assert!(app.chats[topic].erased.contains(&mid));
    assert!(!app.chats[0].erased.contains(&mid));
    for i in [0, topic] {
        assert!(
            app.chats[i]
                .details
                .as_ref()
                .unwrap()
                .find(&user.id)
                .is_none()
        );
    }
}

#[tokio::test]
async fn combined_rejects_changed_membership_and_missing_permissions() {
    let mut app = local().await;
    let id = app.main;
    let (mid, user) = target(&app, 0);
    let review = || Msg::Desk(Command::DeleteAndKick(id, 0, mid.clone()));
    app.active.caps.group_moderation = false;
    dispatch(&mut app, review()).await;
    assert!(app.desktop.panel.is_none() && app.removable(0, &user.id).is_none());
    app.active.caps.group_moderation = true;
    assert!(app.removable(0, &app.active.me.id).is_none());
    dispatch(&mut app, review()).await;
    app.chats[0]
        .details
        .as_mut()
        .unwrap()
        .members
        .iter_mut()
        .find(|m| m.user.id == user.id)
        .unwrap()
        .id
        .push_str("-new");
    dispatch(&mut app, Msg::Desk(Command::Confirm)).await;
    assert!(!app.chats[0].erased.contains(&mid));
    dispatch(&mut app, Msg::Desk(Command::Close)).await;
    dispatch(&mut app, Msg::Select(3)).await;
    let c = &app.chats[3];
    let entry = c.entries.back().unwrap();
    assert!(c.details.as_ref().unwrap().manage(&app.active.me.id));
    assert!(app.deletable(3, &entry.id).is_none());
    assert!(app.removable(3, &entry.author).is_none());
}

#[tokio::test]
async fn failed_delete_stops_removal_and_failed_removal_keeps_deletion() {
    let mut app = local().await;
    let id = app.main;
    let (mid, user) = target(&app, 0);
    let key = app.chats[0].id.clone();
    let service = app.active.service.clone();
    dispatch(
        &mut app,
        Msg::Desk(Command::DeleteAndKick(id, 0, mid.clone())),
    )
    .await;
    service.delete(&key, &mid).await.unwrap();
    dispatch(&mut app, Msg::Desk(Command::Confirm)).await;
    assert!(app.chats[0].notice.contains("Removal was skipped"));
    assert!(
        service
            .group_info(&key)
            .await
            .unwrap()
            .find(&user.id)
            .is_some()
    );

    let entry = app.chats[0]
        .entries
        .iter()
        .rev()
        .find(|e| e.author == "local:Noah Reed" && e.can_reply())
        .unwrap();
    let mid = entry.id.clone();
    let m = app.removable(0, &entry.author).unwrap().1.clone();
    dispatch(
        &mut app,
        Msg::Desk(Command::DeleteAndKick(id, 0, mid.clone())),
    )
    .await;
    service
        .change_group(&key, GroupChange::Member(MemberAction::Promote, m.clone()))
        .await
        .unwrap();
    dispatch(&mut app, Msg::Desk(Command::Confirm)).await;
    let c = &app.chats[0];
    assert!(c.notice.contains("Message deleted") && c.notice.contains("removal"));
    assert_eq!(
        service.quote(&key, &mid).await.unwrap().kind,
        MessageKind::Deleted
    );
    assert_eq!(
        c.details.as_ref().unwrap().find(&m.user.id).unwrap().role,
        Role::Admin
    );
    assert!(!c.writing && !c.admin_busy);
}
