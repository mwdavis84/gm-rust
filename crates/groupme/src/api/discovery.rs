use super::*;
use chat_service::{Directory, DiscoveryPage, DiscoveryQuery, Listing};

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
        pending: v["pending"] == true || v["membership_state"] == "pending",
        approval: v["requires_approval"] == true,
        question: v["join_question"]["text"]
            .as_str()
            .filter(|_| v["show_join_question"] != false)
            .map(str::to_owned),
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
        numeric(id)?;
        let req = self
            .http
            .get(format!("{}/groups/{id}/preview", self.base))
            .header("X-Access-Token", self.token.clone());
        listing(&self.directory_json(req).await?, "Public")
            .filter(|g| g.id == id)
            .ok_or_else(|| "Group preview is unavailable.".into())
    }
}
