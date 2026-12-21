//! GroupMe implementation of the shared contract. This crate has no desktop UI.
mod api;
mod cache;
mod oauth;
mod store;
use async_trait::async_trait;
use chat_service::*;
pub use oauth::{CALLBACK, Received, forward};
use std::sync::Arc;
use store::Store;

/// Reopen the remembered sign-in, if GroupMe still accepts it. No browser.
pub async fn resume() -> Resume {
    reopen(&store::keychain(), api::Session::new).await
}

/// Sign in, reusing the remembered token when GroupMe still accepts it and
/// otherwise opening the browser. A new token is remembered once verified.
pub async fn connect() -> Result<Service> {
    let store = store::keychain();
    match reopen(&store, api::Session::new).await {
        Resume::Ready(service) => return Ok(service),
        Resume::Offline(error) => return Err(error),
        Resume::SignedOut => {}
    }
    let token = oauth::login().await?;
    remember(store, api::Session::new(&token)?, token).await
}

/// Browser sign-in that ignores and leaves alone the remembered token. Used by
/// `oauth-check` to test the callback on its own.
pub async fn sign_in_once() -> Result<(Service, Received)> {
    let (token, received) = oauth::login_received().await?;
    Ok((Arc::new(api::Session::new(&token)?), received))
}

async fn remember(store: Store, mut session: api::Session, token: String) -> Result<Service> {
    session.fetch_profile().await?;
    session.store = Some(store.clone());
    store::save(&store, token).await;
    Ok(Arc::new(session))
}

/// Check a stored token against `GET /users/me`. Only a 401 or 403 forgets it;
/// network failures and server errors keep it for the next attempt.
async fn reopen(store: &Store, open: impl FnOnce(&str) -> Result<api::Session>) -> Resume {
    let Ok(Some(token)) = store::load(store).await else {
        return Resume::SignedOut;
    };
    let Ok(mut session) = open(&token) else {
        store::delete(store).await;
        return Resume::SignedOut;
    };
    match session.fetch_profile().await {
        Ok(_) => {
            session.store = Some(store.clone());
            Resume::Ready(Arc::new(session))
        }
        Err(error) if api::rejected(&error) => {
            store::delete(store).await;
            Resume::SignedOut
        }
        Err(error) => Resume::Offline(error),
    }
}

#[async_trait]
impl ChatService for api::Session {
    fn activity_available(&self, id: &str) -> bool {
        self.allowed(id)
    }
    fn watch_activity(&self, visible: Vec<(String, bool)>) {
        self.watch(visible)
    }
    fn typing(&self, id: &str) {
        self.signal(id)
    }
    async fn plans(&self, chat: &str, section: Section, id: Option<&str>) -> Result<Vec<Plan>> {
        self.load_plans(chat, section, id).await
    }
    async fn update_campus(
        &self,
        school: &str,
        old: &campus::Settings,
        new: campus::Settings,
    ) -> Result<campus::Page> {
        self.save_campus(school, old, new).await
    }
    async fn campus(&self, q: campus::Query) -> Result<Option<campus::Page>> {
        self.directory(q).await
    }
    async fn change_plan(
        &self,
        chat: &str,
        id: Option<&str>,
        change: PlanChange,
    ) -> Result<Option<Plan>> {
        self.submit_plan(chat, id, change).await
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            group_moderation: true,
            send: true,
            like: true,
            images: true,
            edit_profile: true,
        }
    }
    async fn sign_out(&self) {
        if let Some(store) = &self.store {
            store::delete(store).await;
        }
    }
    async fn profile(&self) -> Result<User> {
        let p = self.fetch_profile().await?;
        Ok(User {
            id: p.id,
            name: p.name,
            photo: p.image_url.map(api::original),
        })
    }
    async fn change_sharing(
        &self,
        previous: Option<String>,
    ) -> std::result::Result<Showcase, ShareError> {
        self.toggle_sharing(previous).await
    }
    async fn showcase(&self) -> Result<Showcase> {
        self.read_showcase().await
    }
    async fn save_showcase(&self, patch: ShowcasePatch) -> Result<Showcase> {
        self.write_showcase(patch).await
    }
    async fn update_profile(&self, name: Option<String>, avatar: Option<Bytes>) -> Result<User> {
        let p = self.edit_profile(name, avatar).await?;
        Ok(User {
            id: p.id,
            name: p.name,
            photo: p.image_url.map(api::original),
        })
    }
    async fn conversations(&self) -> Result<Vec<Conversation>> {
        self.list(false).await
    }
    async fn chat_pins(&self) -> Result<Vec<String>> {
        self.fetch_chat_pins().await
    }
    async fn replace_chat_pins(&self, expected: &[String], order: &[String]) -> Result<()> {
        self.write_chat_pins(expected, order).await
    }
    async fn refresh_conversations(&self) -> Result<Vec<Conversation>> {
        self.list(true).await
    }
    async fn discover(&self, q: DiscoveryQuery) -> Result<DiscoveryPage> {
        self.discover_groups(q).await
    }
    async fn join_request_counts(&self) -> Result<Vec<(String, usize)>> {
        self.pending_summary().await
    }
    fn supports_join_decisions(&self) -> bool {
        true
    }
    async fn my_join_requests(&self) -> Result<Vec<Listing>> {
        self.outgoing_requests().await
    }
    async fn cancel_join(&self, id: &str) -> Result<()> {
        self.revoke_request(id).await
    }
    async fn invitation_preview(&self, id: &str, token: &str) -> Result<Listing> {
        self.applicant_preview(id, Some(token)).await
    }
    async fn request_join(
        &self,
        group: &Listing,
        token: Option<&str>,
        answer: &str,
    ) -> Result<JoinStatus> {
        self.submit_request(group, token, answer).await
    }
    async fn discovery_preview(&self, id: &str) -> Result<Listing> {
        self.applicant_preview(id, None).await
    }
    async fn mark_read(&self, id: &str, last: &str) {
        self.remember(id, last).await
    }
    async fn listen(&self, tx: tokio::sync::mpsc::Sender<Live>) {
        // Live updates stop when GroupMe ends the session.
        tokio::select! {
            biased;
            () = self.ended() => {
                let _ = tx.send(Live::SignedOut).await;
            }
            () = self.push_loop(tx.clone()) => {}
        }
    }
    async fn external_thumbnail(&self, url: &str) -> Option<Media> {
        self.thumbnail(url).await
    }
    async fn preview(&self, url: &str) -> Option<LinkPreview> {
        self.fetch_preview(url).await
    }
    fn supports_message_pins(&self) -> bool {
        true
    }
    async fn message_pins(&self, id: &str) -> Result<Vec<PinnedMessage>> {
        self.pinned_messages(id).await
    }
    async fn set_message_pin(&self, id: &str, mid: &str, pin: bool) -> Result<()> {
        self.update_pin(id, mid, pin).await
    }
    async fn directs(&self) -> Result<Vec<Conversation>> {
        self.fetch_directs().await
    }
    async fn direct(&self, u: &User) -> Result<Conversation> {
        self.new_direct(u)
    }
    async fn profile_details(&self, u: &str) -> Result<ProfileDetails> {
        self.viewer_profile(u).await
    }
    fn supports_blocks(&self) -> bool {
        true
    }
    async fn blocked_users(&self) -> Result<Vec<String>> {
        self.blocks().await
    }
    async fn block_between(&self, other: &str) -> Result<bool> {
        self.between(other).await
    }
    async fn set_blocked(&self, other: &str, blocked: bool) -> Result<()> {
        self.change_block(other, blocked).await
    }
    async fn delete(&self, id: &str, mid: &str) -> Result<()> {
        self.erase(id, mid).await
    }
    async fn quote(&self, id: &str, mid: &str) -> Option<Message> {
        self.lookup(id, mid).await
    }
    fn may_precede(&self, target: &str, oldest: &str) -> bool {
        api::newer(oldest, target)
    }
    fn check_live(&self) {
        self.ping()
    }
    async fn mark_all_read(&self, markers: &[(String, String)]) {
        self.remember_many(markers).await
    }
    async fn history(&self, id: &str) -> Result<Vec<Message>> {
        self.fetch_history(id, None).await
    }
    async fn older(&self, id: &str, cursor: &str) -> Result<Vec<Message>> {
        self.fetch_history(id, Some(cursor)).await
    }
    async fn cached_history(&self, id: &str) -> Option<Vec<Message>> {
        self.cached(id).await
    }
    async fn react(&self, id: &str, message: &str, choice: Option<Icon>) -> Result<()> {
        self.change(id, message, choice).await
    }
    fn supports_edits(&self, _direct: bool) -> bool {
        true
    }
    async fn edit_message(&self, id: &str, mid: &str, edit: MessageEdit) -> Result<Message> {
        self.revise(id, mid, edit).await
    }
    fn supports_pins(&self) -> bool {
        true
    }
    async fn send(&self, id: &str, draft: Draft) -> Result<Message> {
        self.publish(id, &draft).await
    }
    async fn send_with_progress(
        &self,
        id: &str,
        draft: Draft,
        progress: Progress,
    ) -> Result<Message> {
        self.publish_tracked(id, &draft, &progress).await
    }
    async fn file_details(&self, id: &str, ids: &[String]) -> Vec<(String, String, u64)> {
        self.documents(id, ids).await.unwrap_or_default()
    }
    async fn download_file(&self, id: &str, file: &str) -> Result<Bytes> {
        self.document(id, file).await
    }
    async fn gallery(&self, id: &str, before: Option<&str>) -> Result<GalleryPage> {
        self.gallery_page(id, before).await
    }
    async fn members(&self, id: &str) -> Result<Vec<User>> {
        Ok(self
            .details(id)
            .await?
            .members
            .into_iter()
            .map(|m| m.user)
            .collect())
    }
    fn supports_former_groups(&self) -> bool {
        true
    }
    async fn former_groups(&self) -> Result<Vec<FormerGroup>> {
        self.departures().await
    }
    async fn rejoin(&self, id: &str) -> Result<Rejoin> {
        self.rejoin_group(id).await
    }
    async fn group_info(&self, id: &str) -> Result<GroupInfo> {
        self.details(id).await
    }
    async fn contacts(&self) -> Result<Vec<User>> {
        self.book().await
    }
    async fn join_requests(&self, id: &str) -> Result<Vec<chat_service::JoinRequest>> {
        self.pending_memberships(id).await
    }
    async fn former(&self, id: &str) -> Result<Vec<Member>> {
        self.inactive(id).await
    }
    fn supports_group_creation(&self) -> bool {
        true
    }
    async fn create_group(&self, group: chat_service::NewGroup) -> Result<CreatedGroup> {
        self.create_owned_group(group).await
    }
    async fn change_group(&self, id: &str, change: GroupChange) -> Result<()> {
        self.manage(id, change).await
    }
    async fn voice_audio(&self, key: &str) -> Result<Bytes> {
        self.download_voice(key).await
    }
    async fn video(&self, key: &str) -> Result<Bytes> {
        self.download(key, true).await
    }
    async fn group_signals(&self, id: &str, change: Option<(Icon, Icon)>) -> Result<GroupSignals> {
        self.signals(id, change).await
    }
    async fn packs(&self) -> Result<Vec<Pack>> {
        self.catalog().await
    }
    fn image_key(&self, source: &str, avatar_px: Option<u32>) -> String {
        api::variant(source, avatar_px)
    }
    fn power_image(&self, pack: u32, index: u32) -> Option<Media> {
        Some(Media::Remote(format!(
            "https://powerups.s3.amazonaws.com/emoji/{pack}/sticker/mdpi/{index}.png"
        )))
    }
    async fn image(&self, key: &str) -> Result<Bytes> {
        self.download(key, false).await
    }
}
impl api::Session {
    async fn list(&self, force: bool) -> Result<Vec<Conversation>> {
        Ok(self
            .groups(force)
            .await?
            .into_iter()
            .map(|g| Conversation {
                peer: None,
                id: g.id,
                name: g.name,
                kind: g.topic.map(Kind::Topic).unwrap_or(Kind::Group {
                    members: g.members_count,
                }),
                avatar: None,
                photo: g.image_url.map(api::original),
                default_reaction: g.like_icon.map(|i| i.icon()).unwrap_or_default(),
                unread: g.unread_count.unwrap_or_default(),
                latest: g.messages.and_then(|s| {
                    let preview = s.preview?;
                    Some(Message {
                        edited: None,
                        source_guid: None,
                        place: None,
                        other_attachment: false,
                        kind: Default::default(),
                        reply: None,
                        links: vec![],
                        voice_notes: vec![],
                        id: s.last_message_id?,
                        timestamp: s.last_message_created_at?,
                        author: User {
                            id: String::new(),
                            name: preview.nickname.unwrap_or_default(),
                            photo: None,
                        },
                        body: preview.text.unwrap_or_else(|| "Attachment".into()),
                        media: None,
                        extra_images: vec![],
                        reactions: vec![],
                        mentions: vec![],
                    })
                }),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use api::tests::session_fixture;
    use store::tests::Memory;

    fn stored(token: Option<&str>) -> (Arc<Memory>, Store) {
        let memory = Arc::new(Memory::default());
        *memory.token.lock().unwrap() = token.map(String::from);
        (memory.clone(), memory)
    }
    const ME: &str = r#"{"response":{"id":"42","name":"Me"}}"#;

    #[tokio::test]
    async fn accepted_token_reopens_and_sign_out_forgets_it() {
        let (memory, store) = stored(Some("fixture"));
        let (session, server) = session_fixture(vec![("users/me", 200, ME)]);
        let Resume::Ready(service) = reopen(&store, |t| {
            assert_eq!(t, "fixture");
            Ok(session)
        })
        .await
        else {
            panic!("expected a reopened session")
        };
        server.join().unwrap();
        assert_eq!(service.profile().await.unwrap().id, "42");
        assert!(memory.token.lock().unwrap().is_some());
        service.sign_out().await;
        assert!(memory.token.lock().unwrap().is_none());
    }

    #[tokio::test]
    async fn rejected_token_is_forgotten() {
        for code in [401, 403] {
            let (memory, store) = stored(Some("fixture"));
            let (session, server) = session_fixture(vec![("users/me", code, "{}")]);
            assert!(matches!(
                reopen(&store, |_| Ok(session)).await,
                Resume::SignedOut
            ));
            server.join().unwrap();
            assert!(memory.token.lock().unwrap().is_none());
        }
    }

    #[tokio::test]
    async fn repeated_rejections_sign_out_and_forget_the_token() {
        let (memory, store) = stored(Some("fixture"));
        let mut routes = vec![("users/me", 401, "{}"); 4];
        // A success resets the streak, so four more rejections are tolerated.
        routes.push(("users/me", 200, ME));
        routes.extend([("groups/1", 401, "{}"); 5]);
        let (mut session, server) = session_fixture(routes);
        session.store = Some(store);
        let service: Service = Arc::new(session);
        for _ in 0..4 {
            assert!(service.profile().await.is_err());
        }
        assert_eq!(service.profile().await.unwrap().id, "42");
        for _ in 0..4 {
            assert!(service.group_info("1").await.is_err());
        }
        assert!(memory.token.lock().unwrap().is_some());
        // The fifth consecutive 401 ends the session.
        assert!(service.group_info("1").await.is_err());
        server.join().unwrap();
        assert!(memory.token.lock().unwrap().is_none());
        // Live updates report it and stop, without connecting to GroupMe.
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        service.listen(tx).await;
        assert!(matches!(rx.recv().await, Some(Live::SignedOut)));
    }

    #[tokio::test]
    async fn outages_keep_the_token_for_a_retry() {
        let (memory, store) = stored(Some("fixture"));
        let (session, server) = session_fixture(vec![("users/me", 503, "{}")]);
        assert!(matches!(
            reopen(&store, |_| Ok(session)).await,
            Resume::Offline(_)
        ));
        server.join().unwrap();
        // Nothing listens on the discard port, so the request cannot connect.
        let unreachable = |t: &str| {
            let mut s = api::Session::new(t)?;
            s.base = "http://127.0.0.1:9/v3".into();
            Ok(s)
        };
        assert!(matches!(
            reopen(&store, unreachable).await,
            Resume::Offline(_)
        ));
        assert_eq!(memory.token.lock().unwrap().as_deref(), Some("fixture"));
    }

    #[tokio::test]
    async fn empty_or_unavailable_store_means_signed_out() {
        let never = |_: &str| -> Result<api::Session> { panic!("no token to open") };
        let (_, store) = stored(None);
        assert!(matches!(reopen(&store, never).await, Resume::SignedOut));
        let broken: Store = Arc::new(Memory {
            broken: true,
            ..Memory::default()
        });
        assert!(matches!(reopen(&broken, never).await, Resume::SignedOut));
    }

    #[tokio::test]
    async fn new_tokens_are_remembered_only_once_verified() {
        let (memory, store) = stored(None);
        let (session, server) = session_fixture(vec![("users/me", 401, "{}")]);
        assert!(
            remember(store.clone(), session, "fixture".into())
                .await
                .is_err()
        );
        server.join().unwrap();
        assert!(memory.token.lock().unwrap().is_none());
        let (session, server) = session_fixture(vec![("users/me", 200, ME)]);
        assert!(remember(store, session, "fixture".into()).await.is_ok());
        server.join().unwrap();
        assert_eq!(memory.token.lock().unwrap().as_deref(), Some("fixture"));
    }
}
