//! Read live roles before a mutation. The server still has final authority.
//! No third-party verification credentials or retries of writes.
use super::*;
use chat_service::{
    Eligibility, FormerGroup, GroupChange, GroupInfo, Member, MemberAction, Rejoin, Role, Status,
};
use std::collections::HashSet;

fn string(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::to_owned)
        .or_else(|| v.as_u64().map(|n| n.to_string()))
}
fn person(v: &Value) -> Option<User> {
    let id = string(&v["user_id"]).or_else(|| string(&v["id"]))?;
    numeric(&id).ok()?;
    Some(User {
        id,
        name: v["nickname"]
            .as_str()
            .or_else(|| v["name"].as_str())
            .unwrap_or("GroupMe user")
            .into(),
        photo: v["image_url"]
            .as_str()
            .or_else(|| v["avatar_url"].as_str())
            .filter(|s| !s.is_empty())
            .map(|s| original(s.into())),
    })
}
fn member(v: &Value, owner: Option<&str>, inactive: bool) -> Option<Member> {
    if v["user_id"].is_null() {
        return None;
    }
    let user = person(v)?;
    let role = |name: &str| {
        v["roles"]
            .as_array()
            .is_some_and(|a| a.iter().any(|r| r == name))
    };
    let role = if owner == Some(&user.id) || role("owner") {
        Role::Owner
    } else if role("admin") {
        Role::Admin
    } else {
        Role::Member
    };
    let status = match v["state"].as_str() {
        Some("exited") => Status::Left,
        Some("removed") => Status::Removed,
        Some("exited_removed" | "banned") => Status::Banned,
        None | Some("active") if !inactive => Status::Active,
        _ => return None,
    };
    Some(Member {
        id: string(&v["id"]).unwrap_or_default(),
        user,
        role,
        status,
    })
}
mod signals;
fn details(v: Value) -> Result<GroupInfo, String> {
    let owner = string(&v["creator_user_id"]);
    let members = v["members"]
        .as_array()
        .ok_or("Group roster unavailable")?
        .iter()
        .filter_map(|m| member(m, owner.as_deref(), false))
        .filter(|m| m.status == Status::Active)
        .collect();
    let kind = v["type"].as_str().or_else(|| v["group_type"].as_str());
    Ok(GroupInfo {
        share_url: v["share_url"]
            .as_str()
            .filter(|_| v["share"] != false && v["share_enabled"] != false)
            .map(str::to_owned),
        name: v["name"].as_str().unwrap_or_default().into(),
        topic: v["description"].as_str().unwrap_or_default().into(),
        photo: v["image_url"].as_str().map(|s| original(s.into())),
        members,
        admission: chat_service::Admission {
            searchable: match v["visibility"].as_str() {
                Some("searchable") => Some(true),
                Some("hidden") => Some(false),
                _ => None,
            },
            approval: v["requires_approval"].as_bool(),
            ask: v["show_join_question"].as_bool(),
            question: v["join_question"]["text"]
                .as_str()
                .unwrap_or_default()
                .into(),
            campus: v["requires_campus_verification"] == true || v["visibility"] == "campus",
        },
        actionable_requests: None,
        locations: v["locations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|loc| {
                ["full_address", "locality", "name"].iter().find_map(|key| {
                    loc[*key]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                })
            })
            .collect(),
        category: string(&v["group_category"]).or_else(|| string(&v["group_category"]["name"])),
        limit: v["max_members"].as_u64(),
        open: kind == Some("private"),
        announcement: kind == Some("announcement"),
        self_delete: v["message_deletion_mode"]
            .as_array()
            .map(|list| list.iter().any(|item| item == "sender")),
        admin_delete: v["message_deletion_mode"]
            .as_array()
            .is_some_and(|list| list.iter().any(|item| item == "admin")),
    })
}
fn restriction(row: &Value, me: &str) -> Option<Eligibility> {
    let states = std::iter::once(&row["membership_state"])
        .chain(
            row["members"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| string(&m["user_id"]).as_deref() == Some(me))
                .map(|m| &m["state"]),
        )
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    if states
        .iter()
        .any(|v| matches!(*v, "removed" | "banned" | "exited_removed"))
    {
        Some(Eligibility::Removed)
    } else if states.contains(&"denied") || row["status"] == "denied" {
        Some(Eligibility::Denied)
    } else if row["pending"] == true
        || row["status"] == "pending"
        || states.iter().any(|v| matches!(*v, "pending" | "requested"))
    {
        Some(Eligibility::Pending)
    } else {
        None
    }
}
impl Session {
    pub(crate) async fn details(&self, id: &str) -> Result<GroupInfo, String> {
        numeric(id)?;
        details(
            self.get(&format!("groups/{id}"))
                .await?
                .ok_or("Group unavailable")?,
        )
    }
    pub(super) fn api_host(&self, version: &str) -> String {
        #[cfg(test)]
        if self.base.starts_with("http://127.0.0.1:") {
            return format!("{}/{version}", self.base);
        }
        match version {
            "v1" => "https://api.groupme.com/v1",
            "v2" => "https://v2.groupme.com",
            _ => "https://api.groupme.com/v4",
        }
        .to_owned()
    }
    pub(crate) async fn departures(&self) -> Result<Vec<FormerGroup>, String> {
        let me = self.fetch_profile().await?.id;
        let mut seen = HashSet::new();
        let rows = self
            .get::<Vec<Value>>("groups/former")
            .await?
            .ok_or("Former groups unavailable")?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let id = string(&row["id"])?;
                if numeric(&id).is_err() || !seen.insert(id.clone()) {
                    return None;
                }
                let state = row["members"]
                    .as_array()
                    .and_then(|members| {
                        members
                            .iter()
                            .find(|m| string(&m["user_id"]).as_ref() == Some(&me))
                    })
                    .and_then(|m| m["state"].as_str());
                // The former endpoint lists voluntary departures. Explicit restrictions take precedence.
                let eligibility = restriction(&row, &me).unwrap_or_else(|| {
                    match state.or_else(|| row["membership_state"].as_str()) {
                        _ if row["can_rejoin"] == false || row["closed"] == true => {
                            Eligibility::Unavailable
                        }
                        None | Some("exited" | "left") => Eligibility::Left,
                        _ => Eligibility::Unavailable,
                    }
                });
                Some(FormerGroup {
                    id,
                    name: row["name"].as_str().unwrap_or("Unnamed group").to_owned(),
                    eligibility,
                })
            })
            .collect())
    }
    pub(crate) async fn rejoin_group(&self, id: &str) -> Result<Rejoin, String> {
        numeric(id)?;
        let state = self
            .departures()
            .await?
            .into_iter()
            .find(|g| g.id == id)
            .map(|g| g.eligibility)
            .unwrap_or(Eligibility::Unavailable);
        if state != Eligibility::Left {
            return Ok(Rejoin::Inactive(state));
        }
        let response = self
            .http
            .post(format!("{}/groups/join", self.base))
            .header("X-Access-Token", self.token.clone())
            .json(&json!({"group_id":id}))
            .authed(self)
            .await
            .map_err(|_| "Could not confirm the request. Check GroupMe before retrying.")?;
        match response.status().as_u16() {
            202 => return Ok(Rejoin::Inactive(Eligibility::Pending)),
            403 | 404 | 409 => return Ok(Rejoin::Inactive(Eligibility::Denied)),
            200 | 201 | 204 => {}
            _ => return Err("Could not confirm the request. Check GroupMe.".into()),
        }
        let result = response.json::<Value>().await.unwrap_or_default();
        let data = result.get("response").unwrap_or(&result);
        let me = self.fetch_profile().await?.id;
        if let Some(state) = restriction(data, &me) {
            return Ok(Rejoin::Inactive(state));
        }
        let row = self
            .get::<Value>(&format!("groups/{id}"))
            .await?
            .ok_or("Could not verify membership.")?;
        if string(&row["id"]).as_deref() != Some(id) {
            return Err("Unexpected group returned.".into());
        }
        if let Some(state) = restriction(&row, &me) {
            return Ok(Rejoin::Inactive(state));
        }
        let info = details(row)?;
        if info.find(&me).is_none() {
            return Ok(Rejoin::Inactive(Eligibility::Unavailable));
        }
        if let Some(cache) = self.account.cache.get() {
            cache.invalidate("groups").await;
            cache.invalidate(&format!("history/{id}")).await;
        }
        Ok(Rejoin::Active(Box::new(chat_service::Conversation {
            id: id.into(),
            name: info.name,
            photo: info.photo,
            peer: None,
            avatar: None,
            kind: chat_service::Kind::Group {
                members: Some(info.members.len()),
            },
            unread: 0,
            latest: None,
            default_reaction: Default::default(),
        })))
    }
    pub(crate) async fn book(&self) -> Result<Vec<User>, String> {
        let mut all = vec![];
        let mut ids = HashSet::new();
        let mut cursors = HashSet::new();
        let mut since = None;
        loop {
            let mut request = self
                .http
                .get(format!("{}/relationships", self.api_host("v4")))
                .header("X-Access-Token", self.token.clone());
            if let Some(cursor) = &since {
                request = request.query(&[("since", cursor)]);
            }
            let response = request
                .authed(self)
                .await
                .map_err(|_| "Cannot reach contacts")?;
            if response.status() == 204 {
                break;
            }
            let page = response
                .error_for_status()
                .map_err(|_| "GroupMe did not allow access to contacts")?
                .json::<Value>()
                .await
                .map_err(|_| "Could not read contacts")?;
            let rows = page
                .as_array()
                .or_else(|| page["response"].as_array())
                .ok_or("Unexpected contact list")?;
            let Some(last) = rows.last() else { break };
            for v in rows {
                if v["blocked"] != true
                    && v["hidden"] != true
                    && let Some(user) = person(v)
                    && ids.insert(user.id.clone())
                {
                    all.push(user)
                }
            }
            let Some(cursor) = last["created_at_iso8601"].as_str() else {
                break;
            };
            if !cursors.insert(cursor.to_owned()) {
                break;
            }
            since = Some(cursor.to_owned());
        }
        all.sort_by_cached_key(|u| u.name.to_lowercase());
        Ok(all)
    }
    // The account endpoint is a summary. Never interpret a user's own
    // memberships/states as actionable applications.
    pub(crate) async fn pending_summary(&self) -> Result<Vec<(String, usize)>, String> {
        let Some(value) = self.get::<Value>("groups/pending_memberships").await? else {
            return Ok(vec![]);
        };
        let data = [
            "pending_memberships",
            "groups",
            "pending_requests",
            "requests",
        ]
        .iter()
        .find_map(|k| value.get(*k))
        .unwrap_or(&value);
        let error = "Unrecognized request summary.";
        let count = |v: &Value| -> Result<usize, String> {
            let n = [
                "pending_memberships_count",
                "pending_requests_count",
                "pending_count",
                "count",
            ]
            .iter()
            .find_map(|k| v.get(*k))
            .unwrap_or(v);
            n.as_u64()
                .and_then(|n| n.try_into().ok())
                .ok_or_else(|| error.into())
        };
        let mut summary = std::collections::BTreeMap::new();
        match data {
            Value::Array(rows) => {
                for row in rows {
                    let id = string(&row["group_id"])
                        .or_else(|| string(&row["group"]["id"]))
                        .or_else(|| string(&row["id"]))
                        .ok_or(error)?;
                    numeric(&id)?;
                    summary.insert(id, count(row)?);
                }
            }
            Value::Object(map) => {
                for (id, n) in map {
                    numeric(id)?;
                    summary.insert(id.clone(), count(n)?);
                }
            }
            _ => return Err(error.into()),
        }
        Ok(summary.into_iter().filter(|(_, n)| *n > 0).collect())
    }
    pub(crate) async fn pending_memberships(
        &self,
        id: &str,
    ) -> Result<Vec<chat_service::JoinRequest>, String> {
        let me = self.account.user_id.get().ok_or("Sign in first")?;
        if !self.details(id).await?.admin(me) {
            return Err("Only admins can review join requests.".into());
        }
        self.request_list(id).await
    }
    async fn request_list(&self, id: &str) -> Result<Vec<chat_service::JoinRequest>, String> {
        let v = self
            .get::<Value>(&format!("groups/{id}/pending_memberships"))
            .await?
            .ok_or("Requests unavailable")?;
        v.as_array()
            .or_else(|| v["pending_memberships"].as_array())
            .or_else(|| v["join_requests"].as_array())
            .ok_or("Unrecognized request list. Check GroupMe.")?
            .iter()
            .map(|r| {
                let membership = string(&r["membership_id"])
                    .or_else(|| string(&r["id"]))
                    .ok_or("Missing membership")?;
                numeric(&membership)?;
                let user = person(&r["user"])
                    .or_else(|| r.get("user_id").and_then(|_| person(r)))
                    .ok_or("Missing applicant")?;
                Ok(chat_service::JoinRequest {
                    membership,
                    user,
                    answer: string(&r["reason"]["answer"]["response"])
                        .or_else(|| string(&r["join_reason"]["answer"]["response"])),
                    mutuals: r["mutual_groups_count"]
                        .as_u64()
                        .and_then(|n| n.try_into().ok()),
                })
            })
            .collect()
    }
    pub(crate) async fn inactive(&self, id: &str) -> Result<Vec<Member>, String> {
        numeric(id)?;
        let v = self
            .get::<Value>(&format!("groups/{id}/members?filter=inactive"))
            .await?;
        let Some(v) = v else { return Ok(vec![]) };
        Ok(v["memberships"]
            .as_array()
            .ok_or("Former members unavailable")?
            .iter()
            .filter_map(|m| member(m, None, true))
            .collect())
    }
    async fn submit(&self, url: String, body: Option<Value>) -> Result<Value, String> {
        let mut req = self
            .http
            .post(url)
            .header("X-Access-Token", self.token.clone());
        if let Some(v) = body {
            req = req.json(&v)
        }
        let res = req
            .authed(self)
            .await
            .map_err(|_| "Couldn’t confirm the change. Refresh before retrying.")?;
        if !res.status().is_success() {
            return Err(format!(
                "GroupMe declined this change (HTTP {}). Check permissions or use the official app.",
                res.status().as_u16()
            ));
        }
        if res.status() == 204 {
            return Ok(Value::Null);
        }
        let bytes = res.bytes().await.map_err(|_| "Could not verify response")?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|_| "Couldn’t verify the change. Refresh the group.")?;
        if value["meta"]["code"].as_u64().is_some_and(|n| n >= 400) {
            return Err("GroupMe declined this change.".into());
        }
        Ok(value.get("response").cloned().unwrap_or(value))
    }
    pub(crate) async fn create_owned_group(
        &self,
        input: chat_service::NewGroup,
    ) -> Result<chat_service::CreatedGroup, String> {
        let name = input.validate()?;
        let me = self.account.user_id.get().ok_or("Sign in first.")?;
        let mut body = json!({"name":name,"share":false});
        let topic = input.topic.trim();
        if !topic.is_empty() {
            body["description"] = json!(topic);
        }
        if let Some(bytes) = &input.avatar {
            body["image_url"] = json!(self.upload(bytes).await?);
        }
        // A lost response can still mean a group exists. Never replay this write.
        let result = self
            .submit(format!("{}/groups", self.base), Some(body))
            .await;
        if let Some(cache) = self.account.cache.get() {
            cache.invalidate("groups").await;
        }
        let created = result?;
        let unconfirmed = "Couldn’t verify the new group. Refresh your chats before trying again.";
        let id = string(&created["id"]).ok_or(unconfirmed)?;
        numeric(&id).map_err(|_| unconfirmed)?;
        let (mut info, _) = self
            .read_new_group(&id, me)
            .await
            .map_err(|_| unconfirmed)?;
        // Once ownership is verified, a settings failure must never suggest
        // creating a second group. Keep the last verified snapshot instead.
        let mut warning = None;
        if let Some(access) = &input.access {
            if let Err(message) = self.configure_new_group(&id, me, access, &mut info).await {
                warning = Some(message);
            }
            if let Some(cache) = self.account.cache.get() {
                cache.invalidate("groups").await;
            }
        }
        if warning.is_none()
            && ((!topic.is_empty() && info.topic != topic)
                || (input.avatar.is_some() && info.photo.is_none()))
        {
            warning =
                Some("GroupMe didn’t confirm all details. Review the picture and topic.".into());
        }
        Ok(chat_service::CreatedGroup { id, info, warning })
    }

    async fn configure_new_group(
        &self,
        id: &str,
        me: &str,
        access: &chat_service::GroupAccess,
        info: &mut GroupInfo,
    ) -> Result<(), String> {
        let question = access.question.trim();
        let mut data = json!({
            "group_type": if access.open {"private"} else {"closed"},
            "requires_approval": access.approval,
            "visibility": "hidden",
        });
        if access.approval {
            data["show_join_question"] = json!(!question.is_empty());
            if !question.is_empty() {
                data["join_question"] =
                    json!({"type":"join_reason/questions/text","text":question});
            }
        }
        let url = format!("{}/groups/{id}/update", self.base);
        // Only publish to Discover after confirming the requested permissions.
        for publish in [false, true] {
            if publish {
                if !access.searchable {
                    break;
                }
                data = json!({"visibility":"searchable"});
            }
            let result = self.submit(url.clone(), Some(data.clone())).await;
            let (current, open) = self.read_new_group(id, me).await.map_err(
                |_| "Couldn’t verify access. Check Group settings before adding people.",
            )?;
            *info = current;
            let a = &info.admission;
            if result.is_err()
                || open != Some(access.open)
                || a.searchable != Some(publish)
                || a.approval != Some(access.approval)
                || (access.approval && a.ask != Some(!question.is_empty()))
                || (!question.is_empty() && a.question != question)
            {
                return Err(format!(
                    "Check access in Group settings before adding people. {}",
                    result
                        .err()
                        .unwrap_or_else(|| "GroupMe returned different settings.".into())
                ));
            }
        }
        Ok(())
    }

    async fn read_new_group(
        &self,
        id: &str,
        me: &str,
    ) -> Result<(GroupInfo, Option<bool>), String> {
        let unconfirmed = "Group ownership unconfirmed.";
        let group = self
            .get::<Value>(&format!("groups/{id}"))
            .await?
            .ok_or(unconfirmed)?;
        if string(&group["id"]).as_deref() != Some(id)
            || string(&group["creator_user_id"]).as_deref() != Some(me)
        {
            return Err(unconfirmed.into());
        }
        let open = match group["type"]
            .as_str()
            .or_else(|| group["group_type"].as_str())
        {
            Some("private") => Some(true),
            Some("closed") => Some(false),
            _ => None,
        };
        let info = details(group).map_err(|_| unconfirmed)?;
        if !info.owner(me)
            || info.name.is_empty()
            || info.members.len() != 1
            || info.share_url.is_some()
        {
            return Err(unconfirmed.into());
        }
        Ok((info, open))
    }
    async fn add_people(&self, id: &str, users: Vec<User>) -> Result<(), String> {
        let mut members = vec![];
        for u in &users {
            numeric(&u.id)?;
            members.push(json!({"user_id":u.id,"nickname":u.name}))
        }
        let v = self
            .submit(
                format!("{}/groups/{id}/members/add", self.base),
                Some(json!({"members":members})),
            )
            .await
            .map_err(|e| format!("{e} GroupMe may require verification for invitations."))?;
        let job = v["results_id"]
            .as_str()
            .filter(|s| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            })
            .ok_or("No invitation result ID. Check the roster.")?;
        for delay in [0, 350, 800, 1600, 3000] {
            tokio::time::sleep(Duration::from_millis(delay)).await;
            let result = self
                .http
                .get(format!("{}/groups/{id}/members/results/{job}", self.base))
                .header("X-Access-Token", self.token.clone())
                .authed(self)
                .await
                .map_err(|_| "Check the roster for pending invitations.")?;
            if matches!(result.status().as_u16(), 202 | 503) {
                continue;
            }
            let data = result
                .error_for_status()
                .map_err(|_| "Couldn’t verify additions. Check the roster.")?
                .json::<Response<Value>>()
                .await
                .map_err(|_| "Missing addition results.")?
                .response;
            if let Some(list) = data["members"]
                .as_array()
                .or_else(|| data["memberships"].as_array())
                .or_else(|| data.as_array())
            {
                let count = users
                    .iter()
                    .filter(|u| {
                        list.iter()
                            .any(|m| string(&m["user_id"]).as_ref() == Some(&u.id))
                    })
                    .count();
                if count == users.len() {
                    return Ok(());
                }
                return Err(format!(
                    "GroupMe confirmed {count} of {} additions. Check the refreshed roster.",
                    users.len()
                ));
            }
        }
        Err("Invitations are pending. Refresh the roster before retrying.".into())
    }
    pub(crate) async fn manage(&self, id: &str, change: GroupChange) -> Result<(), String> {
        let me = self.account.user_id.get().ok_or("Sign in first")?;
        let mut group = self.details(id).await?;
        if matches!(change, GroupChange::Decide { .. }) && group.admin(me) {
            group.actionable_requests = Some(self.request_list(id).await?);
        }
        group.validate(me, &change)?;
        if let Some(cache) = self.account.cache.get() {
            cache.invalidate("groups").await;
        }
        let root = format!("{}/groups/{id}", self.base);
        let destroy = |mid: &str| {
            format!(
                "{}/groups/{id}/memberships/{mid}/destroy",
                self.api_host("v2")
            )
        };
        match change {
            GroupChange::Decide { requests, approve } => {
                if let [one] = requests.as_slice() {
                    self.submit(
                        format!("{root}/members/{}/approval", one.membership),
                        Some(json!({"approval":approve})),
                    )
                    .await?;
                } else {
                    let ids: Vec<_> = requests.iter().map(|r| &r.membership).collect();
                    let result = self
                        .submit(
                            format!("{root}/members/approvals"),
                            Some(json!({
                                "approval":if approve {"approve"} else {"deny"},
                                "membership_ids":ids
                            })),
                        )
                        .await?;
                    let guid = result["guid"]
                        .as_str()
                        .filter(|v| {
                            !v.is_empty()
                                && v.bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                        })
                        .ok_or("Could not verify decisions. Refresh the list.")?;
                    for attempt in 0..5 {
                        tokio::time::sleep(std::time::Duration::from_millis(500 << attempt)).await;
                        let status = self
                            .get::<Value>(&format!("groups/{id}/members/approvals/{guid}"))
                            .await?
                            .ok_or("Decision status unavailable. Refresh the list.")?;
                        match status["state"].as_str() {
                            Some("completed") => break,
                            Some("failed") => {
                                return Err(
                                    "GroupMe could not process all decisions. Refresh the list."
                                        .into(),
                                );
                            }
                            _ if attempt == 4 => {
                                return Err(
                                    "Decisions are still processing. Refresh the list.".into()
                                );
                            }
                            _ => {}
                        }
                    }
                }
                if self
                    .request_list(id)
                    .await?
                    .iter()
                    .any(|p| requests.iter().any(|r| p.membership == r.membership))
                {
                    return Err(
                        "Some requests are still pending. Refresh before trying again.".into(),
                    );
                }
            }
            GroupChange::Admission { before, after } => {
                let mut data = json!({});
                if before.searchable != after.searchable {
                    data["visibility"] = json!(if after.searchable == Some(true) {
                        "searchable"
                    } else {
                        "hidden"
                    });
                }
                if before.approval != after.approval {
                    data["requires_approval"] = json!(after.approval);
                }
                if before.ask != after.ask {
                    data["show_join_question"] = json!(after.ask);
                }
                if after.ask == Some(false)
                    && (before.ask != after.ask
                        || before.approval != after.approval && after.approval == Some(false))
                {
                    data["show_join_question"] = json!(false);
                    data["join_question"] = Value::Null;
                } else if before.question != after.question {
                    data["join_question"] =
                        json!({"type":"join_reason/questions/text","text":after.question});
                }
                self.submit(format!("{root}/update"), Some(data)).await?;
                let actual = self.details(id).await?.admission;
                if actual.searchable != after.searchable
                    || actual.approval != after.approval
                    || (after.approval == Some(true)
                        && (actual.ask != after.ask
                            || (after.ask == Some(true) && actual.question != after.question)))
                {
                    return Err(
                        "GroupMe returned different admission settings. Refresh before retrying."
                            .into(),
                    );
                }
            }
            GroupChange::Details {
                name,
                topic,
                avatar,
            } => {
                let mut data = json!({});
                if let Some(v) = name {
                    data["name"] = json!(v)
                }
                if let Some(v) = topic {
                    data["description"] = json!(v)
                }
                if let Some(bytes) = avatar {
                    data["image_url"] = json!(self.upload(&bytes).await?)
                }
                self.submit(format!("{root}/update"), Some(data)).await?;
            }
            GroupChange::Personal { nickname, avatar } => {
                let mut data = json!({});
                if let Some(v) = nickname {
                    data["nickname"] = json!(v)
                }
                if let Some(bytes) = avatar {
                    data["avatar_url"] = json!(self.upload(&bytes).await?)
                }
                self.submit(
                    format!("{root}/memberships/update"),
                    Some(json!({"membership":data})),
                )
                .await?;
            }
            GroupChange::Add(users) => return self.add_people(id, users).await,
            GroupChange::Member(action, m) => {
                numeric(&m.id)?;
                numeric(&m.user.id)?;
                match action {
                    MemberAction::Promote | MemberAction::Demote => {
                        let role = if action == MemberAction::Promote {
                            "admin"
                        } else {
                            "user"
                        };
                        self.submit(
                            format!("{root}/members/{}/update", m.id),
                            Some(json!({"role":role})),
                        )
                        .await?;
                    }
                    MemberAction::Transfer => {
                        let results = self
                            .submit(
                                format!("{}/groups/change_owners", self.base),
                                Some(json!({"requests":[{"group_id":id,"owner_id":m.user.id}]})),
                            )
                            .await?;
                        if !results["results"].as_array().is_some_and(|rows| {
                            rows.iter().any(|v| {
                                string(&v["group_id"]).as_deref() == Some(id)
                                    && string(&v["owner_id"]).as_ref() == Some(&m.user.id)
                                    && string(&v["status"]).as_deref() == Some("200")
                            })
                        }) {
                            return Err(
                                "Ownership transfer was not confirmed. Check the roster.".into()
                            );
                        }
                    }
                    MemberAction::Ban => {
                        if !self.inactive(id).await?.contains(&m) {
                            return Err(
                                "This membership changed. Reopen the former members list.".into()
                            );
                        }
                        self.submit(destroy(&m.id), None).await?;
                    }
                    MemberAction::Remove => {
                        self.submit(format!("{root}/members/{}/remove", m.id), None)
                            .await?;
                    }
                }
            }
            GroupChange::Leave => {
                let mid = &group.find(me).ok_or("Membership unavailable")?.id;
                numeric(mid)?;
                self.submit(destroy(mid), None).await?;
            }
            GroupChange::Delete => {
                self.submit(format!("{root}/destroy"), None).await?;
            }
        }
        Ok(())
    }
}
