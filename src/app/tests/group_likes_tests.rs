use super::*;
#[tokio::test]
async fn group_like_preview_apply_and_reset() {
    use signals::{Op, msg};
    let mut app = local().await;
    let id = app.main;
    let key = app.chats[0].id.clone();
    dispatch(&mut app, Msg::Desk(desktop::Command::Members(id, 0))).await;
    dispatch(&mut app, msg(Op::Open(id, 0))).await;
    dispatch(&mut app, msg(Op::Pick(true))).await;
    let next = Icon::Power(0, 0);
    dispatch(&mut app, msg(Op::Choose(next.clone()))).await;
    assert_eq!(
        app.active
            .service
            .group_signals(&key, None)
            .await
            .unwrap()
            .icon,
        Icon::default()
    );
    dispatch(&mut app, msg(Op::Save)).await;
    assert_eq!(app.chats[0].default_reaction, next);
    assert_eq!(
        app.active
            .service
            .group_signals(&key, None)
            .await
            .unwrap()
            .icon,
        next
    );
    dispatch(&mut app, msg(Op::Choose(Icon::default()))).await;
    dispatch(&mut app, msg(Op::Save)).await;
    assert_eq!(app.chats[0].default_reaction, Icon::default());
    assert!(!app.chats[0].admin_busy);
}

#[tokio::test]
async fn expanded_group_notices_keep_every_id_body_and_target() {
    use chat_service::{GroupUpdate as U, MessageKind as K, PlanKey, Section};
    let mut app = local().await;
    let c = &mut app.chats[0];
    let start = c.entries.len() - 9;
    let poll = |id: &str| K::PlanNotice(PlanKey(Section::Polls, id.into()));
    for (n, kind) in [
        K::Update(U::Role),
        K::Update(U::Role),
        K::Update(U::Pin(Some("44".into()))),
        K::Update(U::Pin(None)),
        poll("1"),
        poll("1"),
        poll("2"),
        K::Plan(PlanKey(Section::Polls, "3".into())),
        K::Plan(PlanKey(Section::Polls, "4".into())),
    ]
    .into_iter()
    .enumerate()
    {
        let e = &mut c.entries[start + n];
        e.kind = kind;
        e.day = "Today".into();
        e.body = format!("Change {n}");
    }
    c.regroup();
    let rows = |c: &Chat| {
        c.entries
            .range(start..)
            .map(|e| (e.id.clone(), e.body.clone(), e.kind.clone()))
            .collect::<Vec<_>>()
    };
    let before = rows(c);
    assert_eq!(
        c.entries.range(start..).map(|e| e.span).collect::<Vec<_>>(),
        [2, 0, 2, 0, 2, 0, 1, 1, 1]
    );
    for n in [0, 2, 4] {
        dispatch(&mut app, Msg::Expand(0, before[n].0.clone())).await;
        assert!(app.chats[0].entries[start + n].expanded);
    }
    assert_eq!(rows(&app.chats[0]), before);
}
