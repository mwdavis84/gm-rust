//! UI-independent contract. IDs are opaque and unique within one service session.

use async_trait::async_trait;
pub use bytes::Bytes;
use std::sync::Arc;

pub type Service = Arc<dyn ChatService>;
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub id: String,
    pub name: String,
    pub photo: Option<String>,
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
    pub photo: Option<String>,
    pub default_reaction: Icon,
    pub unread: u32,
    pub latest: Option<Message>,
}

#[derive(Clone)]
pub enum Media {
    Remote(String),
    Encoded(String, Bytes),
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
    pub reactions: Vec<Reaction>,
    pub extra_images: Vec<Media>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Unicode(String),
    Power(u32, u32),
}
impl Default for Icon {
    fn default() -> Self {
        Self::Unicode("❤️".into())
    }
}
impl Icon {
    pub fn token(&self) -> String {
        match self {
            Self::Unicode(s) => s.clone(),
            Self::Power(p, i) => format!(":gm_{p}_{i}:"),
        }
    }
    pub fn parse_token(s: &str) -> Option<Self> {
        let (p, i) = s.strip_prefix(":gm_")?.strip_suffix(':')?.split_once('_')?;
        Some(Self::Power(p.parse().ok()?, i.parse().ok()?))
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Reaction {
    pub icon: Icon,
    pub count: usize,
    pub mine: bool,
}
pub fn replace_reaction(items: &mut Vec<Reaction>, next: Option<Icon>) {
    for item in items.iter_mut().filter(|r| r.mine) {
        item.mine = false;
        item.count = item.count.saturating_sub(1);
    }
    items.retain(|r| r.count > 0);
    if let Some(icon) = next {
        if let Some(item) = items.iter_mut().find(|r| r.icon == icon) {
            item.count += 1;
            item.mine = true;
        } else {
            items.push(Reaction {
                icon,
                count: 1,
                mine: true,
            });
        }
    }
}
#[derive(Clone)]
pub struct Pack {
    pub id: u32,
    pub name: String,
    pub labels: Vec<String>,
}

pub const PAGE: usize = 40;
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
    async fn older(&self, _conversation: &str, _before: &str) -> Result<Vec<Message>> {
        Ok(vec![])
    }
    async fn cached_history(&self, _conversation: &str) -> Option<Vec<Message>> {
        None
    }
    async fn react(
        &self,
        _conversation: &str,
        _message: &str,
        _choice: Option<Icon>,
    ) -> Result<()> {
        Err("Reactions unavailable".into())
    }
    async fn packs(&self) -> Result<Vec<Pack>> {
        Ok(vec![])
    }
    // Resolve asset identity before scheduling so every view can share the same job.
    fn image_key(&self, source: &str, _avatar_px: Option<u32>) -> String {
        source.to_owned()
    }
    fn power_image(&self, _pack: u32, _index: u32) -> Option<Media> {
        None
    }
    async fn image(&self, _key: &str) -> Result<Bytes> {
        Err("Image unavailable".into())
    }
}
