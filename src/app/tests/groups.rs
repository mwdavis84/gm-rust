use super::*;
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
async fn group_overview_and_access_choices_do_not_commit_edits() {
    use manage::{Edit, Page, Selector};
    let mut app = local().await;
    let id = app.main;
    let name = app.chats[0].name.clone();
    dispatch(&mut app, Msg::Manage(Edit::Open(id, 0, Page::Settings))).await;
    let _ = app.view(id);
    dispatch(&mut app, Msg::Manage(Edit::Go(Page::Details))).await;
    dispatch(
        &mut app,
        Msg::Manage(Edit::Input(manage::Field::Name, "Unsaved".into())),
    )
    .await;
    assert!(
        app.desktop
            .manage
            .change(app.chats[0].details.as_ref().unwrap(), &app.active.me.id)
            .is_some()
    );
    dispatch(&mut app, Msg::Manage(Edit::Go(Page::Settings))).await;
    assert!(app.desktop.manage.name.is_none());
    assert_eq!(app.chats[0].name, name);
    dispatch(&mut app, Msg::Manage(Edit::Go(Page::Admission))).await;
    let before = app.chats[0].details.as_ref().unwrap().admission.clone();
    dispatch(&mut app, Msg::Manage(Edit::Expand(Selector::Joining))).await;
    let _ = app.view(id);
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(app.desktop.manage.selector.is_none());
    assert!(app.desktop.manage.page == Page::Admission && app.desktop.panel.is_some());
    assert!(app.desktop.manage.policy.is_none());
    assert_eq!(app.chats[0].details.as_ref().unwrap().admission, before);
}
mod discovery;

#[tokio::test]
async fn incoming_badges_open_an_unloaded_group_and_clear_after_decisions() {
    use manage::{Edit, Page};
    use requests::Op;
    let mut app = local().await;
    let key = app.chats[0].id.clone();
    assert_eq!(app.desktop.requests.count(&key), 2);
    assert_eq!(app.desktop.requests.total(), 2);
    assert_eq!(
        app.active.service.my_join_requests().await.unwrap().len(),
        1
    );
    dispatch(&mut app, Msg::Select(1)).await;
    app.chats[0].details = None;
    app.chats[0].members = None;
    dispatch(&mut app, Msg::Desk(desktop::Command::Tools)).await;
    dispatch(&mut app, Msg::RailAction(Box::new(Msg::Requests(Op::Open)))).await;
    assert!(matches!(
        app.desktop.panel,
        Some((_, desktop::Panel::Requests, _))
    ));
    let _ = app.view(app.main);
    dispatch(&mut app, Msg::Requests(Op::Review(key.clone()))).await;
    assert_eq!(app.current, 0);
    assert!(app.desktop.manage.page == Page::Requests);
    let list = app.desktop.manage.requests.clone();
    assert_eq!(list.len(), 2);
    for (i, r) in list.into_iter().enumerate() {
        let change = chat_service::GroupChange::Decide {
            requests: vec![r],
            approve: i == 0,
        };
        dispatch(&mut app, Msg::Manage(Edit::Review(Box::new(change)))).await;
        dispatch(&mut app, Msg::Manage(Edit::Approve)).await;
        assert_eq!(app.desktop.requests.total(), 1 - i);
    }
    dispatch(&mut app, Msg::Requests(Op::Open)).await;
    assert_eq!(app.desktop.requests.total(), 0);
}

#[tokio::test]
async fn request_counts_ignore_old_sessions_and_late_summaries() {
    use requests::Op;
    let mut app = local().await;
    let id = app.chats[0].id.clone();
    let e = app.epoch;
    let _task = app.refresh_requests();
    let start = app.desktop.requests.loading.unwrap();
    dispatch(
        &mut app,
        Msg::Requests(Op::Loaded(e + 1, start, Ok(vec![]))),
    )
    .await;
    assert_eq!(app.desktop.requests.total(), 2);
    app.desktop.requests.record(&id, 1);
    dispatch(
        &mut app,
        Msg::Requests(Op::Loaded(
            e,
            start,
            Ok(vec![(id, 2), ("absent".into(), 10)]),
        )),
    )
    .await;
    assert_eq!(app.desktop.requests.total(), 1);
    app.desktop.reset();
    assert_eq!(app.desktop.requests.total(), 0);
}

#[tokio::test]
async fn member_list_recovers_badge_when_account_summary_is_unavailable() {
    use requests::Op;
    let mut app = local().await;
    app.desktop.requests = Default::default();
    let _task = app.refresh_requests();
    let t = app.desktop.requests.loading.unwrap();
    let epoch = app.epoch;
    let main = app.main;
    dispatch(
        &mut app,
        Msg::Requests(Op::Loaded(epoch, t, Err("Unavailable".into()))),
    )
    .await;
    assert!(app.desktop.requests.unavailable);
    assert_eq!(app.desktop.requests.total(), 0);
    dispatch(&mut app, Msg::Desk(desktop::Command::Members(main, 0))).await;
    assert_eq!(app.desktop.requests.total(), 2);
    let mut info = app.chats[0].details.clone().unwrap();
    info.members
        .iter_mut()
        .find(|m| m.user.id == app.active.me.id)
        .unwrap()
        .role = chat_service::Role::Member;
    dispatch(&mut app, Msg::Members(epoch, 0, Ok(Box::new(info)))).await;
    assert_eq!(app.desktop.requests.total(), 0);
}

#[tokio::test]
async fn new_group_opens_once_with_only_the_creator_and_no_messages() {
    use creation::Op;
    let mut app = local().await;
    let prior = app.chats.len();
    app.organization.filter = organization::Filter::Direct;
    dispatch(&mut app, Msg::Desk(desktop::Command::Tools)).await;
    dispatch(
        &mut app,
        Msg::RailAction(Box::new(Msg::CreateGroup(Op::Open))),
    )
    .await;
    let _ = app.view(app.main);
    dispatch(&mut app, Msg::CreateGroup(Op::Submit)).await;
    assert!(app.desktop.creating.is_none());
    dispatch(
        &mut app,
        Msg::CreateGroup(Op::Name("  Weekend hikers  ".into())),
    )
    .await;
    let task = app.update(Msg::CreateGroup(Op::Submit));
    dispatch(&mut app, Msg::CreateGroup(Op::Submit)).await;
    assert_eq!(app.chats.len(), prior);
    run(&mut app, task).await;
    assert!(app.desktop.creating.is_none());
    assert!(app.desktop.manage.after_creation);
    assert!(app.desktop.manage.page == manage::Page::Invite);
    let _ = app.view(app.main);
    dispatch(&mut app, Msg::Desk(desktop::Command::Close)).await;
    assert!(app.desktop.panel.is_none());
    assert_eq!(app.chats.len(), prior + 1);
    let c = &app.chats[app.current];
    assert_eq!(c.name, "Weekend hikers");
    assert_eq!(c.subtitle, "1 member");
    assert!(c.entries.is_empty());
    assert!(app.filtered().contains(&app.current));
    let g = c.details.as_ref().unwrap();
    assert!(g.owner(&app.active.me.id));
    assert!(g.share_url.is_none());
    assert_eq!(g.members.len(), 1);
    let list = app.active.service.conversations().await.unwrap();
    assert_eq!(list.len(), prior + 1);
    assert!(list.iter().any(|r| r.id == c.id && r.latest.is_none()));
}

#[tokio::test]
async fn closing_creation_does_not_steal_focus_or_reapply_stale_results() {
    use creation::Op;
    let mut app = local().await;
    let count = app.chats.len();
    for op in [Op::Open, Op::Name("Trail club".into())] {
        dispatch(&mut app, Msg::CreateGroup(op)).await;
    }
    let task = app.update(Msg::CreateGroup(Op::Submit));
    let start = app.desktop.creating.as_ref().unwrap().0;
    let epoch = app.epoch;
    dispatch(
        &mut app,
        Msg::CreateGroup(Op::Finished(epoch + 1, start, Err("stale".into()))),
    )
    .await;
    assert!(app.desktop.creating.is_some());
    dispatch(&mut app, Msg::Desk(desktop::Command::Close)).await;
    run(&mut app, task).await;
    assert_eq!(app.current, 0);
    assert_eq!(app.chats.len(), count + 1);
    assert!(app.desktop.creating.is_none());
}

#[tokio::test]
async fn new_group_customizes_access_and_adds_only_confirmed_contacts() {
    use creation::Op;
    use manage::Edit as E;
    let mut app = local().await;
    for op in [
        Op::Open,
        Op::Name("Weekend hikers".into()),
        Op::Topic("Trails".into()),
        Op::Customize,
        Op::OpenGroup(true),
        Op::Discover,
        Op::Approve,
        Op::Question("Why?".into()),
        Op::Approve,
        Op::Approve,
        Op::Customize,
        Op::Customize,
    ] {
        dispatch(&mut app, Msg::CreateGroup(op)).await;
    }
    let main = app.main;
    dispatch(&mut app, Msg::CreateGroup(Op::TypeMenu)).await;
    let _ = app.view(main);
    dispatch(&mut app, Msg::Escape(main)).await;
    let t = std::time::Instant::now();
    let epoch = app.epoch;
    let Some((_, desktop::Panel::CreateGroup(form), _)) = &mut app.desktop.panel else {
        panic!()
    };
    assert!(!form.type_menu);
    form.picking = Some(t);
    dispatch(
        &mut app,
        Msg::CreateGroup(Op::Photo(epoch + 1, t, Err("stale".into()))),
    )
    .await;
    let Some((_, desktop::Panel::CreateGroup(form), _)) = &app.desktop.panel else {
        panic!()
    };
    assert_eq!(form.picking, Some(t));
    assert!(form.error.is_empty());
    dispatch(
        &mut app,
        Msg::CreateGroup(Op::Photo(
            epoch,
            t,
            Ok(Some(Media::Encoded(
                "demo".into(),
                Bytes::from_static(b"GIF89a"),
            ))),
        )),
    )
    .await;
    dispatch(&mut app, Msg::CreateGroup(Op::Submit)).await;
    let i = app.current;
    let g = app.chats[i].details.as_ref().unwrap();
    assert!(g.photo.is_some() && g.open);
    assert_eq!(g.topic, "Trails");
    assert_eq!(g.admission.searchable, Some(true));
    assert_eq!(g.admission.approval, Some(true));
    assert_eq!(g.admission.question, "Why?");
    let users: Vec<_> = app
        .desktop
        .manage
        .people
        .as_ref()
        .unwrap()
        .iter()
        .filter(|u| g.find(&u.id).is_none())
        .take(2)
        .cloned()
        .collect();
    assert_eq!(users.len(), 2);
    for user in &users {
        dispatch(&mut app, Msg::Manage(E::Toggle(user.clone()))).await;
    }
    dispatch(
        &mut app,
        Msg::Manage(E::Review(Box::new(chat_service::GroupChange::Add(
            users.clone(),
        )))),
    )
    .await;
    assert_eq!(app.chats[i].details.as_ref().unwrap().members.len(), 1);
    dispatch(&mut app, Msg::Manage(E::Approve)).await;
    let g = app.chats[i].details.as_ref().unwrap();
    assert_eq!(g.members.len(), 3);
    assert!(users.iter().all(|u| g.find(&u.id).is_some()));
}

#[tokio::test]
async fn unconfirmed_group_access_routes_to_settings_without_prompting_for_contacts() {
    use creation::Op;
    let mut app = local().await;
    dispatch(&mut app, Msg::CreateGroup(Op::Open)).await;
    let mut created = app
        .active
        .service
        .create_group(chat_service::NewGroup {
            name: "Trail maps".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    created.warning = Some("Access unconfirmed".into());
    let epoch = app.epoch;
    let t = std::time::Instant::now();
    app.desktop.creating = Some((t, Default::default()));
    dispatch(
        &mut app,
        Msg::CreateGroup(Op::Finished(epoch, t, Ok(Box::new(created)))),
    )
    .await;
    assert_eq!(app.chats[app.current].name, "Trail maps");
    assert!(app.desktop.manage.page == manage::Page::Settings);
    assert!(app.desktop.manage.error.contains("Access unconfirmed"));
    assert!(app.desktop.manage.people.is_none());
    assert!(app.desktop.creating.is_none());
}
