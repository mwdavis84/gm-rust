use super::*;
use chat_service::{MessageEdit, MessageKind, Revision, edit_allowed};

fn message_value(value: &Value) -> &Value {
    let value = value.get("response").unwrap_or(value);
    value
        .get("message")
        .or_else(|| value.get("direct_message"))
        .unwrap_or(value)
}

// Editing a DM uses the other participant's ID. The compound conversation
// key is useful for verifying the response, but does not belong in the PUT.
fn original(m: &Value, id: &str, mid: &str, me: &str, sent: Option<i64>) -> Result<Post, String> {
    let matches_chat = if let Some(peer) = id.strip_prefix("dm:") {
        let recipient = m["recipient_id"].as_str();
        let conversation = m["conversation_id"].as_str();
        (recipient.is_some() || conversation.is_some())
            && recipient.is_none_or(|r| r == peer)
            && conversation.is_none_or(|c| {
                c.split_once('+')
                    .is_some_and(|(a, b)| (a == me && b == peer) || (a == peer && b == me))
            })
    } else {
        m.get("group_id").is_none_or(|g| g == id)
    };
    if !matches_chat
        || m["id"] != mid
        || m["user_id"].as_str().or_else(|| m["sender_id"].as_str()) != Some(me)
    {
        return Err("Cannot verify this message and its author.".into());
    }
    let mut post = m.clone();
    // Some edit acknowledgements include only the revision timestamp.
    if post["created_at"].is_null()
        && let Some(sent) = sent
    {
        post["created_at"] = json!(sent);
    }
    serde_json::from_value(post).map_err(|_| "Cannot read this message.".into())
}

impl Session {
    async fn edit_source(&self, id: &str, mid: &str, url: &str) -> Result<Value, String> {
        let peer = id.strip_prefix("dm:");
        let read = match peer {
            Some(peer) => format!(
                "{}/direct_messages/{mid}?other_user_id={peer}&acceptFiles=1",
                self.base
            ),
            None => url.to_owned(),
        };
        let res = self
            .http
            .get(read)
            .header("X-Access-Token", self.token.clone())
            .authed(self)
            .await
            .map_err(|_| "Cannot check the original message.")?;
        if peer.is_some() && matches!(res.status().as_u16(), 404 | 405 | 501) {
            // Same exact-ID history fallback as quote lookup. Keep the raw attachments.
            let before = mid
                .parse::<u128>()
                .ok()
                .and_then(|n| n.checked_add(1))
                .ok_or("Invalid message ID")?;
            let path = format!(
                "{}&acceptFiles=1&before_id={before}",
                self.history_path(id, 1)?
            );
            let mut page = self
                .get::<Value>(&path)
                .await?
                .ok_or("Message unavailable")?;
            return page["direct_messages"]
                .as_array_mut()
                .and_then(|rows| rows.iter_mut().find(|m| m["id"] == mid))
                .map(Value::take)
                .ok_or_else(|| "Message unavailable".into());
        }
        let value = res
            .error_for_status()
            .map_err(|_| "Cannot check the original message.")?
            .json::<Value>()
            .await
            .map_err(|_| "Cannot read the original message.")?;
        Ok(message_value(&value).clone())
    }
    pub(crate) async fn revise(
        &self,
        id: &str,
        mid: &str,
        edit: MessageEdit,
    ) -> Result<Message, String> {
        self.conversation_key(id)?;
        numeric(mid)?;
        let me = self.account.user_id.get().ok_or("Sign in first")?;
        let peer = id.strip_prefix("dm:");
        let resource = if let Some(peer) = peer {
            format!("direct_messages/{peer}")
        } else {
            format!("groups/{id}")
        };
        let url = format!("{}/{resource}/messages/{mid}", self.api_host("v4"));
        let raw = self.edit_source(id, mid, &url).await?;
        let post = original(&raw, id, mid, me, None)?;
        let current = self.convert(id, vec![post]).remove(0);
        if current.kind != MessageKind::Normal
            || current.other_attachment
            || current.body != edit.original
        {
            return Err("Message changed or cannot be edited. Refresh the chat.".into());
        }
        let now = chrono::Utc::now().timestamp();
        if !edit_allowed(current.timestamp, now, false) {
            if peer.is_some() || !edit_allowed(current.timestamp, now, true) {
                return Err("The edit window has closed.".into());
            }
            let group = self.details(id).await?;
            if !group.announcement || !group.admin(me) {
                return Err("The edit window has closed.".into());
            }
        }
        // Preserve native media, file and reply fields verbatim. Only text-relative
        // attachments need fresh offsets. Never upload the original files again.
        let draft = Draft {
            body: edit.body,
            mentions: edit.mentions,
            ..Default::default()
        };
        let mut body = send::content(&draft)?;
        if let Some(items) = raw["attachments"].as_array() {
            body["attachments"].as_array_mut().unwrap().extend(
                items
                    .iter()
                    .filter(|a| {
                        !matches!(
                            a["type"].as_str(),
                            Some(
                                "mentions"
                                    | "emoji"
                                    | "inline_downloader"
                                    | "link_preview"
                                    | "url"
                                    | "link"
                            )
                        )
                    })
                    .cloned(),
            );
        }
        let res = self
            .http
            .put(url)
            .header("X-Access-Token", self.token.clone())
            .json(&body)
            .authed(self)
            .await
            .map_err(|_| "Could not confirm edit. Refresh the chat.")?;
        if !res.status().is_success() {
            return Err(format!(
                "Edit rejected (HTTP {}). Check permissions and the edit window.",
                res.status().as_u16()
            ));
        }
        if let Some(cache) = self.account.cache.get() {
            cache.invalidate(&format!("history/{id}")).await;
            cache.invalidate("groups").await;
        }
        let value = res
            .json::<Value>()
            .await
            .map_err(|_| "Could not confirm edit. Refresh the chat.")?;
        let post = original(message_value(&value), id, mid, me, Some(current.timestamp))?;
        let mut message = self.convert(id, vec![post]).remove(0);
        if message.kind != MessageKind::Normal {
            return Err("Message unavailable. Refresh the chat.".into());
        }
        message.edited.get_or_insert(Revision {
            at: now,
            sequence: 0,
        });
        Ok(message)
    }
}
