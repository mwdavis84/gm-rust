use super::*;
#[cfg(windows)]
#[tokio::test]
async fn closing_a_loading_video_discards_late_results() {
    let mut app = local().await;
    let id = app.main;
    let clip = Media::Clip(
        chat_service::Bytes::from_static(b"\0\0\0\x18ftypmp42"),
        None,
    );
    let pending = app.update(Msg::View(viewer::Action::Play(id, 0, clip)));
    assert!(app.layers.playing(id));
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(!app.layers.playing(id));
    run(&mut app, pending).await;
    assert!(!app.layers.playing(id));
}

#[cfg(windows)]
#[tokio::test]
async fn trim_handles_constrain_scrubbing_and_can_restore_the_original() {
    use super::uploads::{Grip, Op};
    use crate::prepare::Review;
    let mut app = local().await;
    app.layers.editing = Some((app.main, 0));
    app.layers.player = Some(crate::player::Player::new(app.main, 1));
    app.chats[0]
        .reviews
        .push_back(Review::Movie(crate::export::Cut {
            path: Arc::new(tempfile::NamedTempFile::new().unwrap().into_temp_path()),
            size: 1234,
            duration: 6000,
            width: 1280,
            height: 720,
            start: 0,
            end: 6000,
            compress: false,
            options: Default::default(),
            encoder: None,
            poster_ms: 0,
            cancelled: Default::default(),
            menu: None,
        }));
    for (part, time, start, end, position) in [
        (Grip::Start, 1000, 1000, 6000, 1000),
        (Grip::End, 3500, 1000, 3500, 3500),
        (Grip::Playhead, 5000, 1000, 3500, 3500),
        (Grip::Playhead, 0, 1000, 3500, 1000),
        (Grip::Start, 5000, 3499, 3500, 3499),
        (Grip::End, 0, 3499, 3500, 3500),
        (Grip::Start, 0, 0, 3500, 0),
        (Grip::End, 6000, 0, 6000, 6000),
    ] {
        let _ = app.update(Msg::Review(Op::Scrub(part, time)));
        let Review::Movie(cut) = &app.chats[0].reviews[0] else {
            unreachable!()
        };
        assert_eq!((cut.start, cut.end), (start, end));
        assert_eq!(cut.changed(), (start, end) != (0, 6000));
        let player = app.layers.player.as_ref().unwrap();
        assert_eq!(player.state.lock().unwrap().elapsed, position);
    }
}

#[tokio::test]
async fn gallery_files_reload_filter_download_and_jump_to_older_source() {
    use viewer::Action;
    let mut app = local().await;
    let id = app.main;
    for i in [0, 1] {
        dispatch(&mut app, Msg::Select(i)).await;
        let key = app.chats[i].id.clone();
        app.chats[i].gallery.refresh();
        dispatch(&mut app, Msg::View(Action::Gallery(id))).await;
        dispatch(&mut app, Msg::View(Action::Files(id, Some("ROUTE".into())))).await;
        let _ = app.view(id);
        let gallery = &app.chats[i].gallery;
        assert!(!gallery.items.is_empty());
        let files = gallery.matching_files(&app.layers.file_filters[&id]);
        assert_eq!(files.len(), 1);
        let Media::File {
            source: chat_service::FileSource::Remote(file),
            size,
            name,
        } = &files[0].image
        else {
            panic!()
        };
        let bytes = app.active.service.download_file(&key, file).await.unwrap();
        assert_eq!(bytes.len() as u64, *size);
        assert_eq!(
            files::suggested_document_name(name.clone()),
            "Blue Ridge route.txt"
        );
        assert!(
            app.active
                .service
                .download_file(&key, "expired")
                .await
                .is_err()
        );
        assert_eq!(gallery.files.len(), 3);
        let mid = files[0].message.as_ref().unwrap().id.clone();
        let epoch = app.epoch;
        dispatch(
            &mut app,
            Msg::FileSaved(epoch, i, Err("File unavailable".into())),
        )
        .await;
        assert!(app.chats[i].gallery.save_error.is_some());
        dispatch(&mut app, Msg::FileSaved(epoch, i, Ok(()))).await;
        assert!(app.chats[i].gallery.save_error.is_none());
        assert!(!app.chats[i].entries.iter().any(|e| e.id == mid));
        dispatch(&mut app, Msg::View(Action::Jump(id, mid.clone()))).await;
        assert!(!app.layers.file_filters.contains_key(&id));
        assert!(app.chats[i].entries.iter().any(|e| e.id == mid));
        assert_eq!(app.fx.jumps[&id].1.as_ref(), Some(&mid));
    }
    for name in ["../report.txt", "report.EXE", "..", "c:stream"] {
        assert_eq!(
            files::suggested_document_name(name.into()),
            "attachment.download"
        );
    }
}

#[tokio::test]
async fn attachment_limit_remove_send_and_view_from_gallery() {
    let mut app = local().await;
    let id = app.main;
    let image = Media::Illustration(app.chats[0].avatar.unwrap());
    let _ = app.update(Msg::Attach(app.epoch, 0, vec![Ok(image); 11]));
    assert_eq!(app.chats[0].attachments.len(), 10);
    let _ = app.update(Msg::Remove(0, 4));
    let task = app.update(Msg::Send(0));
    run(&mut app, task).await;
    assert!(app.chats[0].attachments.is_empty());
    assert_eq!(app.chats[0].entries.back().unwrap().extra_images.len(), 8);
    let task = app.update(Msg::View(viewer::Action::Gallery(id)));
    run(&mut app, task).await;
    assert!(app.layers.galleries.contains(&id));
    let first = &app.chats[0].gallery;
    assert_eq!(first.items.len() + first.files.len(), 40);
    assert_eq!(first.files.len(), 3);
    for _ in 0..5 {
        let task = app.update(Msg::View(viewer::Action::More(app.epoch, 0)));
        run(&mut app, task).await;
    }
    let g = &app.chats[0].gallery;
    assert!(g.done);
    assert_eq!(g.items.len(), 122);
    let media = g.items[0].image.clone();
    let _ = app.update(Msg::View(viewer::Action::Show(id, media)));
    let _ = app.update(Msg::View(viewer::Action::Zoom(id, 1.25)));
    assert_eq!(app.layers.images[&id].scale, 1.25);
    let _ = app.update(Msg::Escape(id));
    assert!(app.layers.galleries.contains(&id));
    let _ = app.update(Msg::Escape(id));
    assert!(!app.layers.open(id));
}

#[tokio::test]
async fn gallery_jump_uses_cancellable_history_navigation() {
    let mut app = local().await;
    let id = app.main;
    let open = app.update(Msg::View(viewer::Action::Gallery(id)));
    run(&mut app, open).await;
    let item = &app.chats[0].gallery.items[0];
    let entry = Entry::from_message(
        (**item.message.as_ref().unwrap()).clone(),
        &app.active.me.id,
    );
    let mid = entry.id.clone();
    let _ = app.update(Msg::View(viewer::Action::Post(
        id,
        item.image.clone(),
        Box::new(entry),
    )));
    let _ = app.update(Msg::View(viewer::Action::Toggle(id)));
    assert!(!app.layers.images[&id].caption);
    let _ = app.update(Msg::View(viewer::Action::Jump(id, "missing".into())));
    assert!(!app.layers.open(id));
    let _ = app.update(Msg::Escape(id));
    let _ = app.update(Msg::View(viewer::Action::Jump(id, mid.clone())));
    assert!(!app.layers.open(id));
    assert_eq!(app.fx.jumps[&id].1.as_ref(), Some(&mid));
}

#[tokio::test]
async fn live_photo_updates_open_gallery_without_reloading_older_pages() {
    let mut app = local().await;
    let task = app.update(Msg::View(viewer::Action::Gallery(app.main)));
    run(&mut app, task).await;
    let before = app.chats[0].gallery.items.len();
    let mut incoming = event(&app, 0, "new-photo");
    if let Msg::Live(_, chat_service::Live::Message(_, m)) = &mut incoming {
        m.media = Some(Media::Illustration(app.chats[0].avatar.unwrap()));
    }
    let _ = app.update(incoming.clone());
    let _ = app.update(incoming);
    let g = &app.chats[0].gallery;
    assert_eq!(g.items.len(), before + 1);
    assert_eq!(g.items[0].message.as_ref().unwrap().id, "new-photo");
}
#[tokio::test]
async fn local_links_resolve_once_without_network() {
    let mut app = local().await;
    let key = "https://example.com/";
    let task = app.update(Msg::Preview(key.into()));
    run(&mut app, task).await;
    assert!(app.fx.previews[key].as_ref().unwrap().image.is_some());
    assert!(iced_runtime::task::into_stream(app.update(Msg::Preview(key.into()))).is_none());
}

#[tokio::test]
async fn compression_requires_approval_and_only_affects_the_correct_draft() {
    use crate::app::uploads::Op;
    use crate::prepare::{Prepared, photo};
    let mut app = local().await;
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(10001, 12)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let original = png.into_inner();
    let item = photo(original.clone()).unwrap();
    assert!(matches!(item, Prepared::Review(_)));
    let _ = app.update(Msg::Prepared(
        app.epoch,
        0,
        vec![Ok(item.clone()), Ok(item)],
    ));
    assert!(app.chats[0].attachments.is_empty());
    assert_eq!(app.layers.editing, Some((app.main, 0)));
    let _ = app.update(Msg::Escape(app.main));
    assert_eq!(app.chats[0].reviews.len(), 1);
    let work = app.update(Msg::Review(Op::Apply(true)));
    assert!(app.chats[0].rendering);
    let _ = app.update(Msg::Select(1));
    run(&mut app, work).await;
    assert!(app.chats[1].attachments.is_empty());
    let Media::Encoded(_, bytes) = &app.chats[0].attachments[0] else {
        panic!()
    };
    assert!(image::load_from_memory(bytes).unwrap().width() < 10001);
    assert!(bytes.len() <= chat_service::MAX_IMAGE_BYTES);
    assert_eq!(image::load_from_memory(&original).unwrap().width(), 10001);
}

mod copy;
mod voice_notes;
