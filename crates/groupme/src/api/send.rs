use super::*;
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
pub(super) fn outgoing(draft: &Draft) -> Result<Value, String> {
    let body = &draft.body;
    let (text, codes) = encode_body(body);
    if draft.images.len() > MAX_IMAGES {
        return Err("Choose up to 10 attachments.".into());
    }
    if (text.trim().is_empty() && draft.images.is_empty() && draft.place.is_none())
        || text.chars().count() > 1000
    {
        return Err("Add text or attachments, up to 1,000 characters.".into());
    }
    let mut guid = [0u8; 16];
    getrandom::fill(&mut guid).map_err(|_| "Could not create a message ID")?;
    let mut attachments = vec![];
    if let Some(place) = &draft.place {
        attachments.push(json!({"type":"location","name":place.name(),"lat":place.lat().to_string(),"lng":place.lng().to_string()}));
    }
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

impl Session {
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
}
