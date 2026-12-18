use super::*;
#[tokio::test]
async fn profile_photos_are_opt_in_and_late_results_do_not_replace_a_stranger() {
    use desktop::Panel;
    let mut app = local().await;
    let id = app.main;
    let me = app.active.me.clone();
    dispatch(&mut app, Msg::Desk(Command::Profile(id, me.clone()))).await;
    let _ = app.view(id);
    let Some((_, Panel::Detailed(_, result, false), _)) = &app.desktop.panel else {
        panic!()
    };
    let rich = result.as_ref().as_ref().unwrap();
    assert_eq!(rich.photos.len(), 2);
    assert!(rich.song_link().is_some());
    dispatch(&mut app, Msg::Desk(Command::ShowPhotos)).await;
    assert!(matches!(
        app.desktop.panel,
        Some((_, Panel::Detailed(_, _, true), _))
    ));
    let _ = app.view(id);
    let stale = app.update(Msg::Desk(Command::Profile(id, me)));
    let other = User {
        id: "local:Sam".into(),
        name: "Sam".into(),
        photo: None,
    };
    dispatch(&mut app, Msg::Desk(Command::Profile(id, other))).await;
    run(&mut app, stale).await;
    let Some((_, Panel::Detailed(u, result, false), _)) = &app.desktop.panel else {
        panic!()
    };
    assert_eq!(u.name, "Sam");
    let minimal = result.as_ref().as_ref().unwrap();
    assert!(minimal.bio.is_none() && minimal.song_link().is_none() && minimal.photos.is_empty());
}
