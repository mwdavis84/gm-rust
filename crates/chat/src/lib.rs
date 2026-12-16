//! UI-independent contract. IDs are opaque and unique within one service session.

use async_trait::async_trait;
use bytes::Bytes;
use std::sync::Arc;

pub type Service = Arc<dyn ChatService>;
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Group { members: Option<usize> },
    Direct,
}

#[derive(Clone)]
pub struct Conversation {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub avatar: Option<&'static [u8]>,
    pub unread: u32,
    pub latest: Option<Message>,
}

#[derive(Clone)]
pub enum Media {
    Illustration(&'static [u8]),
    Rgba {
        width: u32,
        height: u32,
        pixels: Bytes,
    },
}

#[derive(Clone, Default)]
pub struct Draft {
    pub body: String,
    pub media: Option<Media>,
}

#[derive(Clone)]
pub struct Message {
    pub id: String,
    pub author: User,
    pub timestamp: i64,
    pub body: String,
    pub media: Option<Media>,
    pub liked: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Capabilities {
    pub send: bool,
    pub like: bool,
    pub images: bool,
}

/// Each instance is scoped to one signed-in account. History is oldest first.
/// Optional operations fail closed unless the implementation supports them.
#[async_trait]
pub trait ChatService: Send + Sync {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }
    async fn profile(&self) -> Result<User>;
    async fn conversations(&self) -> Result<Vec<Conversation>>;
    async fn history(&self, conversation: &str) -> Result<Vec<Message>>;
    async fn send(&self, _conversation: &str, _draft: Draft) -> Result<Message> {
        Err("Sending is unavailable for this account".into())
    }
    async fn set_liked(
        &self,
        _conversation: &str,
        _message: &str,
        _liked: bool,
    ) -> Result<Message> {
        Err("Likes are unavailable for this account".into())
    }
}
