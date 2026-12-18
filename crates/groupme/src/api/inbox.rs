use super::*;
impl Session {
    pub(super) async fn fetch_groups(&self) -> Result<Vec<Group>, String> {
        let mut all = Vec::new();
        for page in 1..=100 {
            let batch: Vec<Group> = self
                .get::<Vec<Group>>(&format!(
                    "groups?omit=memberships&page={page}&per_page=50&include=unread_count"
                ))
                .await?
                .unwrap_or_default();
            let count = all.len();
            for group in batch {
                if !all.iter().any(|g: &Group| g.id == group.id) {
                    all.push(group);
                }
            }
            if all.len() == count {
                break;
            }
        }
        Ok(all)
    }

    pub async fn fetch_profile(&self) -> Result<Profile, String> {
        let mut profile = self.account.profile.lock().await;
        if let Some(me) = profile.as_ref() {
            return Ok(me.clone());
        }
        let me: Profile = self.get("users/me").await?.ok_or("No profile returned")?;
        if self.base == "https://api.groupme.com/v3"
            && let Some(cache) = Cache::open(&me.id).await
        {
            cache.save("profile", &me).await;
            *self.account.reads.lock().await = cache
                .json("read-markers", u64::MAX)
                .await
                .unwrap_or_default();
            let _ = self.account.cache.set(cache);
        }
        let _ = self.account.user_id.set(me.id.clone());
        *profile = Some(me.clone());
        Ok(me)
    }

    pub async fn edit_profile(
        &self,
        name: Option<String>,
        avatar: Option<Bytes>,
    ) -> Result<Profile, String> {
        let mut profile = self.account.profile.lock().await;
        let me = profile.as_ref().ok_or("Sign in first")?;
        let mut body = json!({});
        if let Some(name) = name {
            if name.split_whitespace().count() < 2 {
                return Err("Enter a first and last name.".into());
            }
            body["name"] = json!(name.trim());
        }
        if let Some(bytes) = avatar {
            body["avatar_url"] = json!(self.upload(&bytes).await?);
        }
        if body == json!({}) {
            return Ok(me.clone());
        }
        let response = self
            .post(&me.id, "users/update".into(), Some(body.clone()))
            .await?;
        let saved = response
            .json::<Response<Profile>>()
            .await
            .map_err(|_| "Could not confirm the account profile update.")?
            .response;
        if saved.id != me.id
            || saved.name.trim().is_empty()
            || (body.get("avatar_url").is_some()
                && saved.image_url.as_deref().is_none_or(str::is_empty))
        {
            return Err("Could not verify the updated profile.".into());
        }
        if let Some(cache) = self.account.cache.get() {
            cache.save("profile", &saved).await;
        }
        *profile = Some(saved.clone());
        Ok(saved)
    }

    pub(super) fn advance_count(&self, id: &str, message: &str) {
        let mut counts = self.account.counts.write().unwrap();
        if let Some((head, n)) = counts.get_mut(id)
            && newer(message, head)
        {
            *head = message.to_owned();
            *n = n.saturating_add(1);
        }
    }
    pub async fn remember(&self, id: &str, last: &str) {
        self.remember_many(&[(id.into(), last.into())]).await
    }
    pub async fn remember_many(&self, markers: &[(String, String)]) {
        let mut reads = self.account.reads.lock().await;
        for (id, last) in markers {
            let count = self
                .account
                .counts
                .read()
                .unwrap()
                .get(id)
                .filter(|(head, _)| head == last)
                .map(|(_, n)| *n);
            if let Some((old, old_count)) = reads.get(id)
                && (old == last && (old_count.is_some() || count.is_none()) || newer(old, last))
            {
                continue;
            }
            reads.insert(id.to_owned(), (last.to_owned(), count));
        }
        if let Some(cache) = self.account.cache.get() {
            cache.save("read-markers", &*reads).await
        }
    }
    pub async fn groups(&self, force: bool) -> Result<Vec<Group>, String> {
        let cache = self.account.cache.get();
        let mut groups = if !force
            && let Some(cache) = cache
            && let Some(groups) = cache.json::<Vec<Group>>("groups", 120).await
        {
            groups
        } else {
            let groups = self.fetch_groups().await?;
            if let Some(cache) = cache {
                cache.save("groups", &groups).await;
            }
            groups
        };
        self.append_topics(&mut groups).await;
        let reads = self.account.reads.lock().await;
        let mut counts = self.account.counts.write().unwrap();
        for g in &mut groups {
            if let Some(summary) = &g.messages
                && let Some(head) = &summary.last_message_id
            {
                if let Some(count) = summary.count {
                    counts.insert(g.id.clone(), (head.clone(), count));
                }
                g.unread_count = Some(adjust_unread(
                    reads.get(&g.id),
                    head,
                    summary.count,
                    g.last_read_message_id.as_deref(),
                    g.unread_count,
                ));
            }
        }
        let mut defs = self.account.defaults.write().unwrap();
        for g in &groups {
            defs.insert(
                g.id.clone(),
                g.like_icon.as_ref().map(WireIcon::icon).unwrap_or_default(),
            );
        }
        Ok(groups)
    }
}
