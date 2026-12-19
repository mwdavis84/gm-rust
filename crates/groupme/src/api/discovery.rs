use super::*;
use chat_service::{Directory, DiscoveryPage, DiscoveryQuery, Listing};

fn pending(state: Option<&str>) -> bool {
    matches!(
        state,
        Some(
            "pending"
                | "requested_pending"
                | "requestor_pending"
                | "requestor_pending_after_denied"
        )
    )
}
const SIZE: usize = 20;
fn listing(v: &Value, category: &'static str) -> Option<Listing> {
    let id = v["id"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| v["id"].as_u64().map(|n| n.to_string()))?;
    numeric(&id).ok()?;
    let photo = v["avatar_url"]
        .as_str()
        .or_else(|| v["image_url"].as_str())
        .filter(|s| s.starts_with("https://i.groupme.com/"))
        .map(|s| original(s.into()));
    Some(Listing {
        id,
        name: v["name"].as_str().unwrap_or_default().into(),
        description: v["description"].as_str().unwrap_or_default().into(),
        photo,
        count: v["members_count"].as_u64(),
        category: if v["directory_id"].as_str().is_some_and(|s| !s.is_empty()) {
            "Campus"
        } else {
            category
        },
        pending: v["pending"] == true || pending(v["membership_state"].as_str()),
        directory_id: v["directory_id"]
            .as_str()
            .filter(|d| !d.is_empty())
            .map(str::to_owned),
        approval: v["requires_approval"] == true || v["show_join_question"] == true,
        question: v["join_question"]["text"]
            .as_str()
            .filter(|q| v["show_join_question"] != false && !q.trim().is_empty())
            .map(str::to_owned)
            .or_else(|| {
                (v["show_join_question"] == true)
                    .then(|| "Why do you want to join this group?".into())
            }),
    })
}
fn page(data: &Value, offset: usize, mode: Directory) -> Result<DiscoveryPage, String> {
    let mut page = DiscoveryPage::default();
    let mut found = false;
    for (key, category) in [
        ("directories", "Campus"),
        ("nearby", "Nearby"),
        ("popular", "Popular"),
        ("trending", "Trending"),
    ] {
        if mode == Directory::Nearby && key != "nearby" {
            continue;
        }
        let Some(rows) = data[key].as_array() else {
            continue;
        };
        found = true;
        if rows.len() >= SIZE {
            page.next = offset.checked_add(SIZE);
        }
        for row in rows {
            if let Some(g) = listing(row, category)
                && !g.name.trim().is_empty()
                && !page.groups.iter().any(|p| p.id == g.id)
            {
                page.groups.push(g);
            }
        }
    }
    if !found {
        return Err("Group discovery is unavailable for this account.".into());
    }
    Ok(page)
}
impl Session {
    pub(crate) async fn discover_groups(&self, q: DiscoveryQuery) -> Result<DiscoveryPage, String> {
        let suffix = match q.directory {
            Directory::Popular => "/popular",
            Directory::Trending => "/trending",
            _ => "",
        };
        let mut req = self
            .http
            .get(format!("{}/search{suffix}", self.api_host("v1")))
            .header("X-Access-Token", self.token.clone())
            .query(&[("per_page", SIZE), ("from", q.offset)]);
        if suffix.is_empty() && !q.keyword.is_empty() {
            req = req.query(&[("query", q.keyword)]);
        }
        if q.directory == Directory::Nearby {
            let (lat, lng) = q
                .point
                .filter(|(a, b)| (-90.0..=90.0).contains(a) && (-180.0..=180.0).contains(b))
                .ok_or("Enter a valid location.")?;
            // Community API spelling. Never include coordinates in other searches.
            req = req.query(&[("lattitude", lat), ("longitude", lng)]);
        }
        let data = self.directory_json(req).await?;
        page(&data, q.offset, q.directory)
    }
    async fn directory_json(&self, req: reqwest::RequestBuilder) -> Result<Value, String> {
        let resp = req
            .authed(self)
            .await
            .map_err(|_| "Couldn't reach group discovery.")?;
        if !resp.status().is_success() {
            return Err("Group discovery is unavailable. Check your GroupMe permissions.".into());
        }
        let mut v = resp
            .json::<Value>()
            .await
            .map_err(|_| "Invalid discovery response.")?;
        Ok(if v["response"].is_object() {
            v["response"].take()
        } else {
            v
        })
    }
    pub(crate) async fn preview_group(&self, id: &str) -> Result<Listing, String> {
        self.join_preview(id, None).await
    }
    pub(crate) async fn join_preview(
        &self,
        id: &str,
        token: Option<&str>,
    ) -> Result<Listing, String> {
        numeric(id)?;
        let mut path = format!("{}/groups/{id}/preview", self.base);
        if let Some(token) = token {
            if !(1..=128).contains(&token.len())
                || !token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                return Err("Invalid invitation.".into());
            }
            path.push('/');
            path.push_str(token);
        }
        let req = self
            .http
            .get(path)
            .header("X-Access-Token", self.token.clone());
        let data = self.directory_json(req).await?;
        listing(data.get("group").unwrap_or(&data), "Public")
            .filter(|g| g.id == id)
            .ok_or_else(|| "Group preview is unavailable.".into())
    }
}

impl Session {
    // Invite previews often omit the requesting user's state. The membership
    // index also works for private groups that aren't in the conversation list.
    pub(crate) async fn applicant_preview(
        &self,
        id: &str,
        token: Option<&str>,
    ) -> Result<Listing, String> {
        let mut group = self.join_preview(id, token).await?;
        if group.approval && !group.pending {
            group.pending = pending(self.join_state(id).await.unwrap_or_default().as_deref());
        }
        Ok(group)
    }
    async fn states(&self) -> Result<Vec<Value>, String> {
        self.get("memberships/states")
            .await?
            .ok_or_else(|| "Membership status unavailable.".into())
    }
    pub(crate) async fn outgoing_requests(&self) -> Result<Vec<Listing>, String> {
        use futures_util::{StreamExt, stream};
        let mut seen = std::collections::HashSet::new();
        let mut groups = Vec::new();
        for state in self.states().await? {
            if !pending(state["state"].as_str()) {
                continue;
            }
            let id = state["group_id"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| state["group_id"].as_u64().map(|v| v.to_string()))
                .ok_or("Missing pending group ID.")?;
            numeric(&id)?;
            if !seen.insert(id.clone()) {
                continue;
            }
            let name = state["group_name"].as_str().unwrap_or_default().to_owned();
            groups.push((id, name));
        }
        Ok(stream::iter(groups)
            .map(|(id, name)| async move {
                let mut group = if name.is_empty() {
                    self.preview_group(&id).await.unwrap_or_default()
                } else {
                    Listing {
                        name,
                        ..Default::default()
                    }
                };
                if group.name.is_empty() {
                    group.name = format!("Group {id}");
                }
                group.id = id;
                group.pending = true;
                group.category = "Group";
                group
            })
            .buffered(4)
            .collect()
            .await)
    }
    async fn join_state(&self, id: &str) -> Result<Option<String>, String> {
        let states = self.states().await?;
        let item = states.iter().find(|s| {
            s["group_id"] == id || s["group_id"].as_u64().is_some_and(|n| n.to_string() == id)
        });
        item.map(|s| {
            s["state"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| "Missing membership state.".to_owned())
        })
        .transpose()
    }
    pub(crate) async fn revoke_request(&self, id: &str) -> Result<(), String> {
        numeric(id)?;
        if !pending(self.join_state(id).await?.as_deref()) {
            return Err("This request is no longer pending. Refresh your requests.".into());
        }
        let result = self
            .http
            .delete(format!("{}/groups/{id}/revoke_join", self.base))
            .header("X-Access-Token", self.token.clone())
            .authed(self)
            .await
            .map_err(|_| "Could not confirm cancellation. Refresh your requests.")?;
        if !result.status().is_success() {
            return Err("GroupMe declined cancellation. Check your requests in GroupMe.".into());
        }
        let state = self.join_state(id).await?;
        if state.as_deref() == Some("active") || pending(state.as_deref()) {
            return Err("Cancellation not confirmed. Refresh your requests and chats.".into());
        }
        Ok(())
    }
    pub(crate) async fn submit_request(
        &self,
        g: &Listing,
        token: Option<&str>,
        answer: &str,
    ) -> Result<chat_service::JoinStatus, String> {
        use chat_service::JoinStatus;
        let id = &g.id;
        let fresh = self.join_preview(id, token).await?;
        if g.question != fresh.question || g.approval != fresh.approval {
            return Err("The join question or policy changed. Reopen the preview.".into());
        }
        fresh.validate_answer(answer)?;
        let state = self.join_state(id).await?;
        if pending(state.as_deref()) {
            return Ok(JoinStatus::Pending);
        }
        match state.as_deref() {
            Some("active") => return Ok(JoinStatus::Active),
            Some("closed" | "exited_removed") => return Err("This group is unavailable.".into()),
            _ => {}
        }
        let mut data = json!({});
        if let Some(key) = token {
            data["share_token"] = json!(key);
        }
        if let Some(directory) = fresh.directory_id.or_else(|| g.directory_id.clone()) {
            data["directory_id"] = json!(directory);
        }
        if fresh.question.is_some() {
            data["answer"] = json!({"response":answer.trim()})
        }
        let response = self
            .http
            .post(format!("{}/groups/{id}/join", self.base))
            .header("X-Access-Token", self.token.clone())
            .json(&data)
            .authed(self)
            .await
            .map_err(|_| "Could not confirm submission. Check My requests before retrying.")?;
        if !response.status().is_success() {
            return Err(
                "GroupMe declined this request or needs verification. Continue in GroupMe.".into(),
            );
        }
        if let Some(cache) = self.account.cache.get() {
            cache.invalidate("groups").await
        }
        let state = self.join_state(id).await?;
        if pending(state.as_deref()) {
            Ok(JoinStatus::Pending)
        } else if state.as_deref() == Some("active") {
            Ok(JoinStatus::Active)
        } else {
            Err("Submission unconfirmed. Check My requests before retrying.".into())
        }
    }
}
