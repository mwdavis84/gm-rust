use super::*;
#[tokio::test]
async fn voice_notes_label_previews_and_clear_on_deletion() {
    let mut app = local().await;
    for i in [0, 1] {
        dispatch(&mut app, Msg::Select(i)).await;
        let c = &mut app.chats[i];
        let e = c
            .entries
            .iter()
            .find(|e| !e.voice_notes.is_empty())
            .unwrap();
        assert!(e.can_reply() && e.as_reply().attachment);
        assert_eq!(e.brief(), "Voice note");
        assert_eq!(e.menu_text(), "Voice note");
        assert!(e.media.is_none() && e.urls.is_empty());
        let id = e.id.clone();
        c.deleted(&id);
        assert!(c.entries.iter().all(|e| e.voice_notes.is_empty()));
    }
}

#[cfg(windows)]
#[tokio::test]
async fn voice_player_closes_before_late_download_and_reports_missing_audio() {
    use viewer::Action;
    let mut app = local().await;
    let id = app.main;
    let e = app.chats[0]
        .entries
        .iter_mut()
        .find(|e| !e.voice_notes.is_empty())
        .unwrap();
    let mid = e.id.clone();
    let listen = Msg::View(Action::Listen(id, 0, mid.clone(), 0));
    app.layers.editing = Some((iced::window::Id::unique(), 1));
    dispatch(&mut app, listen.clone()).await;
    assert!(!app.layers.playing(id));
    app.layers.editing = None;
    let pending = app.update(listen.clone());
    assert!(app.layers.playing(id));
    dispatch(&mut app, Msg::Escape(id)).await;
    run(&mut app, pending).await;
    assert!(!app.layers.playing(id));
    let e = app.chats[0]
        .entries
        .iter_mut()
        .find(|e| e.id == mid)
        .unwrap();
    e.voice_notes[0].audio = Some("fixture:gone".into());
    dispatch(&mut app, listen.clone()).await;
    assert!(
        app.layers
            .player
            .as_ref()
            .unwrap()
            .state
            .lock()
            .unwrap()
            .error
            .is_some()
    );
    dispatch(&mut app, Msg::Escape(id)).await;
    let pending = app.update(listen);
    app.chats[0].deleted(&mid);
    run(&mut app, pending).await;
    assert!(!app.layers.playing(id));
}

#[cfg(windows)]
#[tokio::test]
#[ignore = "Plays a synthetic three-second tone through Windows MediaPlayer"]
async fn voice_player_pause_seek_speed_and_replay() {
    use crate::player::Control;
    use viewer::Action;
    let mut app = local().await;
    let id = app.main;
    let e = app.chats[0]
        .entries
        .iter()
        .find(|e| !e.voice_notes.is_empty())
        .unwrap();
    let mid = e.id.clone();
    dispatch(&mut app, Msg::View(Action::Listen(id, 0, mid, 0))).await;
    let state = app.layers.player.as_ref().unwrap().state.clone();
    let wait = |check: fn(&crate::player::Status) -> bool| {
        let start = std::time::Instant::now();
        loop {
            let status = state.lock().unwrap().clone();
            assert!(status.error.is_none());
            if check(&status) {
                break;
            }
            assert!(
                start.elapsed().as_secs() < 8,
                "unexpected state at {}ms",
                status.elapsed
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    wait(|s| s.playing && s.elapsed > 50);
    dispatch(&mut app, Msg::View(Action::Control(Control::Toggle))).await;
    wait(|s| !s.playing && !s.ended);
    dispatch(&mut app, Msg::View(Action::VoiceSpeed(None))).await;
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(
        !app.layers
            .player
            .as_ref()
            .unwrap()
            .voice
            .as_ref()
            .unwrap()
            .menu
    );
    dispatch(&mut app, Msg::View(Action::VoiceSpeed(Some(150)))).await;
    dispatch(&mut app, Msg::View(Action::Control(Control::Seek(1500)))).await;
    wait(|s| s.elapsed.abs_diff(1500) < 200);
    dispatch(&mut app, Msg::View(Action::Control(Control::Toggle))).await;
    wait(|s| s.ended);
    dispatch(&mut app, Msg::View(Action::Control(Control::Toggle))).await;
    wait(|s| s.playing && s.elapsed < 1000);
    dispatch(&mut app, Msg::Escape(id)).await;
    assert!(!app.layers.playing(id));
}
