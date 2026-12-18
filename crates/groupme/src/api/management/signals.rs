use super::*;
use chat_service::GroupSignals;

fn parse(v: Value, id: &str, me: &str) -> Result<GroupSignals, String> {
    if string(&v["id"]).as_deref() != Some(id) {
        return Err("Group changed. Reopen settings.".into());
    }
    let icon = match v
        .get("like_icon")
        .ok_or("Group like setting unavailable.")?
    {
        Value::Null => Icon::default(),
        raw => {
            let wire = serde_json::from_value::<WireIcon>(raw.clone())
                .map_err(|_| "Unknown like icon.")?;
            match (
                &*wire.kind,
                wire.pack_id,
                wire.pack_index,
                wire.code.as_deref(),
            ) {
                ("emoji", Some(p), Some(n), _) => Icon::Power(p, n),
                ("unicode", _, _, Some("❤" | "❤️")) => Icon::default(),
                ("unicode", _, _, Some(code)) if !code.is_empty() => Icon::Unicode(code.into()),
                _ => return Err("Unsupported group like icon.".into()),
            }
        }
    };
    let settings = &v["system_message_settings"];
    let categories = [
        ("join_leave", "Membership"),
        ("events", "Events"),
        ("albums", "Albums"),
    ]
    .into_iter()
    .filter_map(|(k, label)| {
        let list = settings["categories"][k].as_array()?;
        Some((
            label.to_owned(),
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        ))
    })
    .collect();
    let mut signals = GroupSignals {
        icon,
        admin: false,
        all: settings["all_notifications"].as_bool(),
        categories,
        copilot: v["bot_settings"]["copilot"]["message_permission"]
            .as_str()
            .map(str::to_owned),
    };
    let g = details(v)?;
    if g.find(me).is_none() {
        return Err("Not a current member.".into());
    }
    signals.admin = g.admin(me);
    Ok(signals)
}
impl Session {
    async fn read_signals(&self, id: &str) -> Result<GroupSignals, String> {
        numeric(id)?;
        let me = self.account.user_id.get().ok_or("Sign in first.")?;
        let data = self
            .get::<Value>(&format!("groups/{id}"))
            .await?
            .ok_or("Group unavailable.")?;
        parse(data, id, me)
    }
    pub(crate) async fn signals(
        &self,
        id: &str,
        change: Option<(Icon, Icon)>,
    ) -> Result<GroupSignals, String> {
        let current = self.read_signals(id).await?;
        let saved = if let Some((old, next)) = change {
            if !current.admin {
                return Err("Only group admins can change the like icon.".into());
            }
            if old != current.icon {
                return Err("The group icon changed. Reopen settings.".into());
            }
            let value = match &next {
                Icon::Power(p, n) => json!({"type":"emoji","pack_id":p,"pack_index":n}),
                _ if next == Icon::default() => json!({"type":"unicode","code":"❤️"}),
                _ => return Err("Choose a PowerUp or reset to the heart.".into()),
            };
            if let Some(cache) = self.account.cache.get() {
                cache.invalidate("groups").await;
            }
            self.submit(
                format!("{}/groups/{id}/update", self.base),
                Some(json!({"like_icon":value})),
            )
            .await?;
            let verified = self.read_signals(id).await?;
            if verified.icon != next {
                return Err("GroupMe did not confirm the new icon.".into());
            }
            verified
        } else {
            current
        };
        self.account
            .defaults
            .write()
            .unwrap()
            .insert(id.to_owned(), saved.icon.clone());
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::tests::session_fixture;
    type Route = (&'static str, u16, &'static str);
    const ME: Route = ("users/me", 200, r#"{"response":{"id":"42","name":"Test"}}"#);
    const OWNER: Route = (
        "groups/8",
        200,
        r#"{"response":{"id":"8","creator_user_id":"42","members":[{"user_id":"42"}],"like_icon":null,"system_message_settings":{"all_notifications":false,"categories":{"join_leave":["admin"]}},"bot_settings":{"copilot":{"message_permission":"members"}}}}"#,
    );
    const POWER: Route = (
        "groups/8",
        200,
        r#"{"response":{"id":"8","members":[{"user_id":"42","roles":["admin"]}],"like_icon":{"type":"emoji","pack_id":1,"pack_index":65}}}"#,
    );
    const SET: Route = (
        r#"POST groups/8/update|{"like_icon":{"type":"emoji","pack_id":1,"pack_index":65}}"#,
        200,
        "{}",
    );
    #[tokio::test]
    async fn verify_group_icon_and_cache_after_each_change() {
        let reset = (
            r#"POST groups/8/update|{"like_icon":{"type":"unicode","code":"❤️"}}"#,
            200,
            "{}",
        );
        let (s, worker) = session_fixture(vec![ME, OWNER, SET, POWER, POWER, reset, OWNER]);
        s.fetch_profile().await.unwrap();
        let icon = Icon::Power(1, 65);
        let saved = s
            .signals("8", Some((Icon::default(), icon.clone())))
            .await
            .unwrap();
        assert_eq!(saved.icon, icon);
        assert_eq!(s.account.defaults.read().unwrap()["8"], icon);
        let saved = s.signals("8", Some((icon, Icon::default()))).await.unwrap();
        assert_eq!(saved.icon, Icon::default());
        assert_eq!(saved.all, Some(false));
        assert_eq!(saved.categories[0].1, ["admin"]);
        assert_eq!(saved.copilot.as_deref(), Some("members"));
        worker.join().unwrap();
    }
    #[tokio::test]
    async fn reject_demoted_or_stale_admin_and_unconfirmed_change() {
        let member = (
            "groups/8",
            200,
            r#"{"response":{"id":"8","members":[{"user_id":"42"}],"like_icon":null}}"#,
        );
        let (s, worker) = session_fixture(vec![ME, member, member, POWER, OWNER, SET, OWNER]);
        s.fetch_profile().await.unwrap();
        assert!(!s.signals("8", None).await.unwrap().admin);
        for reason in ["Only group admins", "changed", "did not confirm"] {
            let err = s
                .signals("8", Some((Icon::default(), Icon::Power(1, 65))))
                .await
                .err()
                .unwrap();
            assert!(err.contains(reason), "{err}");
        }
        worker.join().unwrap();
    }
    #[test]
    fn typed_system_updates_require_a_valid_pin_target() {
        use chat_service::{GroupUpdate as U, MessageKind as K};
        let kind = |name: &str, id: &str, system: bool| {
            serde_json::from_value::<Post>(json!({"id":"1","created_at":1,"system":system,"text":"Update","event":{"type":name,"data":{"message_id":id}}})).unwrap().message("42",&Icon::default()).kind
        };
        assert_eq!(
            kind("message.pinned", "62", true),
            K::Update(U::Pin(Some("62".into())))
        );
        assert_eq!(kind("message.pinned", "../", true), K::Update(U::Pin(None)));
        assert_eq!(kind("group.topic_change", "", true), K::Update(U::Topic));
        assert_eq!(kind("group.role_change_admin", "", false), K::Normal);
    }
}
