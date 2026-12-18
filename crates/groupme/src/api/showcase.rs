use super::*;
use chat_service::{ShareError, Showcase, ShowcasePatch};

#[tokio::test]
async fn share_toggle_requires_fresh_state_and_confirmed_readback() {
    const ON: (&str, u16, &str) = (
        "users/me",
        200,
        r#"{"response":{"id":"42","name":"Sam","share_url":"https://groupme.com/contact/42/old"}}"#,
    );
    const OFF: (&str, u16, &str) = (
        "users/me",
        200,
        r#"{"response":{"id":"42","name":"Sam","share_url":null}}"#,
    );
    const ENABLE: &str = r#"POST users/features/share|{"status":"enable"}"#;
    const DISABLE: &str = r#"POST users/features/share|{"status":"disable"}"#;
    let (s, worker) = super::tests::session_fixture(vec![
        ON,
        ON,
        (DISABLE, 200, "{}"),
        OFF,
        OFF,
        (
            ENABLE,
            200,
            r#"{"share_url":"https://groupme.com/contact/42/new"}"#,
        ),
        (
            "users/me",
            200,
            r#"{"response":{"id":"42","share_url":"https://groupme.com/contact/42/new"}}"#,
        ),
        ON,
        OFF,
        (ENABLE, 403, "{}"),
        OFF,
        (
            ENABLE,
            200,
            r#"{"share_url":"https://groupme.com/contact/42/new"}"#,
        ),
        ON,
        ON,
        (DISABLE, 200, "{}"),
        ON,
        ("users/me", 200, r#"{"response":{"id":"42"}}"#),
    ]);
    s.fetch_profile().await.unwrap();
    let link = Some("https://groupme.com/contact/42/old".to_string());
    let off = s.toggle_sharing(link.clone()).await.unwrap();
    assert!(off.can_toggle && off.share.is_none());
    let on = s.toggle_sharing(None).await.unwrap();
    assert_eq!(
        on.share.as_deref(),
        Some("https://groupme.com/contact/42/new")
    );
    assert!(s.toggle_sharing(on.share).await.is_err());
    assert!(matches!(
        s.toggle_sharing(None).await,
        Err(ShareError::Declined)
    ));
    assert!(
        !read(
            &json!({"id":"42","share_url":null,"share_qr_code_url":"old"}),
            "42"
        )
        .unwrap()
        .can_toggle
    );
    assert!(s.toggle_sharing(None).await.is_err());
    assert!(s.toggle_sharing(link).await.is_err());
    assert!(s.toggle_sharing(None).await.is_err());
    worker.join().unwrap();
}
#[test]
fn link_requires_own_account_and_respects_disabled_sharing() {
    let mut v = json!({"id":"42","share_url":"https://groupme.com/contact/42/abcd","interests":[1234],"song_url":null});
    let fields = read(&v, "42").unwrap();
    assert!(fields.share.is_some());
    assert_eq!(fields.interest_count, Some(1));
    assert_eq!(fields.song.as_deref(), Some(""));
    assert!(fields.bio.is_none() && fields.gallery.is_none());
    assert!(read(&v, "45").is_err());
    for url in [
        "https://groupme.com/contact/43/abcd",
        "https://groupme.com.example/contact/42/abcd",
        "https://groupme.com/contact/42/abcd?token=test",
        "https://groupme.com/contact/42/",
    ] {
        assert!(link(&json!({"share_url":url}), "42").is_none());
    }
    assert!(
        link(
            &json!({"share_url":"https://groupme.com/contact/42/../43/abc"}),
            "42/../43"
        )
        .is_none()
    );
    v["share_enabled"] = json!(false);
    assert!(link(&v, "42").is_none());
}
#[tokio::test]
async fn verify_sparse_clears_order_and_rejected_writes() {
    let (s, worker) = super::tests::session_fixture(vec![
        (
            "users/me",
            200,
            r#"{"response":{"id":"42","name":"Test"}} "#,
        ),
        (
            r#"POST v2/users/42|{"user":{"bio":""}}"#,
            200,
            r#"{"user":{"id":"42"}}"#,
        ),
        (
            "users/me",
            200,
            r#"{"response":{"id":"42","bio":null,"interests":[11],"song_url":"kept"}}"#,
        ),
        (
            r#"POST v2/users/42|{"user":{"photo_urls":["https://i.groupme.com/c","https://i.groupme.com/a","https://i.groupme.com/b"]}}"#,
            200,
            r#"{"user":{"id":"42"}}"#,
        ),
        (
            "users/me",
            200,
            r#"{"response":{"id":"42","photo_urls":["https://i.groupme.com/c","https://i.groupme.com/a","https://i.groupme.com/b"]}}"#,
        ),
        (r#"POST v2/users/42|{"user":{"song_url":""}}"#, 403, "{}"),
        (
            r#"POST v2/users/42|{"user":{"bio":"new"}}"#,
            200,
            r#"{"user":{"id":"42"}}"#,
        ),
        ("users/me", 200, r#"{"response":{"id":"42","bio":"old"}}"#),
    ]);
    s.fetch_profile().await.unwrap();
    let v = s
        .write_showcase(ShowcasePatch {
            bio: Some(String::new()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(v.bio.as_deref(), Some(""));
    assert_eq!(v.song.as_deref(), Some("kept"));
    assert_eq!(v.interest_count, Some(1));
    let photos = ["c", "a", "b"]
        .iter()
        .map(|name| Media::Remote(format!("https://i.groupme.com/{name}")))
        .collect();
    s.write_showcase(ShowcasePatch {
        gallery: Some(photos),
        ..Default::default()
    })
    .await
    .unwrap();
    assert!(
        s.write_showcase(ShowcasePatch {
            song: Some(String::new()),
            ..Default::default()
        })
        .await
        .is_err()
    );
    assert!(
        s.write_showcase(ShowcasePatch {
            bio: Some("new".into()),
            ..Default::default()
        })
        .await
        .is_err()
    );
    worker.join().unwrap();
}
fn link(v: &Value, id: &str) -> Option<String> {
    numeric(id).ok()?;
    if [
        "share_enabled",
        "sharing_enabled",
        "share",
        "profile_sharing_enabled",
    ]
    .iter()
    .any(|k| v.get(k).is_some_and(|x| x != true))
    {
        return None;
    }
    let url = v["share_url"].as_str()?;
    let token = url.strip_prefix(&format!("https://groupme.com/contact/{id}/"))?;
    (!token.is_empty()
        && token.len() <= 128
        && token
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')))
    .then(|| url.to_owned())
}
fn photo(url: &str) -> bool {
    url.strip_prefix("https://i.groupme.com/")
        .is_some_and(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        })
}
fn read(v: &Value, id: &str) -> Result<Showcase, String> {
    if v["id"] != id {
        return Err("Profile did not match this account.".into());
    }
    let field = |k: &str| match v.get(k)? {
        Value::Null => Some(String::new()),
        s => s.as_str().map(str::to_owned),
    };
    Ok(Showcase {
        bio: field("bio"),
        song: field("song_url"),
        gallery: v["photo_urls"].as_array().and_then(|list| {
            list.iter()
                .map(|u| {
                    u.as_str()
                        .filter(|u| photo(u))
                        .map(|u| Media::Remote(u.to_owned()))
                })
                .collect()
        }),
        interest_count: v["interests"].as_array().map(Vec::len),
        share: link(v, id),
        can_toggle: link(v, id).is_some()
            || (v.get("share_url").is_some_and(|u| u.is_null() || u == "")
                && v.get("share_qr_code_url")
                    .is_none_or(|u| u.is_null() || u == "")
                && [
                    "share_enabled",
                    "sharing_enabled",
                    "share",
                    "profile_sharing_enabled",
                ]
                .iter()
                .all(|k| v.get(k).is_none_or(|flag| flag == false))),
    })
}

impl Session {
    async fn current_showcase(&self, id: &str) -> Result<Showcase, String> {
        let v = self
            .get::<Value>("users/me")
            .await?
            .ok_or("Profile unavailable.")?;
        read(&v, id)
    }
    pub(crate) async fn toggle_sharing(
        &self,
        previous: Option<String>,
    ) -> Result<Showcase, ShareError> {
        let account = self.account.profile.lock().await;
        let id = &account.as_ref().ok_or("Sign in first.")?.id;
        numeric(id)?;
        let current = self.current_showcase(id).await?;
        if !current.can_toggle || current.share != previous {
            return Err("Sharing changed. Reopen your profile.".into());
        }
        let enable = previous.is_none();
        let unknown = "Sharing unconfirmed. Check in GroupMe.";
        let response = self
            .http
            .post(format!("{}/users/features/share", self.base))
            .header("X-Access-Token", self.token.clone())
            .json(&json!({"status":if enable{"enable"}else{"disable"}}))
            .authed(self)
            .await
            .map_err(|_| unknown)?;
        match response.status().as_u16() {
            200 | 204 => {}
            400 | 401 | 403 | 422 => return Err(ShareError::Declined),
            _ => return Err(unknown.into()),
        }
        let issued = if enable {
            let v = response.json::<Value>().await.map_err(|_| unknown)?;
            Some(link(v.get("response").unwrap_or(&v), id).ok_or(unknown)?)
        } else {
            None
        };
        let saved = self.current_showcase(id).await.map_err(|_| unknown)?;
        if saved.share != issued {
            return Err(unknown.into());
        }
        if !saved.can_toggle || saved.share.is_some() != enable {
            return Err(unknown.into());
        }
        Ok(saved)
    }
    pub(crate) async fn read_showcase(&self) -> Result<Showcase, String> {
        let account = self.account.profile.lock().await;
        self.current_showcase(&account.as_ref().ok_or("Sign in first.")?.id)
            .await
    }
    pub(crate) async fn write_showcase(&self, patch: ShowcasePatch) -> Result<Showcase, String> {
        patch.validate()?;
        let account = self.account.profile.lock().await;
        let id = &account.as_ref().ok_or("Sign in first.")?.id;
        numeric(id)?;
        let mut body = json!({});
        if let Some(bio) = patch.bio {
            body["bio"] = json!(bio);
        }
        if let Some(song) = patch.song {
            body["song_url"] = json!(song);
        }
        if let Some(gallery) = patch.gallery {
            let mut urls = vec![];
            for m in gallery {
                let url = match m {
                    Media::Remote(u) => u,
                    Media::Encoded(_, bytes) => self.upload(&bytes).await?,
                    _ => return Err("Unsupported photo.".into()),
                };
                if !photo(&url) {
                    return Err("Invalid gallery photo.".into());
                }
                urls.push(url);
            }
            body["photo_urls"] = json!(urls);
        }
        let response = self
            .http
            .post(format!("{}/users/{id}", self.api_host("v2")))
            .header("X-Access-Token", self.token.clone())
            .json(&json!({"user":body}))
            .authed(self)
            .await
            .map_err(|_| "Could not reach GroupMe.")?;
        if !response.status().is_success() {
            return Err("GroupMe declined the profile update.".into());
        }
        let result = response
            .json::<Value>()
            .await
            .map_err(|_| "Could not confirm changes.")?;
        if result["user"]["id"] != *id {
            return Err("Account mismatch.".into());
        }
        // The v2 echo can omit the song and sharing data. Confirm with a fresh account read.
        let saved = self.current_showcase(id).await?;
        for (key, value) in [("bio", &saved.bio), ("song_url", &saved.song)] {
            if let Some(requested) = body.get(key)
                && value.as_deref() != requested.as_str()
            {
                return Err("Could not confirm changes. Reopen to refresh.".into());
            }
        }
        if let Some(urls) = body["photo_urls"].as_array()
            && !saved.gallery.as_ref().is_some_and(|list| {
                list.len() == urls.len()
                    && list
                        .iter()
                        .zip(urls)
                        .all(|(m, u)| matches!(m,Media::Remote(s) if u==s))
            })
        {
            return Err("Could not confirm photo order. Reopen to refresh.".into());
        }
        Ok(saved)
    }
}
