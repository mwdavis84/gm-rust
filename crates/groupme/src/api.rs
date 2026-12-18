mod auth;
mod direct;
mod files;

mod campus;
mod management;
mod plans;
mod previews;
mod push;
mod video;
use crate::cache::{Cache, DAY};
use auth::Authed;
use chat_service::{
    Bytes, Draft, GALLERY_PAGE, GalleryItem, GalleryPage, Icon, MAX_IMAGES, Media, Mention,
    Message, Pack, Reaction, User,
};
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
pub struct Preview {
    pub nickname: Option<String>,
    pub text: Option<String>,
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
    file_id: Option<String>,
    #[serde(alias = "file_name", alias = "filename")]
    name: Option<String>,
    #[serde(alias = "file_size", alias = "filesize")]
    size: Option<Value>,
    event_id: Option<Value>,
    poll_id: Option<Value>,
    reply_id: Option<String>,
    base_reply_id: Option<String>,
    url: Option<String>,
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
impl Post {
    pub fn message(self, me: &str, default: &Icon) -> Message {
        use chat_service::MessageKind as K;
        let mut body = self.text.unwrap_or_default();
        let event = self.event.unwrap_or_default();
        let system = event["type"] == "message.deleted"
            || self.system == Some(true)
            || self.user_id.as_deref() == Some("system")
            || self.sender_id.as_deref() == Some("system");
        let kind = if self.deleted_at.is_some() {
            K::Deleted
        } else if let Some(key) = plans::reference(&event, &self.attachments) {
            if event["type"]
                .as_str()
                .is_some_and(|t| t.starts_with("calendar.event.user."))
            {
                K::PlanNotice(key)
            } else {
                K::Plan(key)
            }
        } else if system {
            match event["type"].as_str() {
                Some("message.deleted") => K::Deletion(
                    event["data"]["message_id"]
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| event["data"]["message_id"].as_u64().map(|n| n.to_string()))
                        .unwrap_or_default(),
                ),
                Some(
                    "membership.announce.added"
                    | "membership.announce.joined"
                    | "membership.announce.rejoined",
                ) => K::Joined,
                Some("membership.notifications.exited") => K::Left,
                Some("membership.notifications.removed") => K::Removed,
                _ if body.to_ascii_lowercase().contains("deleted a message")
                    || body.to_ascii_lowercase().contains("message was deleted") =>
                {
                    K::Deletion(String::new())
                }
                _ if body.ends_with(" joined the group")
                    || body.ends_with(" joined the group.") =>
                {
                    K::Joined
                }
                _ if body.ends_with(" left the group") || body.ends_with(" left the group.") => {
                    K::Left
                }
                _ => K::System,
            }
        } else {
            K::Normal
        };
        let mut images = vec![];
        let mut other_attachment = false;
        let mut links = vec![];
        let mut reply = None;
        let mut mentions = vec![];
        for item in self.attachments.iter().filter(|a| a.kind == "mentions") {
            if let (Some(users), Some(loci)) = (&item.user_ids, &item.loci) {
                for (id, &[start, len]) in users.iter().zip(loci) {
                    if let Some(range) = unpack_locus(&body, start, len) {
                        mentions.push(Mention {
                            user_id: id.clone(),
                            range,
                        });
                    }
                }
            }
        }
        for item in self.attachments {
            match item.kind.as_str() {
                "image" if item.url.is_some() || item.preview_url.is_some() => images.push(
                    Media::Remote(original(item.url.or(item.preview_url).unwrap())),
                ),
                "video" if item.url.is_some() => images.push(Media::Video {
                    url: item.url.unwrap(),
                    preview: item.preview_url,
                }),
                "file" if item.file_id.is_some() => images.push(Media::File {
                    source: chat_service::FileSource::Remote(item.file_id.unwrap()),
                    name: item
                        .name
                        .or(item.title)
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| "Attachment".into()),
                    size: item
                        .size
                        .and_then(|n| n.as_u64().or_else(|| n.as_str()?.parse().ok()))
                        .unwrap_or(0),
                }),
                "emoji" => {
                    let marker = item
                        .placeholder
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "�".into());
                    let mut codes = item.charmap.unwrap_or_default().into_iter();
                    let mut start = 0;
                    while let Some(pos) = body[start..].find(&marker) {
                        let Some([p, i]) = codes.next() else { break };
                        let at = start + pos;
                        let end = at + marker.len();
                        let token = Icon::Power(p, i).token();
                        let change = token.len() as isize - marker.len() as isize;
                        mentions.retain_mut(|m| {
                            if m.range.start >= end {
                                m.range = m.range.start.saturating_add_signed(change)
                                    ..m.range.end.saturating_add_signed(change);
                            } else if m.range.end > at {
                                return false;
                            }
                            true
                        });
                        body.replace_range(at..end, &token);
                        start = at + token.len();
                    }
                }
                "inline_downloader" | "link_preview" | "url" | "link" => {
                    if let Some(url) = item.url {
                        links.push(chat_service::LinkPreview {
                            external_thumbnail: None,
                            url,
                            title: item.title.unwrap_or_default(),
                            description: item.description.unwrap_or_default(),
                            image: item.preview_url.map(Media::Remote),
                        })
                    }
                }
                "reply" => {
                    if let Some(id) = item.reply_id {
                        reply = Some(chat_service::Reply {
                            base: item.base_reply_id.unwrap_or_else(|| id.clone()),
                            id,
                            ..Default::default()
                        })
                    }
                }
                "mentions" => {}
                _ => {
                    other_attachment = true;
                    body.push_str(&format!(" [{}]", item.kind))
                }
            }
        }
        video::hide_duplicate_links(&images, &mut body, &mut links, &mut mentions);
        let mut seen = std::collections::HashSet::new();
        let mut reactions: Vec<Reaction> = vec![];
        let mut add = |icon: Icon, users: Vec<String>| {
            for id in users {
                if !seen.insert(id.clone()) {
                    continue;
                }
                if let Some(r) = reactions.iter_mut().find(|r| r.icon == icon) {
                    r.count += 1;
                    r.mine |= id == me;
                    r.users.push(id);
                } else {
                    reactions.push(Reaction {
                        icon: icon.clone(),
                        count: 1,
                        mine: id == me,
                        users: vec![id],
                    });
                }
            }
        };
        for r in self.reactions.unwrap_or_default() {
            add(r.icon.icon(), r.user_ids);
        }
        add(default.clone(), self.favorited_by);
        let mut images = images.into_iter();
        let mut message = Message {
            source_guid: self.source_guid,
            other_attachment,
            kind,
            reply,
            links,
            id: self.id,
            author: User {
                id: self.user_id.or(self.sender_id).unwrap_or_default(),
                name: self.name.unwrap_or_else(|| "GroupMe".into()),
                photo: self.avatar_url.map(original),
            },
            timestamp: self.created_at,
            body,
            media: images.next(),
            extra_images: images.collect(),
            reactions,
            mentions,
        };
        if message.kind == K::Deleted {
            message.tombstone()
        }
        message
    }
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
fn offset_in(text: &str, units: usize) -> Option<usize> {
    let mut used = 0;
    for (i, c) in text.char_indices() {
        if used == units {
            return Some(i);
        }
        used += c.len_utf16();
    }
    (used == units).then_some(text.len())
}
fn unpack_locus(text: &str, start: usize, len: usize) -> Option<std::ops::Range<usize>> {
    let end = start.checked_add(len)?;
    let utf16 = offset_in(text, start)
        .zip(offset_in(text, end))
        .map(|(a, b)| a..b);
    // Some clients count Unicode scalars instead of UTF-16 units.
    let scalar = |n| {
        text.char_indices()
            .map(|(i, _)| i)
            .chain([text.len()])
            .nth(n)
    };
    if !utf16
        .as_ref()
        .is_some_and(|r| text[r.clone()].starts_with('@'))
        && let Some((a, b)) = scalar(start).zip(scalar(end))
        && text[a..b].starts_with('@')
    {
        return Some(a..b);
    }
    utf16
}
fn encode_body(body: &str) -> (String, Vec<[u32; 2]>) {
    let mut text = String::new();
    let mut codes = vec![];
    let mut tail = body;
    while let Some((head, rest)) = tail.split_once(":gm_") {
        text.push_str(head);
        if let Some((code, left)) = rest.split_once(':')
            && let Some(Icon::Power(p, i)) = Icon::parse_token(&format!(":gm_{code}:"))
        {
            text.push('�');
            codes.push([p, i]);
            tail = left;
        } else {
            text.push_str(":gm_");
            tail = rest;
        }
    }
    text.push_str(tail);
    (text, codes)
}
fn outgoing(draft: &Draft) -> Result<Value, String> {
    let body = &draft.body;
    let (text, codes) = encode_body(body);
    if draft.images.len() > MAX_IMAGES {
        return Err("Choose up to 10 attachments.".into());
    }
    if (text.trim().is_empty() && draft.images.is_empty()) || text.chars().count() > 1000 {
        return Err("Add text or attachments, up to 1,000 characters.".into());
    }
    let mut guid = [0u8; 16];
    getrandom::fill(&mut guid).map_err(|_| "Could not create a message ID")?;
    let mut attachments = vec![];
    if let Some(reply) = &draft.reply {
        numeric(&reply.id)?;
        numeric(&reply.base)?;
        attachments.push(json!({"type":"reply","reply_id":reply.id,"base_reply_id":reply.base}));
    }
    if !codes.is_empty() {
        attachments.push(json!({"type":"emoji","placeholder":"�","charmap":codes}));
    }
    if !draft.mentions.is_empty() {
        let mut users = vec![];
        let mut loci = vec![];
        for m in &draft.mentions {
            numeric(&m.user_id)?;
            let label = body
                .get(m.range.clone())
                .filter(|s| s.starts_with('@'))
                .ok_or("Invalid mention")?;
            let offset = encode_body(&body[..m.range.start]).0.encode_utf16().count();
            users.push(&m.user_id);
            loci.push([offset, label.encode_utf16().count()]);
        }
        attachments.push(json!({"type":"mentions","user_ids":users,"loci":loci}));
    }
    Ok(
        json!({"message":{"text":text,"source_guid":format!("{:032x}",u128::from_le_bytes(guid)),"attachments":attachments}}),
    )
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

    async fn fetch_groups(&self) -> Result<Vec<Group>, String> {
        let mut all = Vec::new();
        for page in 1..=100 {
            let batch: Vec<Group> = self
                .get::<Vec<Group>>(&format!(
                    "groups?omit=memberships&page={page}&per_page=50&include=unread_count"
                ))
                .await?
                .unwrap_or_default();
            let count = all.len();
            for group in batch {
                if !all.iter().any(|g: &Group| g.id == group.id) {
                    all.push(group);
                }
            }
            if all.len() == count {
                break;
            }
        }
        Ok(all)
    }

    pub async fn fetch_profile(&self) -> Result<Profile, String> {
        let mut profile = self.account.profile.lock().await;
        if let Some(me) = profile.as_ref() {
            return Ok(me.clone());
        }
        let me: Profile = self.get("users/me").await?.ok_or("No profile returned")?;
        if self.base == "https://api.groupme.com/v3"
            && let Some(cache) = Cache::open(&me.id).await
        {
            cache.save("profile", &me).await;
            *self.account.reads.lock().await = cache
                .json("read-markers", u64::MAX)
                .await
                .unwrap_or_default();
            let _ = self.account.cache.set(cache);
        }
        let _ = self.account.user_id.set(me.id.clone());
        *profile = Some(me.clone());
        Ok(me)
    }

    pub async fn edit_profile(
        &self,
        name: Option<String>,
        avatar: Option<Bytes>,
    ) -> Result<Profile, String> {
        let mut profile = self.account.profile.lock().await;
        let me = profile.as_ref().ok_or("Sign in first")?;
        let mut body = json!({});
        if let Some(name) = name {
            if name.split_whitespace().count() < 2 {
                return Err("Enter a first and last name.".into());
            }
            body["name"] = json!(name.trim());
        }
        if let Some(bytes) = avatar {
            body["avatar_url"] = json!(self.upload(&bytes).await?);
        }
        if body == json!({}) {
            return Ok(me.clone());
        }
        let response = self
            .post(&me.id, "users/update".into(), Some(body.clone()))
            .await?;
        let saved = response
            .json::<Response<Profile>>()
            .await
            .map_err(|_| "Could not confirm the account profile update.")?
            .response;
        if saved.id != me.id
            || saved.name.trim().is_empty()
            || (body.get("avatar_url").is_some()
                && saved.image_url.as_deref().is_none_or(str::is_empty))
        {
            return Err("Could not verify the updated profile.".into());
        }
        if let Some(cache) = self.account.cache.get() {
            cache.save("profile", &saved).await;
        }
        *profile = Some(saved.clone());
        Ok(saved)
    }

    fn advance_count(&self, id: &str, message: &str) {
        let mut counts = self.account.counts.write().unwrap();
        if let Some((head, n)) = counts.get_mut(id)
            && newer(message, head)
        {
            *head = message.to_owned();
            *n = n.saturating_add(1);
        }
    }
    pub async fn remember(&self, id: &str, last: &str) {
        self.remember_many(&[(id.into(), last.into())]).await
    }
    pub async fn remember_many(&self, markers: &[(String, String)]) {
        let mut reads = self.account.reads.lock().await;
        for (id, last) in markers {
            let count = self
                .account
                .counts
                .read()
                .unwrap()
                .get(id)
                .filter(|(head, _)| head == last)
                .map(|(_, n)| *n);
            if let Some((old, old_count)) = reads.get(id)
                && (old == last && (old_count.is_some() || count.is_none()) || newer(old, last))
            {
                continue;
            }
            reads.insert(id.to_owned(), (last.to_owned(), count));
        }
        if let Some(cache) = self.account.cache.get() {
            cache.save("read-markers", &*reads).await
        }
    }
    pub async fn groups(&self, force: bool) -> Result<Vec<Group>, String> {
        let cache = self.account.cache.get();
        let mut groups = if !force
            && let Some(cache) = cache
            && let Some(groups) = cache.json::<Vec<Group>>("groups", 120).await
        {
            groups
        } else {
            let groups = self.fetch_groups().await?;
            if let Some(cache) = cache {
                cache.save("groups", &groups).await;
            }
            groups
        };
        let reads = self.account.reads.lock().await;
        let mut counts = self.account.counts.write().unwrap();
        for g in &mut groups {
            if let Some(summary) = &g.messages
                && let Some(head) = &summary.last_message_id
            {
                if let Some(count) = summary.count {
                    counts.insert(g.id.clone(), (head.clone(), count));
                }
                g.unread_count = Some(adjust_unread(
                    reads.get(&g.id),
                    head,
                    summary.count,
                    g.last_read_message_id.as_deref(),
                    g.unread_count,
                ));
            }
        }
        let mut defs = self.account.defaults.write().unwrap();
        for g in &groups {
            defs.insert(
                g.id.clone(),
                g.like_icon.as_ref().map(WireIcon::icon).unwrap_or_default(),
            );
        }
        Ok(groups)
    }
    pub fn convert(&self, id: &str, posts: Vec<Post>) -> Vec<Message> {
        let default = self
            .account
            .defaults
            .read()
            .unwrap()
            .get(id)
            .cloned()
            .unwrap_or_default();
        let me = self
            .account
            .user_id
            .get()
            .map(String::as_str)
            .unwrap_or_default();
        posts.into_iter().map(|p| p.message(me, &default)).collect()
    }
    pub async fn cached(&self, id: &str) -> Option<Vec<Message>> {
        let posts = self
            .account
            .cache
            .get()?
            .json(&format!("history/{id}"), DAY)
            .await?;
        Some(self.convert(id, posts))
    }
    pub async fn fetch_history(
        &self,
        id: &str,
        before: Option<&str>,
    ) -> Result<Vec<Message>, String> {
        let mut path = self.history_path(id, chat_service::PAGE)?;
        if let Some(cursor) = before {
            numeric(cursor)?;
            path.push_str(&format!("&before_id={cursor}"));
        }
        let mut posts = self
            .get::<History>(&path)
            .await?
            .map(|h| {
                if h.message_request.is_some() {
                    self.block_request(id);
                }
                h.messages
            })
            .unwrap_or_default();
        posts.reverse();
        if before.is_none()
            && let Some(c) = self.account.cache.get()
        {
            c.save(&format!("history/{id}"), &posts).await;
        }
        Ok(self.convert(id, posts))
    }
    async fn post(
        &self,
        id: &str,
        path: String,
        body: Option<Value>,
    ) -> Result<reqwest::Response, String> {
        self.conversation_key(id)?;
        let mut req = self
            .http
            .post(format!("{}/{path}", self.base))
            .header("X-Access-Token", self.token.clone());
        if let Some(v) = body {
            req = req.json(&v);
        }
        let res = req
            .authed(self)
            .await
            .map_err(|_| "Unable to confirm write. Refresh before retrying.")?;
        if !res.status().is_success() {
            return Err(format!("GroupMe returned HTTP {}", res.status().as_u16()));
        }
        if let Some(cache) = self.account.cache.get() {
            cache.invalidate(&format!("history/{id}")).await;
            cache.invalidate("groups").await;
        }
        Ok(res)
    }
    pub async fn change(
        &self,
        id: &str,
        message: &str,
        choice: Option<Icon>,
    ) -> Result<(), String> {
        numeric(message)?;
        let action = if choice.is_some() { "like" } else { "unlike" };
        let default = self
            .account
            .defaults
            .read()
            .unwrap()
            .get(id)
            .cloned()
            .unwrap_or_default();
        let body = choice.filter(|i| *i != default).map(|i| {
            let icon = match i {
                Icon::Unicode(code) => json!({"type":"unicode","code":code}),
                Icon::Power(p, n) => json!({"type":"emoji","pack_id":p,"pack_index":n}),
            };
            json!({"like_icon":icon})
        });
        let key = self.conversation_key(id)?;
        self.post(id, format!("messages/{key}/{message}/{action}"), body)
            .await?;
        Ok(())
    }
    pub async fn gallery_page(
        &self,
        id: &str,
        before: Option<&str>,
    ) -> Result<GalleryPage, String> {
        let key = self.conversation_key(id)?;
        let mut path = format!("conversations/{key}/gallery?acceptFiles=1&limit={GALLERY_PAGE}");
        if let Some(ts) = before {
            path.push_str("&before=");
            path.extend(url::form_urlencoded::byte_serialize(ts.as_bytes()));
        }
        let Some(page) = self.get::<History>(&path).await? else {
            return Ok(GalleryPage::default());
        };
        let next = page
            .messages
            .last()
            .and_then(|p| p.gallery_ts.clone())
            .filter(|s| Some(s.as_str()) != before);
        let mut items = Vec::new();
        for m in self.convert(id, page.messages) {
            let m = Arc::new(m);
            for (j, image) in m.media.iter().chain(&m.extra_images).enumerate() {
                items.push(GalleryItem {
                    id: format!("{}/{j}", m.id),
                    image: image.clone(),
                    message: Some(m.clone()),
                });
            }
        }
        Ok(GalleryPage {
            items,
            before: next,
        })
    }
    async fn upload(&self, bytes: &Bytes) -> Result<String, String> {
        self.upload_progress(bytes, &Default::default(), 0).await
    }
    async fn upload_progress(
        &self,
        bytes: &Bytes,
        progress: &chat_service::Progress,
        index: usize,
    ) -> Result<String, String> {
        if bytes.len() > chat_service::MAX_IMAGE_BYTES {
            return Err("Image exceeds 25 MiB".into());
        }
        let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if bytes.starts_with(b"GIF8") {
            "image/gif"
        } else if bytes.starts_with(&[255, 216, 255]) {
            "image/jpeg"
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            "image/webp"
        } else {
            return Err("Unsupported picture format".into());
        };
        let send = |kind: &'static str| {
            self.http
                .post(&self.pictures)
                .header("X-Access-Token", self.token.clone())
                .header("Content-Type", kind)
                .body(files::stream(bytes, progress, index))
                .timeout(Duration::from_secs(180))
                .authed(self)
        };
        let mut r = send(mime).await.map_err(|_| "Image upload failed")?;
        // Legacy pictures service sometimes accepts only the JPEG header,
        // even for a GIF or PNG. Keep the original image payload intact.
        if matches!(r.status().as_u16(), 400 | 415) && mime != "image/jpeg" {
            r = send("image/jpeg")
                .await
                .map_err(|_| "Image upload failed")?;
        }
        if !r.status().is_success() {
            return Err(format!(
                "Image upload returned HTTP {}",
                r.status().as_u16()
            ));
        }
        let data = r
            .json::<Value>()
            .await
            .map_err(|_| "Invalid picture response")?;
        let v = &data["payload"];
        v["picture_url"]
            .as_str()
            .or_else(|| v["url"].as_str())
            .filter(|s| s.starts_with("https://"))
            .map(str::to_owned)
            .ok_or_else(|| "Picture URL missing".into())
    }
    pub async fn publish(&self, id: &str, draft: &Draft) -> Result<Message, String> {
        self.publish_tracked(id, draft, &Default::default()).await
    }
    pub(crate) async fn publish_tracked(
        &self,
        id: &str,
        draft: &Draft,
        progress: &chat_service::Progress,
    ) -> Result<Message, String> {
        #[derive(Deserialize)]
        struct Sent {
            #[serde(alias = "direct_message")]
            message: Post,
        }
        let conversation = self.conversation_key(id)?;
        let mut payload = outgoing(draft)?;
        if let Some(guid) = payload["message"]["source_guid"].as_str() {
            progress.set_guid(guid.to_owned());
        }
        for (index, m) in draft.images.iter().enumerate() {
            let attachment = match m {
                Media::Encoded(_, data) => {
                    json!({"type":"image","url":self.upload_progress(data,progress,index).await?})
                }
                Media::Clip(data, _) => {
                    self.upload_clip(&conversation, data, progress, index)
                        .await?
                }
                Media::File {
                    name,
                    source: chat_service::FileSource::Local(data),
                    ..
                } => {
                    self.upload_document(&conversation, name, data, progress, index)
                        .await?
                }
                _ => return Err("Use an attached photo or video.".into()),
            };
            payload["message"]["attachments"]
                .as_array_mut()
                .unwrap()
                .push(attachment);
            progress.finish(index);
        }
        let path = if let Some(peer) = id.strip_prefix("dm:") {
            let mut direct = payload["message"].take();
            direct["recipient_id"] = json!(peer);
            payload = json!({"direct_message":direct});
            "direct_messages".into()
        } else {
            format!("groups/{id}/messages")
        };
        let r = self.post(id, path, Some(payload)).await?;
        let sent = r
            .json::<Response<Sent>>()
            .await
            .map_err(|_| "Sent. Refresh to see your message.")?;
        self.advance_count(id, &sent.response.message.id);
        Ok(self.convert(id, vec![sent.response.message]).remove(0))
    }
    pub async fn catalog(&self) -> Result<Vec<Pack>, String> {
        let cache = self.account.cache.get();
        let data = if let Some(c) = cache
            && let Some(data) = c.json("catalog", DAY).await
        {
            data
        } else {
            let data = self
                .http
                .get("https://powerup.groupme.com/powerups")
                .header("X-Access-Token", self.token.clone())
                .authed(self)
                .await
                .map_err(|_| "Cannot load PowerUps")?
                .error_for_status()
                .map_err(|_| "PowerUps unavailable")?
                .json::<Value>()
                .await
                .map_err(|_| "Invalid catalog")?;
            if let Some(c) = cache {
                c.save("catalog", &data).await;
            }
            data
        };
        let packs = data["powerups"]
            .as_array()
            .ok_or("Invalid PowerUps")?
            .iter()
            .filter_map(|p| {
                let meta = &p["meta"];
                let labels: Vec<_> = meta["transliterations"]
                    .as_array()?
                    .iter()
                    .map(|v| v.as_str().unwrap_or("Emoji").to_owned())
                    .collect();
                (!labels.is_empty()).then_some(Pack {
                    cover: meta["icon"]
                        .as_array()
                        .and_then(|a| a.iter().find_map(|v| v["image_url"].as_str()))
                        .map(str::to_owned),
                    id: meta["pack_id"].as_u64()? as u32,
                    name: p["name"].as_str()?.to_owned(),
                    labels,
                })
            })
            .collect();
        Ok(packs)
    }
    pub async fn download(&self, key: &str, video: bool) -> Result<Bytes, String> {
        let url = url::Url::parse(key).map_err(|_| "Invalid image URL")?;
        if video
            && !matches!(
                url.host_str(),
                Some(
                    "v.groupme.com"
                        | "m.groupme.com"
                        | "cdn2.groupme.com"
                        | "cdn.groupme.com"
                        | "video.groupme.com"
                )
            )
        {
            return Err("Unsupported video source".into());
        }
        if url.scheme() != "https"
            || !matches!(
                url.host_str(),
                Some(
                    "m.groupme.com"
                        | "v.groupme.com"
                        | "cdn2.groupme.com"
                        | "cdn.groupme.com"
                        | "video.groupme.com"
                        | "image.groupme.com"
                        | "i.groupme.com"
                        | "powerups.s3.amazonaws.com"
                )
            )
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Unsupported image source".into());
        }
        let cache = self.account.cache.get().filter(|_| !video);
        if let Some(c) = cache
            && let Some(b) = c.get(key, DAY * 3).await
        {
            return Ok(b.into());
        }
        // Follow only the media service's known CDN handoff. Build a fresh
        // request without credentials, even when the redirect is permanent.
        let mut req = self.http.get(url.clone());
        if url.host_str() == Some("m.groupme.com") {
            req = req.header("X-Access-Token", self.token.clone());
        }
        let mut res = req.send().await.map_err(|_| "Image download failed")?;
        if res.status().is_redirection() {
            let next = res
                .headers()
                .get("location")
                .and_then(|h| url::Url::parse(h.to_str().ok()?).ok())
                .ok_or("Invalid CDN location")?;
            if next.scheme() != "https"
                || !matches!(
                    next.host_str(),
                    Some("cdn2.groupme.com" | "cdn.groupme.com" | "i.groupme.com")
                )
                || next.port().is_some()
                || !next.username().is_empty()
                || next.password().is_some()
            {
                return Err("Unsupported image redirect".into());
            }
            res = self
                .http
                .get(next)
                .send()
                .await
                .map_err(|_| "Image download failed")?;
        }
        if !res.status().is_success() {
            return Err("Image unavailable".into());
        }
        let mut data = Vec::new();
        while let Some(part) = res.chunk().await.map_err(|_| "Incomplete image")? {
            if data.len() + part.len()
                > if video {
                    chat_service::MAX_VIDEO_BYTES
                } else {
                    chat_service::MAX_IMAGE_BYTES
                }
            {
                return Err("Media file too large".into());
            }
            data.extend_from_slice(&part);
        }
        if let Some(c) = cache {
            c.put(key, data.clone()).await;
        }
        Ok(data.into())
    }
}
pub fn original(source: String) -> String {
    if source.starts_with("https://i.groupme.com/") {
        for suffix in [".avatar", ".preview", ".large"] {
            if let Some(base) = source.strip_suffix(suffix) {
                return base.to_owned();
            }
        }
    }
    source
}
pub fn variant(source: &str, avatar: Option<u32>) -> String {
    let Some(filename) = source.strip_prefix("https://i.groupme.com/") else {
        return source.into();
    };
    let base = source
        .strip_suffix(".avatar")
        .or_else(|| source.strip_suffix(".preview"))
        .or_else(|| source.strip_suffix(".large"))
        .unwrap_or(source);
    if filename.to_ascii_lowercase().contains(".gif.") {
        return base.into();
    }
    let suffix = match avatar {
        Some(0..=60) => ".avatar",
        Some(_) => ".preview",
        None => {
            let max = filename
                .split('.')
                .next()
                .and_then(|d| d.split_once('x'))
                .and_then(|(x, y)| Some(x.parse::<u32>().ok()?.max(y.parse().ok()?)));
            if max.is_some_and(|s| s <= 960) {
                ""
            } else {
                ".large"
            }
        }
    };
    format!("{base}{suffix}")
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
