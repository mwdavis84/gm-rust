//! Browser sign-in. GroupMe only redirects to registered HTTPS callbacks, so the
//! registered callback is a static relay page (see `relay/`) that forwards the
//! query to `crabme://oauth/callback`. The OS starts a second CrabMe process for
//! that link, which hands the URL to this process over a per-user channel
//! ([handoff]) and exits.
mod handoff;
mod scheme;

pub use handoff::forward;
use std::time::Duration;

/// The URL the relay page opens. Only this scheme, host and path are accepted.
pub const CALLBACK: &str = "crabme://oauth/callback";
/// How long a sign-in waits for the browser.
const WAIT: Duration = Duration::from_secs(240);

pub(super) enum Grant {
    Token(String),
    Code(String),
}

/// The public client ID and registered relay URL for this build.
pub(super) struct Config {
    pub id: String,
    pub callback: String,
}

impl Config {
    /// Read `GROUPME_CLIENT_ID` and `GROUPME_CALLBACK_URL`, falling back to
    /// `.local/client-id` and `.local/callback-url` beside Cargo.toml.
    pub fn load() -> Result<Self, String> {
        let id = setting("GROUPME_CLIENT_ID", "client-id")
            .ok_or("Set GROUPME_CLIENT_ID or create .local/client-id")?;
        let callback = setting("GROUPME_CALLBACK_URL", "callback-url")
            .ok_or("Set GROUPME_CALLBACK_URL or create .local/callback-url")?;
        Self::new(id, callback)
    }
    fn new(id: String, callback: String) -> Result<Self, String> {
        if id.is_empty() {
            return Err("Missing client ID".into());
        }
        let url = url::Url::parse(&callback).map_err(|_| "The callback URL is not a URL")?;
        if url.scheme() != "https"
            || url.host_str().is_none_or(str::is_empty)
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("The callback URL must be the HTTPS address of the relay page".into());
        }
        Ok(Self { id, callback })
    }
}

fn setting(variable: &str, file: &str) -> Option<String> {
    std::env::var(variable)
        .ok()
        .or_else(|| {
            let exe = std::env::current_exe().ok()?;
            let root = exe
                .ancestors()
                .nth(3)
                .filter(|p| p.join("Cargo.toml").is_file())?;
            std::fs::read_to_string(root.join(".local").join(file)).ok()
        })
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn nonce() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Could not initialize login")?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn authorize(id: &str, state: &str, verifier: &str) -> String {
    let mut url = url::Url::parse("https://oauth.groupme.com/oauth/authorize").unwrap();
    url.query_pairs_mut()
        .append_pair("client_id", id)
        .append_pair("state", state)
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", &challenge(verifier));
    url.into()
}

/// Run browser sign-in and return GroupMe's access token.
/// What a sign-in callback carried, without any of its values. For
/// `oauth-check` diagnostics only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Received {
    /// The callback returned `state`. It is only accepted when it matches.
    pub state: bool,
    /// GroupMe sent an authorization code, which was exchanged, rather than a
    /// token directly.
    pub code: bool,
}

pub async fn login() -> Result<String, String> {
    login_received().await.map(|(token, _)| token)
}

pub async fn login_received() -> Result<(String, Received), String> {
    let config = Config::load()?;
    let state = nonce()?;
    let verifier = nonce()?;
    // Listen before the browser opens, so the callback has somewhere to go.
    let waiter = handoff::Waiter::bind(&handoff::channel())?;
    scheme::register();
    webbrowser::open(&authorize(&config.id, &state, &verifier))
        .map_err(|_| "Could not start browser")?;
    let expected = state.clone();
    let grant = tokio::task::spawn_blocking(move || {
        waiter
            .wait(WAIT)
            .map(|url| parse_callback(&url, &expected).map(|grant| (grant, has_state(&url))))
    })
    .await
    .map_err(|_| "Login failed")??;
    let (grant, state) = grant?;
    match grant {
        Grant::Token(token) => Ok((token, Received { state, code: false })),
        Grant::Code(code) => exchange(
            "https://oauth.groupme.com/oauth/token",
            &config,
            &code,
            &verifier,
        )
        .await
        .map(|token| (token, Received { state, code: true })),
    }
}

/// Whether an accepted callback carried `state`. `parse_callback` has already
/// rejected any value that did not match.
fn has_state(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| url.query_pairs().any(|(key, _)| key == "state"))
}

fn challenge(verifier: &str) -> String {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use sha2::{Digest, Sha256};
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

// GroupMe can return a code on a later visit even when first consent returned a token.
// Keep this separate from the authenticated REST client. Neither request nor response
// bodies (including provider error text) should be passed through to diagnostics.
async fn exchange(
    endpoint: &str,
    config: &Config,
    code: &str,
    verifier: &str,
) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct Tokens {
        access_token: String,
    }
    let response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|_| "HTTPS setup failed")?
        .post(endpoint)
        .form(&[
            ("client_id", config.id.as_str()),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", config.callback.as_str()),
            ("code_verifier", verifier),
        ])
        .send()
        .await
        .map_err(|_| "Cannot reach GroupMe to finish sign-in")?;
    if !response.status().is_success() {
        return Err(format!(
            "GroupMe could not finish sign-in (HTTP {}). Start a new sign-in.",
            response.status().as_u16()
        ));
    }
    let token = response
        .json::<Tokens>()
        .await
        .map_err(|_| "Invalid GroupMe token response")?
        .access_token;
    if token.trim().is_empty() {
        return Err("Empty GroupMe token response".into());
    }
    Ok(token)
}

/// Validate a `crabme://oauth/callback?...` URL from the relay.
///
/// The documented direct-token flow may omit `state`. Such a callback is only
/// accepted while this process waits for its own sign-in, and only once: the
/// hand-off channel exists for that wait and closes after the first callback.
/// An authorization code always requires the matching state and the PKCE
/// verifier.
fn parse_callback(url: &str, state: &str) -> Result<Grant, String> {
    let url = url::Url::parse(url).map_err(|_| "Invalid callback")?;
    if url.scheme() != "crabme"
        || url.host_str() != Some("oauth")
        || !matches!(url.path(), "/callback" | "/callback/")
        || url.port().is_some()
        || !url.username().is_empty()
    {
        return Err("Unexpected callback address".into());
    }
    let query = url.query().ok_or("Callback had no parameters")?;
    let mut grant = None;
    let mut seen_state = false;
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "error" => return Err("GroupMe declined authorization".into()),
            "state" if seen_state || value != state => return Err("Unexpected OAuth state".into()),
            "state" => seen_state = true,
            "access_token" | "code" if grant.is_some() || value.trim().is_empty() => {
                return Err("Invalid OAuth response".into());
            }
            "access_token" => grant = Some(Grant::Token(value.into_owned())),
            "code" => grant = Some(Grant::Code(value.into_owned())),
            _ => {}
        }
    }
    if matches!(grant, Some(Grant::Code(_))) && !seen_state {
        return Err("Missing OAuth state".into());
    }
    grant.ok_or("GroupMe did not return a token or authorization code".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notes_whether_state_came_back() {
        assert!(has_state(
            "crabme://oauth/callback?access_token=a&state=abc"
        ));
        assert!(!has_state("crabme://oauth/callback?access_token=a"));
        assert!(!has_state("crabme://oauth/callback?access_token=state"));
    }
    #[test]
    fn first_and_returning_login() {
        for query in ["access_token=a%2Bb&state=abc", "access_token=a%2Bb"] {
            for path in ["callback", "callback/"] {
                assert!(
                    matches!(parse_callback(&format!("crabme://oauth/{path}?{query}"),"abc"), Ok(Grant::Token(t)) if t=="a+b")
                );
            }
        }
        assert!(
            matches!(parse_callback("crabme://oauth/callback?state=abc&code=a%2Bb","abc"),Ok(Grant::Code(c)) if c=="a+b")
        );
        for query in [
            "state=abc",
            "code=x",
            "code=&state=abc",
            "code=x&code=y&state=abc",
            "code=x&state=bad",
            "state=abc&code=x&access_token=y",
            "access_token=",
            "access_token=a&state=bad",
            "access_token=a&access_token=b",
            "access_token=a&error=denied",
            "code=a&state=abc&state=abc",
        ] {
            assert!(parse_callback(&format!("crabme://oauth/callback?{query}"), "abc").is_err());
        }
        for url in [
            "crabme://oauth/callback",
            "crabme://other/callback?access_token=a",
            "crabme://oauth/elsewhere?access_token=a",
            "crabme://oauth:1/callback?access_token=a",
            "crabme://user@oauth/callback?access_token=a",
            "https://oauth/callback?access_token=a",
            "not a url",
        ] {
            assert!(parse_callback(url, "abc").is_err(), "{url}");
        }
    }

    #[test]
    fn callback_url_must_be_https() {
        let check = |url: &str| Config::new("client".into(), url.into()).map(|c| c.callback);
        assert!(check("https://crabme.example.app/oauth/callback").is_ok());
        for url in [
            "http://crabme.example.app/oauth/callback",
            "https://localhost:47831/oauth/callback#x",
            "https://user:pass@example.app/cb",
            "crabme://oauth/callback",
            "example.app/oauth/callback",
            "",
        ] {
            assert!(check(url).is_err(), "{url}");
        }
        assert!(Config::new(String::new(), "https://example.app/cb".into()).is_err());
    }

    #[test]
    fn authorize_url_carries_state_and_pkce() {
        let url = url::Url::parse(&authorize("client", "abc", "verifier")).unwrap();
        let pairs: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(url.host_str(), Some("oauth.groupme.com"));
        assert_eq!(pairs["client_id"], "client");
        assert_eq!(pairs["state"], "abc");
        assert_eq!(pairs["code_challenge_method"], "S256");
        assert_eq!(pairs["code_challenge"], challenge("verifier"));
    }

    #[test]
    fn pkce_rfc7636_appendix_b() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
    #[tokio::test]
    async fn exchange_form_and_error_redaction() {
        use std::{
            io::{BufRead, BufReader, Read, Write},
            net::TcpListener,
        };
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/oauth/token", server.local_addr().unwrap());
        let worker = std::thread::spawn(move || {
            for (code, body) in [
                (200, r#"{"access_token":"example"}"#),
                (400, "private body"),
                (200, r#"{"access_token":""}"#),
            ] {
                let (mut conn, _) = server.accept().unwrap();
                let mut reader = BufReader::new(&mut conn);
                let mut lines = reader
                    .by_ref()
                    .lines()
                    .map(Result::unwrap)
                    .take_while(|s| !s.is_empty());
                assert_eq!(lines.next().unwrap(), "POST /oauth/token HTTP/1.1");
                let mut len = 0;
                for line in lines {
                    if let Some(size) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
                        len = size.parse().unwrap();
                    }
                }
                let mut form = vec![0; len];
                reader.read_exact(&mut form).unwrap();
                let fields: std::collections::HashMap<_, _> =
                    url::form_urlencoded::parse(&form).collect();
                assert_eq!(fields["grant_type"], "authorization_code");
                assert_eq!(fields["client_id"], "client");
                assert_eq!(
                    fields["redirect_uri"],
                    "https://relay.example/oauth/callback"
                );
                assert_eq!(fields["code"], "a+b");
                assert_eq!(fields["code_verifier"], "verifier");
                write!(conn,"HTTP/1.1 {code} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        let config = Config::new(
            "client".into(),
            "https://relay.example/oauth/callback".into(),
        )
        .unwrap();
        let call = || exchange(&endpoint, &config, "a+b", "verifier");
        assert_eq!(call().await.unwrap(), "example");
        assert!(!call().await.unwrap_err().contains("private"));
        assert!(call().await.is_err());
        worker.join().unwrap();
    }
}
