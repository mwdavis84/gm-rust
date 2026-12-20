use super::*;
use chat_service::{MessageEdit, MessageKind, Revision, edit_allowed};

fn original(value: &Value, id: &str, mid: &str, me: &str) -> Result<Post, String> {
    let value = value.get("response").unwrap_or(value);
    let m = &value["message"];
    if m["id"] != mid
        || m.get("group_id").is_some_and(|g| g != id)
        || m.get("user_id").unwrap_or(&m["sender_id"]) != me
    {
        return Err("Cannot verify this message and its author.".into());
    }
    serde_json::from_value(m.clone()).map_err(|_| "Cannot read this message.".into())
}

impl Session {
    pub(crate) async fn revise(
        &self,
        id: &str,
        mid: &str,
        edit: MessageEdit,
    ) -> Result<Message, String> {
        numeric(id)?;
        numeric(mid)?;
        let me = self.account.user_id.get().ok_or("Sign in first")?;
        let url = format!("{}/groups/{id}/messages/{mid}", self.api_host("v4"));
        let before = self
            .http
            .get(&url)
            .header("X-Access-Token", self.token.clone())
            .authed(self)
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|_| "Cannot check the original message.")?
            .json::<Value>()
            .await
            .map_err(|_| "Cannot read the original message.")?;
        let post = original(&before, id, mid, me)?;
        let current = self.convert(id, vec![post]).remove(0);
        if current.kind != MessageKind::Normal
            || current.other_attachment
            || current.body != edit.original
        {
            return Err("Message changed or cannot be edited. Refresh the chat.".into());
        }
        let now = chrono::Utc::now().timestamp();
        if !edit_allowed(current.timestamp, now, false) {
            if !edit_allowed(current.timestamp, now, true) {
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
        let raw = &before.get("response").unwrap_or(&before)["message"];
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
        let post = original(&value, id, mid, me)?;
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
