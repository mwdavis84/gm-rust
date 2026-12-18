//! Keep DMs in their own namespace. GroupMe uses a peer ID for history and
//! sending but a compound conversation ID for gallery, likes and deletion.
use super::*;
use chat_service::{Conversation, Kind, SharedGroup};
use std::collections::HashSet;

fn identifier(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::to_owned)
        .or_else(|| v.as_u64().map(|n| n.to_string()))
}
impl Session {
    pub(super) fn conversation_key(&self, id: &str) -> Result<String, String> {
        let Some(peer) = id.strip_prefix("dm:") else {
            numeric(id)?;
            return Ok(id.into());
        };
        numeric(peer)?;
        let me = self.account.user_id.get().ok_or("Sign in first")?;
        numeric(me)?;
        if me == peer {
            return Err("Select another person".into());
        }
        if let Some(key) = self.account.dm_keys.read().unwrap().get(peer) {
            return Ok(key.clone());
        }
        Ok(if newer(peer, me) {
            format!("{me}+{peer}")
        } else {
            format!("{peer}+{me}")
        })
    }
    pub(super) fn remember_key(&self, peer: &str, key: &str) {
        if let Some(me) = self.account.user_id.get()
            && let Some((a, b)) = key.split_once('+')
            && ((a == me && b == peer) || (b == me && a == peer))
        {
            self.account
                .dm_keys
                .write()
                .unwrap()
                .insert(peer.into(), key.into());
        }
    }
    pub(crate) fn new_direct(&self, user: &User) -> Result<Conversation, String> {
        let id = format!("dm:{}", user.id);
        self.conversation_key(&id)?;
        Ok(Conversation {
            id,
            peer: Some(user.id.clone()),
            name: user.name.clone(),
            kind: Kind::Direct,
            avatar: None,
            photo: user.photo.clone(),
            default_reaction: Icon::default(),
            unread: 0,
            latest: None,
        })
    }
    async fn chat(&self, mut value: Value) -> Option<Conversation> {
        let user = &value["other_user"];
        let peer = identifier(&user["id"])?;
        let mut row = self
            .new_direct(&User {
                id: peer.clone(),
                name: user["name"].as_str().unwrap_or("GroupMe user").into(),
                photo: user["avatar_url"].as_str().map(|s| original(s.into())),
            })
            .ok()?;
        if let Some(key) = value["last_message"]["conversation_id"].as_str() {
            self.remember_key(&peer, key);
        }
        row.unread = value["unread_count"]
            .as_u64()
            .unwrap_or(0)
            .min(u32::MAX as u64) as u32;
        if let Ok(last) = serde_json::from_value::<Post>(value["last_message"].take()) {
            let count = value["messages_count"].as_u64();
            if let Some(n) = count {
                self.account
                    .counts
                    .write()
                    .unwrap()
                    .insert(row.id.clone(), (last.id.clone(), n));
            }
            row.unread = adjust_unread(
                self.account.reads.lock().await.get(&row.id),
                &last.id,
                count,
                value["last_read_message_id"].as_str(),
                Some(row.unread),
            );
            row.latest = self.convert(&row.id, vec![last]).pop();
        }
        Some(row)
    }
    pub(crate) async fn fetch_chat_pins(&self) -> Result<Vec<String>, String> {
        let me = self.account.user_id.get().ok_or("Sign in first")?;
        let data = self
            .http
            .get(format!("{}/pinned_conversations", self.api_host("v4")))
            .header("X-Access-Token", self.token.clone())
            .authed(self)
            .await
            .map_err(|_| "Could not load pins. Local pins are unchanged.")?
            .error_for_status()
            .map_err(|_| "GroupMe pin sync unavailable. Local pins are unchanged.")?
            .json::<Value>()
            .await
            .map_err(|_| "Unreadable pin list.")?;
        let data = data.get("response").unwrap_or(&data);
        let pins = data["pinned_conversation_ids"]
            .as_array()
            .ok_or("Missing pin list.")?;
        let mut seen = HashSet::new();
        pins.iter()
            .map(|value| {
                let raw = value.as_str().ok_or("Invalid pin. Sync cancelled.")?;
                let key = if let Some((a, b)) = raw.split_once('+') {
                    numeric(a)?;
                    numeric(b)?;
                    let peer = if a == me && a != b {
                        b
                    } else if b == me && a != b {
                        a
                    } else {
                        return Err("Unrecognized direct pin. Sync cancelled.".into());
                    };
                    self.remember_key(peer, raw);
                    format!("dm:{peer}")
                } else {
                    numeric(raw)?;
                    raw.to_owned()
                };
                if !seen.insert(key.clone()) {
                    return Err("Duplicate pin. Sync cancelled.".into());
                }
                Ok(key)
            })
            .collect()
    }
    pub(crate) async fn write_chat_pins(
        &self,
        expected: &[String],
        order: &[String],
    ) -> Result<(), String> {
        // Replacement has no revision parameter. Refuse to overwrite a newer snapshot.
        if self.fetch_chat_pins().await? != expected {
            return Err("Pins changed on another device. Refresh to compare.".into());
        }
        let ids = order
            .iter()
            .map(|id| self.conversation_key(id))
            .collect::<Result<Vec<_>, _>>()?;
        let res = self
            .http
            .put(format!("{}/pinned_conversations", self.api_host("v4")))
            .header("X-Access-Token", self.token.clone())
            .json(&json!({"pinned_conversation_ids":ids}))
            .authed(self)
            .await
            .map_err(|_| "Could not confirm pin changes. Refresh to compare.")?;
        if !res.status().is_success() {
            return Err("GroupMe declined the change. Local pins are unchanged.".into());
        }
        if self.fetch_chat_pins().await? != order {
            return Err("GroupMe returned a different order. Refresh to compare.".into());
        }
        Ok(())
    }
    pub(crate) async fn fetch_directs(&self) -> Result<Vec<Conversation>, String> {
        let mut out = vec![];
        let mut seen = HashSet::new();
        let mut approved = HashSet::new();
        for page in 1..=100 {
            let Some(batch) = self
                .get::<Vec<Value>>(&format!(
                    "chats?page={page}&per_page=50&include=unread_count"
                ))
                .await?
            else {
                break;
            };
            let start = out.len();
            for v in batch {
                let accepted = v["requires_approval"] == false && v["message_request"].is_null();
                if let Some(row) = self.chat(v).await {
                    if accepted {
                        approved.insert(row.id.clone());
                    } else {
                        self.block_request(&row.id);
                    }
                    if seen.insert(row.id.clone()) {
                        out.push(row)
                    }
                }
            }
            if start == out.len() {
                break;
            }
        }
        self.approve_inbox(approved);
        Ok(out)
    }
    pub(crate) async fn viewer_profile(
        &self,
        uid: &str,
    ) -> Result<chat_service::ProfileDetails, String> {
        numeric(uid)?;
        if self.fetch_profile().await?.id == uid {
            let data = self
                .get::<Value>("users/me")
                .await?
                .ok_or("Profile unavailable")?;
            return profile_fields(&data, uid);
        }
        let v = self
            .http
            .get(format!(
                "{}/users/{uid}?include_shared_groups=true",
                self.api_host("v2")
            ))
            .header("X-Access-Token", self.token.clone())
            .authed(self)
            .await
            .map_err(|_| "Cannot load profile")?
            .error_for_status()
            .map_err(|_| "Profile unavailable")?
            .json::<Value>()
            .await
            .map_err(|_| "Invalid profile")?;
        profile_fields(v.get("response").unwrap_or(&v), uid)
    }
}
fn profile_fields(data: &Value, uid: &str) -> Result<chat_service::ProfileDetails, String> {
    let user = data.get("user").unwrap_or(data);
    if [user, data].iter().any(|v| {
        ["id", "user_id"].iter().any(|key| {
            v.get(key)
                .is_some_and(|id| identifier(id).as_deref() != Some(uid))
        })
    }) {
        return Err("Profile does not match the selected person.".into());
    }
    let groups = data["shared_groups"].as_array().map(|groups| {
        groups
            .iter()
            .filter_map(|g| {
                Some(SharedGroup {
                    id: identifier(&g["group_id"])?,
                    name: g["group_name"].as_str()?.to_owned(),
                    photo: g["group_avatar"].as_str().map(|s| original(s.into())),
                })
            })
            .collect()
    });
    let mut details = chat_service::ProfileDetails {
        groups,
        ..Default::default()
    };
    let hidden =
        |v: &Value| matches!(v.as_str(), Some("hidden" | "private" | "none")) || v == false;
    if data["hidden"] == true
        || user["hidden"] == true
        || hidden(&user["profile_visibility"])
        || hidden(&data["profile_visibility"])
    {
        return Ok(Default::default());
    }
    let withheld = |keys: &[&str]| {
        [data, user].iter().any(|v| {
            v["hidden_fields"].as_array().is_some_and(|list| {
                list.iter()
                    .any(|key| key.as_str().is_some_and(|s| keys.contains(&s)))
            })
        })
    };
    if withheld(&["shared_groups"]) {
        details.groups = None;
    }
    let field = |k: &str| {
        if match k {
            "major" | "major_codes" => withheld(&["major", "major_codes"]),
            "school" | "directories" => withheld(&["school", "directories"]),
            "photo_urls" => withheld(&["photos", "photo_urls"]),
            "song_url" => withheld(&["song", "song_url"]),
            _ => withheld(&[k]),
        } {
            &Value::Null
        } else {
            user.get(k).unwrap_or(&data[k])
        }
    };
    let label = |v: &Value| {
        v.as_str()
            .or_else(|| v["name"].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(1024).collect::<String>())
    };
    let labels = |v: &Value, prefix: &str| {
        v.as_array()
            .into_iter()
            .flatten()
            .take(24)
            .filter_map(|v| label(v).or_else(|| v.as_u64().map(|n| format!("{prefix} {n}"))))
            .collect::<Vec<_>>()
    };
    details.bio = label(field("bio"));
    details.tags = labels(field("tags"), "Tag");
    details.interests = labels(field("interests"), "Interest code");
    if ![data, user]
        .iter()
        .any(|v| hidden(&v["campus_profile_visibility"]))
        && !withheld(&["campus_profile_visibility"])
    {
        details.schools = labels(field("directories"), "School");
        if let Some(name) = label(field("school")) {
            details.schools.push(name);
        }
        details.majors = label(field("major"))
            .map(|s| vec![s])
            .unwrap_or_else(|| labels(field("major_codes"), "Major code"));
        details.graduation = identifier(field("graduation_year"))
            .filter(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()));
    }
    details.photos = field("photo_urls")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| s.starts_with("https://i.groupme.com/"))
        .take(24)
        .map(|s| Media::Remote(original(s.into())))
        .collect();
    details.spotify_track = field("song_url")
        .as_str()
        .and_then(|s| s.strip_prefix("https://open.spotify.com/track/"))
        .map(|s| s.split(['?', '#']).next().unwrap_or_default().to_owned());
    Ok(details)
}
impl Session {
    pub(crate) async fn erase(&self, id: &str, mid: &str) -> Result<(), String> {
        numeric(mid)?;
        let key = self.conversation_key(id)?;
        let response = self
            .http
            .delete(format!("{}/conversations/{key}/messages/{mid}", self.base))
            .header("X-Access-Token", self.token.clone())
            .authed(self)
            .await
            .map_err(|_| "Unable to confirm deletion. Refresh the chat.")?;
        if !response.status().is_success() {
            return Err(format!(
                "GroupMe declined deletion (HTTP {}).",
                response.status().as_u16()
            ));
        }
        if let Some(cache) = self.account.cache.get() {
            cache.invalidate(&format!("history/{id}")).await;
            cache.invalidate("groups").await;
        }
        Ok(())
    }
    pub(super) fn history_path(&self, id: &str, limit: usize) -> Result<String, String> {
        self.conversation_key(id)?;
        Ok(if let Some(peer) = id.strip_prefix("dm:") {
            format!("direct_messages?other_user_id={peer}&limit={limit}")
        } else {
            format!("groups/{id}/messages?limit={limit}")
        })
    }
    pub(crate) async fn lookup(&self, id: &str, mid: &str) -> Option<Message> {
        let path = self.history_path(id, 1).ok()?;
        numeric(mid).ok()?;
        // The community v4 route returns a bare message wrapper for groups.
        // Keep the history fallback for unsupported lookups and DMs.
        if !id.starts_with("dm:") {
            let response = self
                .http
                .get(format!(
                    "{}/groups/{id}/messages/{mid}",
                    self.api_host("v4")
                ))
                .header("X-Access-Token", self.token.clone())
                .authed(self)
                .await
                .ok()?;
            if response.status().is_success() {
                #[derive(Deserialize)]
                struct Single {
                    message: Post,
                }
                if let Ok(single) = response.json::<Single>().await
                    && single.message.id == mid
                    && let Some(message) = self.convert(id, vec![single.message]).into_iter().next()
                {
                    return (message.kind != chat_service::MessageKind::Deleted).then_some(message);
                }
            } else if !matches!(response.status().as_u16(), 403 | 404 | 405 | 501) {
                return None;
            }
        }
        let before = mid.parse::<u128>().ok()?.checked_add(1)?;
        let page = self
            .get::<History>(&format!("{path}&before_id={before}"))
            .await
            .ok()??;
        self.convert(id, page.messages)
            .into_iter()
            .find(|m| m.id == mid)
    }
}
