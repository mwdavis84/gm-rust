#[cfg(windows)]
mod windows;

use crate::api::Session;

pub fn login() -> Result<Session, String> {
    #[cfg(windows)]
    {
        windows::login()
    }
    #[cfg(not(windows))]
    {
        Err("Local HTTPS sign-in currently requires Windows.".into())
    }
}

#[cfg(any(windows, test))]
fn parse_callback(target: &str, state: &str) -> Result<String, String> {
    let (path, query) = target.split_once('?').ok_or("Callback had no parameters")?;
    if path != "/oauth/callback" {
        return Err("Unexpected callback path".into());
    }
    let mut token = None;
    let mut seen_state = false;
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "error" => return Err("GroupMe declined authorization".into()),
            "state" if seen_state || value != state => return Err("Unexpected OAuth state".into()),
            "state" => seen_state = true,
            "access_token" if token.is_some() || value.trim().is_empty() => {
                return Err("Invalid OAuth token parameter".into());
            }
            "access_token" => token = Some(value.into_owned()),
            _ => {}
        }
    }
    // GroupMe does not document state support. The one-use launch cookie is
    // checked separately even when the provider omits state.
    token.ok_or("GroupMe did not return an access token".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callback_decodes_token_and_checks_optional_state() {
        assert_eq!(
            parse_callback("/oauth/callback?access_token=a%2Bb&state=abc", "abc").unwrap(),
            "a+b"
        );
        assert_eq!(
            parse_callback("/oauth/callback?access_token=a", "abc").unwrap(),
            "a"
        );
        for query in [
            "state=abc",
            "access_token=",
            "access_token=a&state=bad",
            "access_token=a&access_token=b",
            "access_token=a&error=denied",
        ] {
            assert!(parse_callback(&format!("/oauth/callback?{query}"), "abc").is_err());
        }
    }
}
