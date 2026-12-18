use super::*;
#[tokio::test]
async fn cancelled_gif_keeps_the_review_and_discards_late_success() {
    use crate::{
        export::{Cut, Format, Options},
        prepare::Review,
    };
    use uploads::{Grip, Op};
    let mut app = local().await;
    app.layers.editing = Some((app.main, 0));
    app.chats[0].reviews.push_back(Review::Movie(Cut {
        path: Arc::new(tempfile::NamedTempFile::new().unwrap().into_temp_path()),
        size: 1234,
        width: 1280,
        height: 720,
        duration: 6000,
        start: 0,
        end: 6000,
        compress: false,
        options: Default::default(),
        encoder: Some(Default::default()),
        poster_ms: 0,
        cancelled: Default::default(),
        menu: None,
    }));
    let _ = app.update(Msg::Review(Op::Menu(crate::export::Field::Format)));
    let _ = app.update(Msg::Escape(app.main));
    assert!(matches!(&app.chats[0].reviews[0],Review::Movie(cut) if cut.menu.is_none()));
    for op in [
        Op::Scrub(Grip::Start, 1000),
        Op::Scrub(Grip::End, 3500),
        Op::Settings(Options {
            format: Format::Gif,
            ..Default::default()
        }),
    ] {
        let _ = app.update(Msg::Review(op));
    }
    let _ = app.update(Msg::Review(Op::Menu(crate::export::Field::Speed)));
    let work = app.update(Msg::Review(Op::Apply(false)));
    assert!(app.chats[0].rendering);
    let _ = app.update(Msg::Escape(app.main));
    let Review::Movie(cut) = &app.chats[0].reviews[0] else {
        panic!()
    };
    assert!(cut.stopped());
    assert_eq!(cut.frames(), 25);
    drop(work);
    let _ = app.update(Msg::Review(Op::Finished(
        app.epoch,
        0,
        Ok(Media::Encoded("late".into(), Bytes::new())),
    )));
    assert!(app.chats[0].attachments.is_empty());
    assert!(!app.chats[0].rendering);
    let Review::Movie(cut) = &app.chats[0].reviews[0] else {
        panic!()
    };
    assert!(!cut.stopped());
    assert_eq!((cut.start, cut.end), (1000, 3500));
}
