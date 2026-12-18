use super::*;
use chat_service::{Topic, TopicAccess};
use futures_util::{StreamExt, stream};
use std::collections::HashSet;

fn id(v: &Value) -> Option<String> {
    let id = v
        .as_str()
        .map(str::to_owned)
        .or_else(|| v.as_u64().map(|n| n.to_string()))?;
    numeric(&id).ok()?;
    Some(id)
}

fn child(parent: &Group, v: &Value) -> Option<Group> {
    if id(&v["parent_id"])? != parent.id {
        return None;
    }
    let name = v["topic"].as_str()?.trim();
    if name.is_empty() {
        return None;
    }
    let access = match v["group_type"].as_str().or_else(|| v["type"].as_str()) {
        Some("private") => TopicAccess::Members,
        Some("announcement") => TopicAccess::Admins,
        _ => TopicAccess::Unknown,
    };
    Some(Group {
        id: id(&v["id"])?,
        name: format!("{} › {name}", parent.name),
        topic: Some(Topic {
            parent: parent.id.clone(),
            name: name.into(),
            access,
        }),
        children_count: None,
        image_url: v["avatar_url"].as_str().map(str::to_owned),
        members_count: parent.members_count,
        last_read_message_id: id(&v["last_read_message_id"]),
        unread_count: v["unread_count"].as_u64().and_then(|n| n.try_into().ok()),
        like_icon: serde_json::from_value(v["like_icon"].clone()).ok(),
        messages: serde_json::from_value(v["messages"].clone()).ok(),
    })
}
impl Session {
    async fn children(&self, parent: &Group) -> Result<Vec<Group>, String> {
        numeric(&parent.id)?;
        let mut children = Vec::new();
        let mut seen = HashSet::new();
        for page in 1..=100 {
            let rows = self
                .get::<Vec<Value>>(&format!(
                    "groups/{}/subgroups?page={page}&per_page=20",
                    parent.id
                ))
                .await?
                .unwrap_or_default();
            let old = children.len();
            for row in &rows {
                if let Some(topic) = child(parent, row)
                    && seen.insert(topic.id.clone())
                {
                    children.push(topic);
                }
            }
            if rows.len() < 20 || children.len() == old {
                break;
            }
        }
        Ok(children)
    }

    // A missing or inaccessible optional directory must not block the parent inbox.
    pub(super) async fn append_topics(&self, groups: &mut Vec<Group>) {
        let mut seen: HashSet<_> = groups.iter().map(|g| g.id.clone()).collect();
        let topics = tokio::time::timeout(
            Duration::from_secs(5),
            stream::iter(
                groups
                    .iter()
                    .filter(|g| g.children_count.unwrap_or_default() > 0)
                    .map(|g| self.children(g))
                    .collect::<Vec<_>>(),
            )
            .buffered(4)
            .collect::<Vec<_>>(),
        )
        .await
        .unwrap_or_default();
        for topic in topics.into_iter().flatten().flatten() {
            if seen.insert(topic.id.clone()) {
                groups.push(topic);
            }
        }
    }
}
