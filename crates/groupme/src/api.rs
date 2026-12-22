mod auth;
mod blocks;
mod direct;
mod discovery;
mod edits;
mod files;
mod showcase;

mod campus;
mod downloads;
mod inbox;
mod management;
mod media;
mod message_pins;
mod messages;
mod plans;
mod previews;
mod push;
mod send;
mod topics;
mod video;
use crate::cache::{Cache, DAY};
use auth::Authed;
use chat_service::{
    Bytes, Draft, GALLERY_PAGE, GalleryItem, GalleryPage, Icon, MAX_IMAGES, Media, Mention,
    Message, Pack, Reaction, User,
};
pub use downloads::{original, variant};
use reqwest::{Client, header::HeaderValue};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

#[derive(Deserialize)]
struct Response<T> {
    response: T,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub image_url: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Group {
    pub children_count: Option<usize>,
    #[serde(skip)]
    pub topic: Option<chat_service::Topic>,
    pub id: String,
    pub name: String,
    pub image_url: Option<String>,
    pub members_count: Option<usize>,
    pub last_read_message_id: Option<String>,
    pub unread_count: Option<u32>,
    pub like_icon: Option<WireIcon>,
    pub messages: Option<Summary>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Summary {
    pub count: Option<u64>,
    pub last_message_id: Option<String>,
    pub last_message_created_at: Option<i64>,
    pub preview: Option<Preview>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "WirePreview")]
pub struct Preview {
    pub nickname: Option<String>,
    pub text: Option<String>,
}
#[derive(Deserialize)]
struct WirePreview {
    nickname: Option<String>,
    text: Option<String>,
    attachments: Option<Vec<Value>>,
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct WireIcon {
    #[serde(rename = "type", default)]
    kind: String,
    code: Option<String>,
    #[serde(default, deserialize_with = "optional_number")]
    pack_id: Option<u32>,
    #[serde(default, deserialize_with = "optional_number")]
    pack_index: Option<u32>,
}
fn optional_number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .and_then(|s| s.parse().ok())
        .or_else(|| v.as_u64().and_then(|n| n.try_into().ok())))
}
impl WireIcon {
    pub fn icon(&self) -> Icon {
        if self.kind == "emoji"
            && let (Some(p), Some(i)) = (self.pack_id, self.pack_index)
        {
            return Icon::Power(p, i);
        }
        self.code
            .as_ref()
            .filter(|s| !s.is_empty())
            .map(|s| Icon::Unicode(s.clone()))
            .unwrap_or_default()
    }
}
#[derive(Serialize, Deserialize)]
struct WireReaction {
    #[serde(flatten)]
    icon: WireIcon,
    #[serde(default)]
    user_ids: Vec<String>,
}
#[derive(Serialize, Deserialize)]
pub struct Post {
    #[serde(default, deserialize_with = "string_value")]
    source_guid: Option<String>,
    updated_at: Option<Value>,
    edited_at: Option<Value>,
    system: Option<bool>,
    deleted_at: Option<Value>,
    event: Option<Value>,
    pub id: String,
    pub sender_id: Option<String>,
    pub name: Option<String>,
    pub user_id: Option<String>,
    pub avatar_url: Option<String>,
    pub text: Option<String>,
    pub created_at: i64,
    pub gallery_ts: Option<String>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    favorited_by: Vec<String>,
    reactions: Option<Vec<WireReaction>>,
}
#[derive(Serialize, Deserialize)]
pub struct Attachment {
    #[serde(rename = "type")]
    pub kind: String,
    lat: Option<Value>,
    lng: Option<Value>,
    file_id: Option<String>,
    #[serde(alias = "file_name", alias = "filename")]
    name: Option<String>,
    #[serde(alias = "file_size", alias = "filesize")]
    size: Option<Value>,
    event_id: Option<Value>,
    poll_id: Option<Value>,
    reply_id: Option<String>,
    base_reply_id: Option<String>,
    #[serde(default, deserialize_with = "string_value")]
    url: Option<String>,
    #[serde(default, deserialize_with = "string_value")]
    transcript_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    peaks: Option<Value>,
    preview_url: Option<String>,
    #[serde(default, deserialize_with = "string_value")]
    title: Option<String>,
    #[serde(default, deserialize_with = "string_value")]
    description: Option<String>,
    placeholder: Option<String>,
    loci: Option<Vec<[usize; 2]>>,
    user_ids: Option<Vec<String>>,
    charmap: Option<Vec<[u32; 2]>>,
}
fn string_value<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(Value::deserialize(d)?.as_str().map(str::to_owned))
}
#[derive(Deserialize)]
struct History {
    message_request: Option<Value>,
    #[serde(alias = "direct_messages")]
    messages: Vec<Post>,
}

pub(crate) fn newer(a: &str, b: &str) -> bool {
    matches!((a.parse::<u128>(),b.parse::<u128>()),(Ok(x),Ok(y)) if x>y)
}
fn numeric(id: &str) -> Result<(), String> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Invalid GroupMe identifier".into());
    }
    Ok(())
}
fn adjust_unread(
    local: Option<&(String, Option<u64>)>,
    head: &str,
    count: Option<u64>,
    remote: Option<&str>,
    server: Option<u32>,
) -> u32 {
    if let Some((last, baseline)) = local {
        if head == last || newer(last, head) {
            return 0;
        }
        if remote.is_none_or(|r| newer(last, r))
            && let (Some(n), Some(b)) = (count, baseline)
        {
            let delta = n.saturating_sub(*b).min(u32::MAX as u64) as u32;
            return delta.min(server.unwrap_or(delta));
        }
    }
    server.unwrap_or_default()
}
#[derive(Default)]
struct Account {
    activity: push::Hub,
    unauthorized: auth::Unauthorized,
    dm_keys: std::sync::RwLock<std::collections::HashMap<String, String>>,
    health: tokio::sync::Notify,
    user_id: OnceLock<String>,
    profile: tokio::sync::Mutex<Option<Profile>>,
    cache: OnceLock<Cache>,
    counts: std::sync::RwLock<std::collections::HashMap<String, (String, u64)>>,
    reads: tokio::sync::Mutex<std::collections::HashMap<String, (String, Option<u64>)>>,
    defaults: std::sync::RwLock<std::collections::HashMap<String, Icon>>,
}
// The token stays in memory. Never derive Debug for credential-bearing objects.
#[derive(Clone)]
pub struct Session {
    account: Arc<Account>,
    http: Client,
    token: HeaderValue,
    pub(crate) base: String,
    pictures: String,
    /// Where a remembered sign-in is kept, if this session should be remembered.
    pub(crate) store: Option<crate::store::Store>,
}

/// The error `get` reports for an unsuccessful status.
fn http_error(status: u16) -> String {
    format!("GroupMe returned HTTP {status}")
}

/// Whether an error from `get` means GroupMe refused the access token.
pub(crate) fn rejected(error: &str) -> bool {
    error == http_error(401) || error == http_error(403)
}

impl Session {
    pub(crate) fn new(token: &str) -> Result<Self, String> {
        let mut token = HeaderValue::from_str(token).map_err(|_| "Invalid access token")?;
        token.set_sensitive(true);
        let http = Client::builder()
            .user_agent(concat!("CrabMe/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|_| "Unable to initialize HTTPS")?;
        Ok(Self {
            account: Default::default(),
            http,
            token,
            base: "https://api.groupme.com/v3".into(),
            pictures: "https://image.groupme.com/pictures".into(),
            store: None,
        })
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>, String> {
        let response = self
            .http
            .get(format!("{}/{path}", self.base))
            .header("X-Access-Token", self.token.clone())
            .authed(self)
            .await
            .map_err(|_| "Could not reach GroupMe")?;
        if matches!(response.status().as_u16(), 304 | 204) {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(http_error(response.status().as_u16()));
        }
        response
            .json::<Response<T>>()
            .await
            .map(|r| Some(r.response))
            .map_err(|_| "Unexpected response from GroupMe".into())
    }
}
#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod payload_tests {
    use super::*;

    #[test]
    fn accepts_image_only_and_system_posts() {
        let fixture = r#"{"response":{"messages":[{"id":"example","created_at":123,"text":null,"attachments":[{"type":"image"}]}, {"id":"example","created_at":124,"system":true,"text":"Welcome"}]}}"#;
        let history = serde_json::from_str::<Response<History>>(fixture)
            .unwrap()
            .response;
        assert_eq!(history.messages[0].attachments[0].kind, "image");
        assert!(history.messages[1].user_id.is_none());
    }
}
