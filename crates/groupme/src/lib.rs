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
        Ok(self
            .groups()
            .await?
            .into_iter()
            .map(|g| Conversation {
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
                        id: s.last_message_id?,
                        timestamp: s.last_message_created_at?,
                        author: User {
                            id: String::new(),
                            name: preview.nickname.unwrap_or_default(),
                            photo: None,
                        },
                        body: preview.text?,
                        media: None,
                        extra_images: vec![],
                        reactions: vec![],
                        mentions: vec![],
                    })
                }),
            })
            .collect())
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
    async fn gallery(&self, id: &str, before: Option<&str>) -> Result<GalleryPage> {
        self.gallery_page(id, before).await
    }
    async fn members(&self, id: &str) -> Result<Vec<User>> {
        self.roster(id).await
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
