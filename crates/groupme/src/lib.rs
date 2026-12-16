//! GroupMe implementation of the shared contract. This crate has no desktop UI.
mod api;
mod oauth;
use async_trait::async_trait;
use chat_service::{ChatService, Conversation, Kind, Message, Result, Service, User};
use std::sync::Arc;

pub async fn connect() -> Result<Service> {
    let session = tokio::task::spawn_blocking(oauth::login)
        .await
        .map_err(|_| "Login failed")??;
    Ok(Arc::new(session))
}

#[async_trait]
impl ChatService for api::Session {
    async fn profile(&self) -> Result<User> {
        let p = self.fetch_profile().await?;
        Ok(User {
            id: p.id,
            name: p.name,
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
                kind: Kind::Group { members: None },
                avatar: None,
                unread: 0,
                latest: None,
            })
            .collect())
    }
    async fn history(&self, id: &str) -> Result<Vec<Message>> {
        Ok(self
            .fetch_history(id)
            .await?
            .into_iter()
            .map(|p| {
                let mut body = p.text.unwrap_or_default();
                for item in p.attachments {
                    body.push_str(&format!(" [{}]", item.kind));
                }
                Message {
                    id: p.id,
                    author: User {
                        id: p.user_id.or(p.sender_id).unwrap_or_default(),
                        name: p.name.unwrap_or_else(|| "GroupMe".into()),
                    },
                    timestamp: p.created_at as i64,
                    body,
                    media: None,
                    liked: false,
                }
            })
            .collect())
    }
}
