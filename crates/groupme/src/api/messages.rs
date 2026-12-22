use super::*;
pub(super) fn voice_key(value: &str) -> Option<String> {
    let mut url = url::Url::parse(value).ok()?;
    url.set_fragment(None);
    Some(original(url.into()))
}
impl From<WirePreview> for Preview {
    fn from(mut preview: WirePreview) -> Self {
        // Cache only the decoded text. Unrelated or malformed attachments
        // must not prevent the rest of the inbox from loading.
        if let Some(body) = &mut preview.text {
            for value in preview.attachments.into_iter().flatten() {
                if value["type"] == "emoji"
                    && let Ok(item) = serde_json::from_value::<Attachment>(value)
                {
                    item.expand_emoji(body, &mut Vec::new());
                }
            }
        }
        Self {
            nickname: preview.nickname,
            text: preview.text,
        }
    }
}
impl Attachment {
    fn expand_emoji(self, body: &mut String, mentions: &mut Vec<Mention>) {
        let marker = self
            .placeholder
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("�");
        let mut start = 0;
        for [p, i] in self.charmap.unwrap_or_default() {
            let Some(pos) = body[start..].find(marker) else {
                break;
            };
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

    fn voice_note(&self) -> chat_service::VoiceNote {
        let seconds = self
            .duration
            .as_ref()
            .and_then(Value::as_f64)
            .filter(|n| *n > 0. && *n <= 86400.)
            .map(|n| n.ceil() as u32);
        // Keep the maximum amplitude in each bucket, capped at 32 bars.
        let encoded = self
            .peaks
            .as_ref()
            .and_then(Value::as_str)
            .filter(|s| s.len() <= 65536)
            .and_then(|s| serde_json::from_str::<Value>(s).ok());
        let peaks = encoded
            .as_ref()
            .or(self.peaks.as_ref())
            .and_then(Value::as_array)
            .filter(|a| !a.is_empty())
            .and_then(|samples| {
                samples
                    .chunks(samples.len().div_ceil(32))
                    .map(|chunk| {
                        let mut peak = 0f64;
                        for value in chunk {
                            let n = value.as_f64()?;
                            if !(0.0..=1.0).contains(&n) {
                                return None;
                            }
                            peak = peak.max(n);
                        }
                        Some((peak * 100.).round() as u8)
                    })
                    .collect::<Option<Vec<_>>>()
            })
            .unwrap_or_default();
        let present = |s: &Option<String>| {
            s.as_deref()
                .and_then(|s| url::Url::parse(s).ok())
                .is_some_and(|u| u.scheme() == "https" && u.has_host())
        };
        chat_service::VoiceNote {
            seconds,
            peaks,
            audio: self.url.clone().filter(|key| downloads::voice_source(key)),
            transcript_link: present(&self.transcript_url),
        }
    }
}
impl Post {
    pub fn message(self, me: &str, default: &Icon) -> Message {
        use chat_service::MessageKind as K;
        let seconds = |v: &Value| {
            v.as_i64()
                .or_else(|| v.as_str()?.parse().ok())
                .filter(|v| *v > 0)
        };
        let edited = self
            .edited_at
            .as_ref()
            .and_then(seconds)
            .or_else(|| {
                self.updated_at
                    .as_ref()
                    .and_then(seconds)
                    .filter(|t| *t > self.created_at)
            })
            .map(|at| chat_service::Revision { at, sequence: 0 });
        let mut body = self.text.unwrap_or_default();
        let event = self.event.unwrap_or_default();
        // A message.update is its own post, even if history already contains
        // the revised original. Decode the nested content like a regular post.
        if self.deleted_at.is_none()
            && matches!(
                event["type"].as_str(),
                Some("message.update" | "message.edited" | "message.updated")
            )
        {
            let data = &event["data"];
            let content = &data["message"];
            let key = data.get("message_id").unwrap_or(&content["id"]);
            let target = key
                .as_str()
                .map(str::to_owned)
                .or_else(|| key.as_u64().map(|n| n.to_string()))
                .unwrap_or_default();
            let at = seconds(&data["updated_at"])
                .or_else(|| seconds(&content["updated_at"]))
                .unwrap_or(self.created_at);
            let sequence = self.id.parse().unwrap_or_default();
            let revision = json!({"id":self.id,"created_at":self.created_at,"user_id":data["sender_id"],
                "text":content.get("text").unwrap_or(&data["text"]),
                "attachments":content.get("attachments").or_else(|| data.get("attachments")).cloned().unwrap_or_else(|| json!([]))});
            let valid = revision["text"].is_string()
                || revision["attachments"]
                    .as_array()
                    .is_some_and(|a| !a.is_empty());
            if let Ok(post) = serde_json::from_value::<Post>(revision) {
                let mut m = post.message(me, default);
                m.kind = K::Edit(target);
                m.edited = valid.then_some(chat_service::Revision { at, sequence });
                return m;
            }
            body.clear();
        }
        let system = event["type"] == "message.deleted"
            || self.system == Some(true)
            || self.user_id.as_deref() == Some("system")
            || self.sender_id.as_deref() == Some("system");
        let kind = if self.deleted_at.is_some() {
            K::Deleted
        } else if matches!(
            event["type"].as_str(),
            Some("message.update" | "message.edited" | "message.updated")
        ) {
            K::Edit(String::new())
        } else if let Some(key) = plans::reference(&event, &self.attachments) {
            if event["type"].as_str().is_some_and(|t| {
                t.starts_with("calendar.event.user.")
                    || matches!(t, "poll.finished" | "poll.cancelled")
            }) {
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
                Some("group.role_change_admin" | "group.owner_change") => {
                    K::Update(chat_service::GroupUpdate::Role)
                }
                Some(
                    "group.topic_change"
                    | "group.subgroup_created"
                    | "group.subgroup_removed"
                    | "group.subgroup_name_change"
                    | "group.subgroup_description_change",
                ) => K::Update(chat_service::GroupUpdate::Topic),
                Some("group.name_change" | "group.avatar_change" | "group.theme_change") => {
                    K::Update(chat_service::GroupUpdate::Details)
                }
                Some("group.like_icon_change") => K::Update(chat_service::GroupUpdate::Like),
                Some("message.pinned" | "message.unpinned" | "message.pin" | "message.unpin") => {
                    let d = &event["data"];
                    let target = d.get("message_id").unwrap_or(&d["message"]["id"]);
                    let target = target
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| target.as_u64().map(|n| n.to_string()))
                        .filter(|s| numeric(s).is_ok());
                    K::Update(chat_service::GroupUpdate::Pin(target))
                }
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
        let mut place = None;
        let mut links = vec![];
        let mut voice_notes = Vec::new();
        // Media can also appear as ordinary links, pictures or thumbnails.
        // Do not let those paths fetch unverified audio or transcript URLs.
        let voice_urls: std::collections::HashSet<_> = self
            .attachments
            .iter()
            .filter(|a| a.kind == "audio")
            .flat_map(|a| [&a.url, &a.transcript_url])
            .flatten()
            .filter_map(|s| voice_key(s))
            .collect();
        let private = |s: &str| {
            !voice_urls.is_empty() && voice_key(s).is_some_and(|key| voice_urls.contains(&key))
        };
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
        for mut item in self.attachments {
            if item.kind != "audio" {
                if item.url.as_deref().is_some_and(private) {
                    continue;
                }
                if item.preview_url.as_deref().is_some_and(private) {
                    item.preview_url = None;
                }
            }
            match item.kind.as_str() {
                "location" => {
                    let number = |n: &Value| n.as_f64().or_else(|| n.as_str()?.parse().ok());
                    if let (Some(name), Some(lat), Some(lng)) = (
                        item.name,
                        item.lat.as_ref().and_then(number),
                        item.lng.as_ref().and_then(number),
                    ) && let Ok(pin) = chat_service::Place::new(&name, lat, lng)
                    {
                        place.get_or_insert(pin);
                    } else {
                        other_attachment = true;
                        if body.trim().is_empty() {
                            body = "Location unavailable".into();
                        }
                    }
                }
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
                "audio" => {
                    other_attachment = true;
                    voice_notes.push(item.voice_note());
                }
                "emoji" => item.expand_emoji(&mut body, &mut mentions),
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
        video::hide_duplicate_links(&images, &voice_urls, &mut body, &mut links, &mut mentions);
        // Older clients display this compatibility notice instead of a player.
        if voice_notes.iter().any(|note| note.audio.is_some())
            && body
                .trim()
                .trim_start_matches(['⚠', '\u{fe0f}'])
                .trim_start()
                == "You received a voice note. Please update to the latest version of GroupMe to view/respond."
        {
            body.clear();
            mentions.clear();
        }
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
            edited: if kind == K::Normal { edited } else { None },
            source_guid: self.source_guid,
            place,
            other_attachment,
            kind,
            reply,
            links,
            voice_notes,
            id: self.id,
            author: User {
                id: self.user_id.or(self.sender_id).unwrap_or_default(),
                name: self.name.unwrap_or_else(|| "GroupMe".into()),
                photo: self.avatar_url.filter(|s| !private(s)).map(original),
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
impl Session {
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
    pub(super) async fn post(
        &self,
        id: &str,
        path: String,
        body: Option<Value>,
    ) -> Result<reqwest::Response, String> {
        self.post_tracked(id, path, body, None).await
    }
    pub(super) async fn post_tracked(
        &self,
        id: &str,
        path: String,
        body: Option<Value>,
        progress: Option<&chat_service::Progress>,
    ) -> Result<reqwest::Response, String> {
        self.conversation_key(id)?;
        let mut req = self
            .http
            .post(format!("{}/{path}", self.base))
            .header("X-Access-Token", self.token.clone());
        if let Some(v) = body {
            req = req.json(&v);
        }
        let res = req.authed(self).await.map_err(|error| {
            if error.is_connect() {
                if let Some(p) = progress {
                    p.resolve();
                }
                "Offline. Check your connection and try again."
            } else {
                "Unable to confirm write. Refresh before retrying."
            }
        })?;
        if !res.status().is_success() {
            if let Some(p) = progress
                && res.status().is_client_error()
                && !matches!(res.status().as_u16(), 408 | 409)
            {
                p.resolve();
            }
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
}
