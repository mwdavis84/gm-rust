use super::*;
use crate::viewer::{Action, Source};
use iced::{Point, Size, advanced::renderer::Headless, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

fn click(
    app: &App,
    id: Id,
    renderer: &mut iced::Renderer,
    at: Point,
    button: mouse::Button,
) -> Vec<Msg> {
    let mut ui = UserInterface::build(app.view(id), Size::new(560., 740.), Cache::new(), renderer);
    let mut messages = Vec::new();
    let _ = ui.update(
        &[
            Event::Mouse(mouse::Event::ButtonPressed(button)),
            Event::Mouse(mouse::Event::ButtonReleased(button)),
        ],
        mouse::Cursor::Available(at),
        renderer,
        &mut iced::advanced::clipboard::Null,
        &mut messages,
    );
    messages
}

#[tokio::test]
async fn right_click_targets_the_attachment_in_a_popout_and_the_open_viewer() {
    let mut app = local().await;
    let _ = app.update(Msg::Pop);
    let id = *app.windows.keys().next().unwrap();
    let mut renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.into(), Some("tiny-skia"))
        .await
        .unwrap();
    let image = Media::Illustration(include_bytes!("../../../../crates/local/assets/ridge.svg"));
    let video = Media::Video {
        url: "movie".into(),
        preview: Some("poster".into()),
    };
    let entry = app.chats[0]
        .entries
        .iter_mut()
        .rev()
        .find(|e| e.can_reply())
        .unwrap();
    entry.media = Some(image.clone());
    entry.extra_images = vec![video];
    entry.body = "Caption".into();
    let mid = entry.id.clone();
    app.chats[0].entries.retain(|e| e.id == mid);
    // Find the two tiles without coupling the test to composer height or font metrics.
    let mut targets = vec![];
    for y in (80..680).step_by(60) {
        let at = Point::new(150., y as f32);
        let messages = click(&app, id, &mut renderer, at, mouse::Button::Right);
        let mut menus = messages.into_iter().filter(|m| matches!(m, Msg::Menu(..)));
        if let Some(msg @ Msg::Menu(_, _, Some(_))) = menus.next() {
            assert!(menus.next().is_none(), "the parent row also opened a menu");
            let _ = app.update(msg);
            if let Some((
                w,
                pt,
                activity::Menu::Message {
                    mid: key,
                    body,
                    media: Some(media),
                },
            )) = &app.fx.menu
            {
                assert_eq!((*w, *pt, key, body.as_str()), (id, at, &mid, "Caption"));
                targets.push(matches!(media, Media::Video { url, .. } if url == "movie"));
            }
            let _ = app.update(Msg::Escape(id));
        }
    }
    targets.dedup();
    assert_eq!(targets, [false, true]);

    let _ = app.update(Msg::View(Action::Show(id, image)));
    let at = Point::new(180., 220.);
    for msg in click(&app, id, &mut renderer, at, mouse::Button::Right) {
        let _ = app.update(msg);
    }
    assert!(matches!(app.fx.menu, Some((w, pt, activity::Menu::Viewer)) if w == id && pt == at));
    let items = click(
        &app,
        id,
        &mut renderer,
        Point::new(210., 240.),
        mouse::Button::Left,
    );
    assert!(items.iter().any(|m| matches!(m, Msg::View(Action::Copy(w, Source::Attachment(Media::Illustration(_)))) if *w == id)));
    let _ = app.update(Msg::Escape(id));
    assert!(app.fx.menu.is_none());
    assert!(app.layers.images.contains_key(&id));
}

#[cfg(windows)]
#[tokio::test]
async fn player_menu_copies_the_clip_even_after_closing_the_player() {
    let mut app = local().await;
    let id = app.main;
    let mut player = crate::player::Player::new(id, 1);
    let file = Arc::new(tempfile::NamedTempFile::new().unwrap().into_temp_path());
    player.file = Some(file.clone());
    app.layers.player = Some(player);
    let mut renderer = iced::Renderer::new(iced::Font::DEFAULT, 16.into(), Some("tiny-skia"))
        .await
        .unwrap();
    for msg in click(
        &app,
        id,
        &mut renderer,
        Point::new(220., 180.),
        mouse::Button::Right,
    ) {
        let _ = app.update(msg);
    }
    let items = click(
        &app,
        id,
        &mut renderer,
        Point::new(250., 200.),
        mouse::Button::Left,
    );
    let _ = app.update(Msg::Escape(id));
    assert!(app.layers.playing(id));
    let _ = app.update(Msg::Escape(id));
    assert!(!app.layers.playing(id));
    assert!(items.iter().any(|m| matches!(m, Msg::View(Action::Copy(w, Source::Video(path))) if *w == id && Arc::ptr_eq(path, &file))));
}
