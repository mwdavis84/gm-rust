use super::*;
#[tokio::test]
async fn invitations_only_open_known_chats_and_share_existing_links() {
    use desktop::Panel;
    use invites::{Link, Op};
    let mut app = local().await;
    let known = Link::parse("https://groupme.com/join_group/900001/FixtureOnly").unwrap();
    let unknown = Link::parse("https://groupme.com/join_group/900002/Expired").unwrap();
    assert_eq!(app.invited_chat(&known), Some(0));
    assert!(app.invited_chat(&unknown).is_none());
    dispatch(&mut app, Msg::Invite(Op::Share(0))).await;
    let Some((_, Panel::Invite(d), _)) = &app.desktop.panel else {
        panic!()
    };
    assert!(d.qr.is_some() && d.link.is_some());
    let other = app
        .chats
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, c)| c.group)
        .unwrap()
        .0;
    dispatch(&mut app, Msg::Invite(Op::Share(other))).await;
    let Some((_, Panel::Invite(d), _)) = &app.desktop.panel else {
        panic!()
    };
    assert!(d.link.is_none() && !d.notice.is_empty());
    dispatch(&mut app, Msg::Invite(Op::Open(Some(unknown)))).await;
    dispatch(&mut app, Msg::Invite(Op::Refresh)).await;
    let Some((_, Panel::Invite(d), _)) = &app.desktop.panel else {
        panic!()
    };
    assert!(app.invited_chat(d.link.as_ref().unwrap()).is_none());
    dispatch(&mut app, Msg::Select(other)).await;
    app.chats[0].archived = true;
    dispatch(&mut app, Msg::Invite(Op::Open(Some(known)))).await;
    dispatch(&mut app, Msg::Invite(Op::Refresh)).await;
    assert!(!app.chats[0].archived);
    dispatch(&mut app, Msg::Invite(Op::Chat)).await;
    assert_eq!(app.current, 0);
    assert!(app.desktop.panel.is_none());
}
