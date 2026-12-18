use super::*;
#[tokio::test]
async fn contact_blocks_require_confirmation_and_leave_group_memberships_alone() {
    use desktop::Panel;
    use safety::Op;
    let mut app = local().await;
    let id = app.main;
    let service = app.active.service.clone();
    let person = User {
        id: "local:Maya Chen".into(),
        name: "Maya Chen".into(),
        photo: None,
    };
    let group = app.chats[0].id.clone();
    let membership = service
        .group_info(&group)
        .await
        .unwrap()
        .find(&person.id)
        .unwrap()
        .clone();
    dispatch(&mut app, Msg::Safety(Op::Open(id, Some(person.clone())))).await;
    let _ = app.view(id);
    dispatch(&mut app, Msg::Safety(Op::Review(true))).await;
    dispatch(&mut app, Msg::Safety(Op::Review(false))).await;
    dispatch(&mut app, Msg::Safety(Op::Apply)).await;
    assert!(service.blocked_users().await.unwrap().is_empty());
    for blocked in [true, false] {
        dispatch(&mut app, Msg::Safety(Op::Review(true))).await;
        let _ = app.view(id);
        dispatch(&mut app, Msg::Safety(Op::Apply)).await;
        let Some((_, Panel::Safety(form), _)) = &app.desktop.panel else {
            panic!()
        };
        assert_eq!(form.blocked(), Some(blocked));
        assert_eq!(service.block_between(&person.id).await.unwrap(), blocked);
        let g = service.group_info(&group).await.unwrap();
        let current = g.find(&person.id).unwrap();
        assert_eq!(current.id, membership.id);
        assert!(current.status == membership.status);
        dispatch(&mut app, Msg::Safety(Op::Open(id, None))).await;
        let _ = app.view(id);
        dispatch(&mut app, Msg::Safety(Op::Open(id, Some(person.clone())))).await;
    }
    let offline = User {
        id: "local:Offline".into(),
        name: "Offline".into(),
        photo: None,
    };
    service.set_blocked(&offline.id, true).await.unwrap();
    dispatch(&mut app, Msg::Safety(Op::Open(id, Some(offline)))).await;
    let Some((_, Panel::Safety(form), _)) = &app.desktop.panel else {
        panic!()
    };
    assert_eq!(form.blocked(), Some(true));
    assert_eq!(
        form.status.as_ref().unwrap().as_ref().unwrap().between,
        None
    );
    dispatch(&mut app, Msg::Safety(Op::Review(true))).await;
    dispatch(&mut app, Msg::Safety(Op::Apply)).await;
    assert!(service.blocked_users().await.unwrap().is_empty());
    let denied = User {
        id: "local:Unavailable".into(),
        ..person
    };
    dispatch(&mut app, Msg::Safety(Op::Open(id, Some(denied)))).await;
    dispatch(&mut app, Msg::Safety(Op::Review(true))).await;
    dispatch(&mut app, Msg::Safety(Op::Apply)).await;
    let Some((_, Panel::Safety(form), _)) = &app.desktop.panel else {
        panic!()
    };
    assert!(matches!(form.status, Some(Err(_))));
    assert!(service.blocked_users().await.unwrap().is_empty());
    let url = url::Url::parse(safety::REPORT).unwrap();
    assert_eq!(url.scheme(), "https");
    assert_eq!(url.host_str(), Some("support.microsoft.com"));
    assert!(
        url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    );
}
