use super::*;
use chat_service::PinnedMessage;

impl Session {
    pub(crate) async fn pinned_messages(&self, id: &str) -> Result<Vec<PinnedMessage>, String> {
        let key = self.conversation_key(id)?;
        let route = if let Some(peer) = id.strip_prefix("dm:") {
            format!("pinned/direct_messages?other_user_id={peer}")
        } else {
            format!("pinned/groups/{key}/messages/")
        };
        let data = self
            .get::<Value>(&route)
            .await?
            .ok_or("No pinned-message response.")?;
        let rows = data["messages"]
            .as_array()
            .or_else(|| data["direct_messages"].as_array())
            .ok_or("Pinned messages unavailable.")?;
        let mut pins = Vec::new();
        for m in rows {
            let Some(mid) = m["id"].as_str() else {
                return Err("Invalid pinned message.".into());
            };
            numeric(mid)?;
            if pins.iter().any(|p: &PinnedMessage| p.id == mid) {
                continue;
            }
            let deleted = !m["deleted_at"].is_null() || m["deleted"] == true;
            pins.push(PinnedMessage {
                id: mid.into(),
                author: m["name"].as_str().unwrap_or("Unknown sender").into(),
                text: if deleted {
                    String::new()
                } else {
                    m["text"].as_str().unwrap_or_default().into()
                },
                deleted,
            });
        }
        Ok(pins)
    }
    pub(crate) async fn update_pin(&self, id: &str, mid: &str, pin: bool) -> Result<(), String> {
        numeric(mid)?;
        let key = self.conversation_key(id)?;
        let action = if pin { "pin" } else { "unpin" };
        let result = self
            .http
            .post(format!(
                "{}/conversations/{key}/messages/{mid}/{action}",
                self.base
            ))
            .header("X-Access-Token", self.token.clone())
            .authed(self)
            .await
            .map_err(|_| "Couldn't confirm the pin change.")?;
        match result.status().as_u16() {
            200..=299 => Ok(()),
            401 | 403 => Err("You don’t have permission to change pins in this chat.".into()),
            400 | 404 => Err("This message or pin may have changed.".into()),
            _ => Err("Couldn't confirm the pin change.".into()),
        }
    }
}
