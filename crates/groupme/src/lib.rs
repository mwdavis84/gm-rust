//! GroupMe implementation of the shared contract. This crate has no desktop UI.
mod api;
mod cache;
mod oauth;
use async_trait::async_trait;
use chat_service::*;
use std::sync::Arc;

pub async fn connect() -> Result<Service> {
    let session = oauth::login().await?;
    Ok(Arc::new(session))
}

#[async_trait]
impl ChatService for api::Session {
    async fn plans(&self, chat: &str, section: Section, id: Option<&str>) -> Result<Vec<Plan>> {
        self.load_plans(chat, section, id).await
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
            send: true,
            like: true,
            images: true,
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
    async fn conversations(&self) -> Result<Vec<Conversation>> {
        self.list(false).await
    }
    async fn refresh_conversations(&self) -> Result<Vec<Conversation>> {
        self.list(true).await
    }
    async fn mark_read(&self, id: &str, last: &str) {
        self.remember(id, last).await
    }
    async fn listen(&self, tx: tokio::sync::mpsc::Sender<Live>) {
        self.push_loop(tx).await
    }
    async fn external_thumbnail(&self, url: &str) -> Option<Media> {
        self.thumbnail(url).await
    }
    async fn preview(&self, url: &str) -> Option<LinkPreview> {
        self.fetch_preview(url).await
    }
    async fn directs(&self) -> Result<Vec<Conversation>> {
        self.fetch_directs().await
    }
    async fn direct(&self, u: &User) -> Result<Conversation> {
        self.new_direct(u)
    }
    async fn shared_groups(&self, u: &str) -> Result<Vec<SharedGroup>> {
        self.shared(u).await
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
    async fn group_info(&self, id: &str) -> Result<GroupInfo> {
        self.details(id).await
    }
    async fn contacts(&self) -> Result<Vec<User>> {
        self.book().await
    }
    async fn former(&self, id: &str) -> Result<Vec<Member>> {
        self.inactive(id).await
    }
    async fn change_group(&self, id: &str, change: GroupChange) -> Result<()> {
        self.manage(id, change).await
    }
    async fn video(&self, key: &str) -> Result<Bytes> {
        self.download(key, true).await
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
                kind: Kind::Group {
                    members: g.members_count,
                },
                avatar: None,
                photo: g.image_url.map(api::original),
                default_reaction: g.like_icon.map(|i| i.icon()).unwrap_or_default(),
                unread: g.unread_count.unwrap_or_default(),
                latest: g.messages.and_then(|s| {
                    let preview = s.preview?;
                    Some(Message {
                        source_guid: None,
                        other_attachment: false,
                        kind: Default::default(),
                        reply: None,
                        links: vec![],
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
