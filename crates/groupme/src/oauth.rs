#[cfg(windows)]
mod windows;

#[cfg(any(windows, test))]
pub(super) enum Grant {
    Token(String),
    Code(String),
}

/// Run browser sign-in and return GroupMe's access token.
pub async fn login() -> Result<String, String> {
    #[cfg(windows)]
    {
        let (id, verifier, grant) = tokio::task::spawn_blocking(windows::login)
            .await
            .map_err(|_| "Login failed")??;
        let token = match grant {
            Grant::Token(token) => token,
            Grant::Code(code) => {
                exchange(
                    "https://oauth.groupme.com/oauth/token",
                    &id,
                    &code,
                    &verifier,
                )
                .await?
            }
        };
        Ok(token)
    }
    #[cfg(not(windows))]
    {
        Err("Local HTTPS sign-in currently requires Windows.".into())
    }
}

#[cfg(any(windows, test))]
fn challenge(verifier: &str) -> String {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use sha2::{Digest, Sha256};
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

// GroupMe can return a code on a later visit even when first consent returned a token.
// Keep this separate from the authenticated REST client. Neither request nor response
// bodies (including provider error text) should be passed through to diagnostics.
#[cfg(any(windows, test))]
async fn exchange(endpoint: &str, id: &str, code: &str, verifier: &str) -> Result<String, String> {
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
            ("client_id", id),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", "https://localhost:47831/oauth/callback"),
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

#[cfg(any(windows, test))]
fn parse_callback(target: &str, state: &str) -> Result<Grant, String> {
    let (path, query) = target.split_once('?').ok_or("Callback had no parameters")?;
    if path != "/oauth/callback" {
        return Err("Unexpected callback path".into());
    }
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
    // The documented direct-token flow may omit state. Both paths also require
    // the one-use launch cookie. Require a matching state before exchanging a code.
    if matches!(grant, Some(Grant::Code(_))) && !seen_state {
        return Err("Missing OAuth state".into());
    }
    grant.ok_or("GroupMe did not return a token or authorization code".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_and_returning_login() {
        for query in ["access_token=a%2Bb&state=abc", "access_token=a%2Bb"] {
            assert!(
                matches!(parse_callback(&format!("/oauth/callback?{query}"),"abc"), Ok(Grant::Token(t)) if t=="a+b")
            );
        }
        assert!(
            matches!(parse_callback("/oauth/callback?state=abc&code=a%2Bb","abc"),Ok(Grant::Code(c)) if c=="a+b")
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
            assert!(parse_callback(&format!("/oauth/callback?{query}"), "abc").is_err());
        }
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
                    "https://localhost:47831/oauth/callback"
                );
                assert_eq!(fields["code"], "a+b");
                assert_eq!(fields["code_verifier"], "verifier");
                write!(conn,"HTTP/1.1 {code} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        let call = || exchange(&endpoint, "client", "a+b", "verifier");
        assert_eq!(call().await.unwrap(), "example");
        assert!(!call().await.unwrap_err().contains("private"));
        assert!(call().await.is_err());
        worker.join().unwrap();
    }
}
