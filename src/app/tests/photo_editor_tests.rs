use super::*;
#[tokio::test]
async fn photo_editor_redacts_to_the_image_edge() {
    use picture::{Op, Target, msg};
    let mut app = local().await;
    let id = app.main;
    app.chats[0].attachments.push(
        compose::encoded(include_bytes!("../../../assets/branding/app-icon-128.png").to_vec())
            .unwrap(),
    );
    dispatch(&mut app, msg(Op::Open(id, Target::Draft(0, 0)))).await;
    dispatch(&mut app, msg(Op::Menu(picture::Menu::Aspect))).await;
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(app.desktop.picture.as_ref().unwrap().menu.is_none());
    for op in [
        Op::Tool(crate::photo::Tool::Redact),
        Op::Move(0.5, 0.25),
        Op::Begin,
        Op::Move(0.96, 0.75),
        Op::Exit,
        Op::Apply,
    ] {
        dispatch(&mut app, msg(op)).await;
    }
    let Media::Encoded(_, bytes) = &app.chats[0].attachments[0] else {
        panic!()
    };
    let pixels = image::load_from_memory(bytes).unwrap().into_rgba8();
    assert_eq!(pixels[(127, 64)], image::Rgba([0, 0, 0, 255]));
}

#[tokio::test]
async fn photo_editor_undo_cancel_and_apply_target_the_correct_draft() {
    use crate::photo::Edit;
    use picture::{Op, Target, msg};
    let mut app = local().await;
    let id = app.main;
    let source = include_bytes!("../../../assets/branding/app-icon-128.png").to_vec();
    let media = compose::encoded(source.clone()).unwrap();
    app.chats[0].attachments.push(media.clone());
    app.desktop.account.photo = Some(media.clone());
    app.desktop.manage.photo = Some(media);
    let draft = Target::Draft(0, 0);
    for cancel in [true, false] {
        dispatch(&mut app, msg(Op::Open(id, draft))).await;
        dispatch(&mut app, msg(Op::Change(Edit::Resize(64)))).await;
        if cancel {
            dispatch(&mut app, Msg::Escape(id)).await;
        } else {
            dispatch(&mut app, msg(Op::Undo)).await;
            dispatch(&mut app, msg(Op::Apply)).await;
        }
        assert!(app.desktop.picture.is_none());
        assert!(matches!(&app.chats[0].attachments[0],Media::Encoded(_,b) if b.as_ref()==source));
    }
    dispatch(&mut app, Msg::CreateGroup(creation::Op::Open)).await;
    let Some((_, desktop::Panel::CreateGroup(form), _)) = &mut app.desktop.panel else {
        panic!()
    };
    form.photo = app.desktop.manage.photo.clone();
    for target in [Target::Account, Target::Group, draft, Target::Creation] {
        dispatch(&mut app, msg(Op::Open(id, target))).await;
        for op in [
            Op::Move(0.1, 0.1),
            Op::Begin,
            Op::Move(0.5, 0.5),
            Op::End,
            Op::Apply,
        ] {
            dispatch(&mut app, msg(op)).await;
        }
        let media = match target {
            Target::Draft(..) => &app.chats[0].attachments[0],
            Target::Account => app.desktop.account.photo.as_ref().unwrap(),
            Target::Group => app.desktop.manage.photo.as_ref().unwrap(),
            Target::Creation => {
                let Some((_, desktop::Panel::CreateGroup(form), _)) = &app.desktop.panel else {
                    panic!()
                };
                form.photo.as_ref().unwrap()
            }
        };
        let Media::Encoded(_, data) = media else {
            panic!()
        };
        assert_eq!(image::load_from_memory(data).unwrap().width(), 52);
    }
}
