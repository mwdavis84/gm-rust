use super::*;
#[tokio::test]
async fn discovery_paging_manual_location_and_membership() {
    use crate::app::discovery::{Browser, Op, msg};
    use chat_service::Directory;
    fn state(app: &App) -> &Browser {
        let Some((_, desktop::Panel::Discovery(d), _)) = &app.desktop.panel else {
            panic!()
        };
        d
    }
    let mut app = local().await;
    dispatch(&mut app, msg(Op::Open)).await;
    assert_eq!(state(&app).results.len(), 5);
    assert!(state(&app).results[2].pending);
    dispatch(&mut app, msg(Op::More)).await;
    assert_eq!(state(&app).results.len(), 10);
    assert_eq!(state(&app).next, None);
    dispatch(&mut app, msg(Op::Select(0))).await;
    assert!(state(&app).results[0].question.is_some());
    let count = app.chats.len();
    dispatch(&mut app, msg(Op::Refresh)).await;
    assert_eq!(app.chats.len(), count);
    assert!(state(&app).unconfirmed.contains("fixture-0"));
    assert!(state(&app).notice.contains("No active membership"));
    dispatch(&mut app, msg(Op::Back)).await;
    dispatch(&mut app, msg(Op::Tab(Directory::Nearby))).await;
    dispatch(&mut app, msg(Op::Find)).await;
    assert!(!state(&app).notice.is_empty());
    for op in [Op::Lat("45".into()), Op::Lon("-85".into()), Op::Find] {
        dispatch(&mut app, msg(op)).await;
    }
    assert!(!state(&app).results.is_empty());
    dispatch(&mut app, msg(Op::Tab(Directory::Search))).await;
    assert!(state(&app).lat.is_empty() && state(&app).lon.is_empty());
    dispatch(&mut app, msg(Op::Keyword("Blue Ridge".into()))).await;
    dispatch(&mut app, msg(Op::Find)).await;
    assert_eq!(state(&app).results.len(), 1);
    dispatch(&mut app, msg(Op::Select(0))).await;
    assert!(app.desktop.panel.is_none());
    assert_eq!(app.current, 0);
}
