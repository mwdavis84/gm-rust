use super::*;
#[tokio::test]
async fn location_picker_cancel_validation_retry_and_delivery() {
    use chat_service::Place;
    use pins::Op;
    for (a, b) in [(-90., 180.), (90., -180.), (0., 0.)] {
        assert!(Place::new("Point", a, b).is_ok());
    }
    for (a, b) in [(91., 0.), (0., -181.), (f64::NAN, 2.), (0., f64::INFINITY)] {
        assert!(Place::new("Point", a, b).is_err());
    }
    let mut app = local().await;
    let id = app.main;
    for i in [0, 1] {
        dispatch(&mut app, Msg::Select(i)).await;
        dispatch(&mut app, Msg::Pin(Op::Open(id, i))).await;
        dispatch(&mut app, Msg::Pin(Op::Name("Cancelled".into()))).await;
        dispatch(&mut app, Msg::Escape(id)).await;
        assert!(app.chats[i].pin.is_none());
        for op in [
            Op::Open(id, i),
            Op::Name("Lookout".into()),
            Op::Lat("-12.3".into()),
            Op::Lng("181".into()),
            Op::Attach,
        ] {
            dispatch(&mut app, Msg::Pin(op)).await;
        }
        assert!(app.chats[i].pin.is_none());
        let _ = app.view(id);
        dispatch(&mut app, Msg::Pin(Op::Lng("0".into()))).await;
        dispatch(&mut app, Msg::Pin(Op::Attach)).await;
        assert!(app.chats[i].has_draft());
        assert_eq!(app.chats[i].pin.as_ref().unwrap().coordinates(), "-12.3, 0");
        dispatch(&mut app, Msg::Pin(Op::Open(id, i))).await;
        dispatch(&mut app, Msg::Pin(Op::Name("Uncommitted".into()))).await;
        dispatch(&mut app, Msg::Desk(Command::Close)).await;
        let _ = app.view(id);
        let _ = app.update(Msg::Send(i));
        assert!(app.chats[i].pin.is_none());
        let epoch = app.epoch;
        dispatch(&mut app, Msg::Written(epoch, i, Err("Offline".into()))).await;
        assert_eq!(
            app.chats[i]
                .failure
                .as_ref()
                .unwrap()
                .draft
                .place
                .as_ref()
                .unwrap()
                .name(),
            "Lookout"
        );
        dispatch(&mut app, Msg::Recover(i, sending::Op::Retry)).await;
        let sent = app.chats[i].entries.back().unwrap();
        assert_eq!(sent.place.as_ref().unwrap().coordinates(), "-12.3, 0");
        assert_eq!(sent.menu_text(), "-12.3, 0");
        assert_eq!(sent.brief(), "Location · Lookout");
        assert!(!app.chats[i].has_draft());
        let _ = app.view(id);
    }
}
