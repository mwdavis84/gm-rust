use reqwest::{Client, header::HeaderValue};
use serde::{Deserialize, de::DeserializeOwned};
use std::time::Duration;

#[derive(Deserialize)]
struct Response<T> {
    response: T,
}

#[derive(Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
}

#[derive(Deserialize)]
pub struct Group {
    pub id: String,
    pub name: String,
}

#[derive(Deserialize)]
pub struct Post {
    pub id: String,
    #[serde(default)]
    pub sender_id: Option<String>,
    pub name: Option<String>,
    pub user_id: Option<String>,
    pub text: Option<String>,
    pub created_at: u64,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

#[derive(Deserialize)]
pub struct Attachment {
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Deserialize)]
struct History {
    messages: Vec<Post>,
}

// The token stays in memory. Never derive Debug for credential-bearing objects.
#[derive(Clone)]
pub struct Session {
    http: Client,
    token: HeaderValue,
    base: String,
}

impl Session {
    pub(crate) fn new(token: &str) -> Result<Self, String> {
        let mut token = HeaderValue::from_str(token).map_err(|_| "Invalid access token")?;
        token.set_sensitive(true);
        let http = Client::builder()
            .user_agent(concat!("gm-rust/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|_| "Unable to initialize HTTPS")?;
        Ok(Self {
            http,
            token,
            base: "https://api.groupme.com/v3".into(),
        })
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>, String> {
        let response = self
            .http
            .get(format!("{}/{path}", self.base))
            .header("X-Access-Token", self.token.clone())
            .send()
            .await
            .map_err(|_| "Could not reach GroupMe")?;
        if matches!(response.status().as_u16(), 304 | 204) {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(format!(
                "GroupMe returned HTTP {}",
                response.status().as_u16()
            ));
        }
        response
            .json::<Response<T>>()
            .await
            .map(|r| Some(r.response))
            .map_err(|_| "Unexpected response from GroupMe".into())
    }

    pub async fn fetch_profile(&self) -> Result<Profile, String> {
        self.get("users/me")
            .await?
            .ok_or_else(|| "No profile returned".into())
    }

    pub async fn groups(&self) -> Result<Vec<Group>, String> {
        let mut all = Vec::new();
        for page in 1..=100 {
            let batch: Vec<Group> = self
                .get::<Vec<Group>>(&format!("groups?omit=memberships&page={page}&per_page=50"))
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

    pub async fn fetch_history(&self, id: &str) -> Result<Vec<Post>, String> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err("Invalid group identifier".into());
        }
        let Some(mut history) = self
            .get::<History>(&format!("groups/{id}/messages?limit=40"))
            .await?
        else {
            return Ok(Vec::new());
        };
        history.messages.reverse();
        Ok(history.messages)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod payload_tests {
    use super::*;

    #[test]
    fn accepts_image_only_and_system_posts() {
        let fixture = r#"{"response":{"messages":[{"id":"example","created_at":123,"text":null,"attachments":[{"type":"image"}]}, {"id":"example","created_at":124,"system":true,"text":"Welcome"}]}}"#;
        let history = serde_json::from_str::<Response<History>>(fixture)
            .unwrap()
            .response;
        assert_eq!(history.messages[0].attachments[0].kind, "image");
        assert!(history.messages[1].user_id.is_none());
    }
}
