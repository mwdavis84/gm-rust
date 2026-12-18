use super::*;
#[tokio::test]
async fn campus_save_survives_close_and_reports_denial() {
    use crate::app::campus::{Op, msg};
    use chat_service::campus::Tab;
    let mut app = local().await;
    dispatch(&mut app, msg(Op::Browse(Tab::Profile))).await;
    dispatch(&mut app, msg(Op::Visibility("hidden".into()))).await;
    dispatch(&mut app, msg(Op::Review)).await;
    let _pending = app.update(msg(Op::Save));
    let epoch = app.epoch;
    let serial = app.desktop.campus_serial;
    dispatch(&mut app, Msg::Desk(Command::Close)).await;
    dispatch(&mut app, msg(Op::Browse(Tab::Profile))).await;
    assert!(app.desktop.panel.is_none() && app.desktop.campus_saving);
    dispatch(
        &mut app,
        msg(Op::Saved(epoch, serial, Err("Denied".into()))),
    )
    .await;
    assert!(!app.desktop.campus_saving && app.status.contains("Denied"));
}
#[tokio::test]
async fn campus_changes_are_explicit_and_validate_visibility() {
    use crate::app::campus::{Op, msg};
    use chat_service::campus::{Query, Tab};
    let mut app = local().await;
    let query = Query {
        tab: Tab::Profile,
        ..Default::default()
    };
    let service = app.active.service.clone();
    dispatch(&mut app, msg(Op::Browse(Tab::Profile))).await;
    dispatch(&mut app, msg(Op::EditYear(String::new()))).await;
    dispatch(&mut app, msg(Op::Visibility("graduation_year".into()))).await;
    dispatch(&mut app, msg(Op::Review)).await;
    let Some((_, desktop::Panel::Campus(f), _)) = &app.desktop.panel else {
        panic!()
    };
    assert!(!f.confirm && !f.message.is_empty());
    dispatch(&mut app, msg(Op::Visibility("hidden".into()))).await;
    dispatch(&mut app, msg(Op::Review)).await;
    dispatch(&mut app, msg(Op::Cancel)).await;
    dispatch(&mut app, msg(Op::Save)).await;
    assert_eq!(
        service
            .campus(query.clone())
            .await
            .unwrap()
            .unwrap()
            .profile
            .unwrap()
            .visibility,
        "major"
    );
    dispatch(&mut app, msg(Op::Visibility("hidden".into()))).await;
    dispatch(&mut app, msg(Op::Review)).await;
    dispatch(&mut app, msg(Op::Save)).await;
    assert_eq!(
        service
            .campus(query)
            .await
            .unwrap()
            .unwrap()
            .profile
            .unwrap()
            .visibility,
        "hidden"
    );
}
#[tokio::test]
async fn campus_filters_ignore_stale_pages_and_picks_only_stage_visible_students() {
    use crate::app::campus::{Op, msg};
    use chat_service::campus::Tab;
    use desktop::Panel;
    let mut app = local().await;
    let main = app.main;
    let late = app.update(msg(Op::Browse(Tab::Groups)));
    dispatch(&mut app, msg(Op::Switch(Tab::Students))).await;
    run(&mut app, late).await;
    let Some((_, Panel::Campus(f), _)) = &app.desktop.panel else {
        panic!()
    };
    assert_eq!(f.page.as_ref().unwrap().students.len(), 4);
    dispatch(&mut app, msg(Op::Major("3702".into()))).await;
    dispatch(&mut app, msg(Op::Year("2027".into()))).await;
    dispatch(&mut app, msg(Op::Search)).await;
    let Some((_, Panel::Campus(f), _)) = &app.desktop.panel else {
        panic!()
    };
    assert!(f.page.as_ref().unwrap().students.is_empty());
    dispatch(
        &mut app,
        Msg::Manage(manage::Edit::Open(main, 0, manage::Page::Invite)),
    )
    .await;
    dispatch(&mut app, msg(Op::Invite)).await;
    let serial = app.desktop.campus_serial;
    let Some((_, Panel::Campus(f), _)) = &app.desktop.panel else {
        panic!()
    };
    let uid = f.page.as_ref().unwrap().students[0].user.id.clone();
    dispatch(&mut app, msg(Op::Name("no match".into()))).await;
    dispatch(&mut app, msg(Op::Pick(serial, uid.clone()))).await;
    assert!(app.desktop.manage.selected.is_empty());
    dispatch(&mut app, msg(Op::Name("avery".into()))).await;
    dispatch(&mut app, msg(Op::Pick(serial - 1, uid.clone()))).await;
    assert!(app.desktop.manage.selected.is_empty());
    dispatch(&mut app, msg(Op::Pick(serial, uid.clone()))).await;
    assert!(matches!(app.desktop.panel, Some((_, Panel::Members(0), _))));
    assert_eq!(app.desktop.manage.selected.len(), 1);
    assert!(app.desktop.manage.confirm.is_none());
    assert!(
        app.active
            .service
            .group_info(&app.chats[0].id)
            .await
            .unwrap()
            .find(&uid)
            .is_none()
    );
}

#[tokio::test]
async fn campus_audience_escape_preserves_unsaved_year() {
    use crate::app::campus::{Op, msg};
    let mut app = local().await;
    let id = app.main;
    for op in [
        Op::Browse(chat_service::campus::Tab::Profile),
        Op::EditYear("2029".into()),
        Op::Audience,
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    assert!(matches!(&app.desktop.panel,Some((_,desktop::Panel::Campus(f),_)) if f.audience_open));
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(
        matches!(&app.desktop.panel,Some((_,desktop::Panel::Campus(f),_)) if !f.audience_open && f.draft.as_ref().unwrap().year=="2029")
    );
}
