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
