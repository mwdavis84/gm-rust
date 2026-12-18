//! GroupMe transcodes the MP4 asynchronously and returns both the new video
//! and poster URLs. Keep the original draft until the final post succeeds.
use super::{Bytes, Duration, Session, Value, auth::Authed, json};
use reqwest::multipart::{Form, Part};

// Older clients put the MP4 URL in both the message and the attachment.
// Inline downloader cards sometimes use the same path without the resolution suffix.
fn video_key(value: &str) -> Option<String> {
    let url = url::Url::parse(value).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str() != Some("v.groupme.com") {
        return None;
    }
    let path = url.path();
    let path = path.strip_suffix(".mp4").unwrap_or(path);
    let base = match path.rsplit_once('.') {
        Some((base, dim))
            if dim.contains('x')
                && dim
                    .bytes()
                    .all(|c| c.is_ascii_digit() || matches!(c, b'x' | b'r')) =>
        {
            base
        }
        _ => path,
    };
    Some(base.to_owned())
}

pub(super) fn hide_duplicate_links(
    media: &[chat_service::Media],
    voice_urls: &std::collections::HashSet<String>,
    body: &mut String,
    links: &mut Vec<chat_service::LinkPreview>,
    mentions: &mut Vec<chat_service::Mention>,
) {
    let keys: Vec<_> = media
        .iter()
        .filter_map(|m| match m {
            chat_service::Media::Video { url, .. } => video_key(url),
            _ => None,
        })
        .collect();
    if keys.is_empty() && voice_urls.is_empty() {
        return;
    }
    let duplicate = |url: &str| {
        (!voice_urls.is_empty()
            && super::messages::voice_key(url).is_some_and(|k| voice_urls.contains(&k)))
            || video_key(url).is_some_and(|key| keys.contains(&key))
    };
    links.retain(|link| !duplicate(&link.url));
    let mut finder = linkify::LinkFinder::new();
    finder.kinds(&[linkify::LinkKind::Url]);
    let ranges: Vec<_> = finder
        .links(body)
        .filter(|l| duplicate(l.as_str()))
        .map(|l| l.start()..l.end())
        .collect();
    // Work backwards so offsets from the original text stay valid.
    for mut r in ranges.into_iter().rev() {
        let before = body[..r.start].trim_end().len();
        let after = body.len() - body[r.end..].trim_start().len();
        if before == 0 {
            r.start = 0;
            r.end = after;
        } else if after == body.len() {
            r.start = before;
            r.end = after;
        } else if before < r.start {
            r.end = after;
        }
        mentions.retain_mut(|mention| {
            if mention.range.start >= r.end {
                mention.range = mention.range.start - r.len()..mention.range.end - r.len();
                true
            } else {
                mention.range.end <= r.start
            }
        });
        body.replace_range(r, "");
    }
}

const HOST: &str = "https://video.groupme.com";
fn status(job: &Value) -> Result<String, String> {
    let url = job["status_url"]
        .as_str()
        .and_then(|s| url::Url::parse(s).ok())
        .filter(|u| {
            u.origin().ascii_serialization() == HOST
                && u.path() == "/status"
                && u.username().is_empty()
                && u.password().is_none()
        })
        .ok_or("Invalid video processing URL")?;
    url.query_pairs()
        .find(|(k, _)| k == "job")
        .map(|(_, v)| v.into_owned())
        .filter(|v| !v.is_empty() && v.len() < 160)
        .ok_or_else(|| "Missing video job ID".into())
}
impl Session {
    pub(super) async fn upload_clip(
        &self,
        conversation: &str,
        clip: &Bytes,
        progress: &chat_service::Progress,
        index: usize,
    ) -> Result<Value, String> {
        if clip.len() > chat_service::MAX_VIDEO_BYTES || clip.get(4..8) != Some(b"ftyp") {
            return Err("Choose an MP4 under 350 MiB.".into());
        }
        let host = HOST;
        #[cfg(test)]
        let host = if self.base.starts_with("http://127.0.0.1:") {
            self.base.as_str()
        } else {
            host
        };
        let part = Part::stream_with_length(
            super::files::stream(clip, progress, index),
            clip.len() as u64,
        )
        .file_name("video.mp4")
        .mime_str("video/mp4")
        .map_err(|_| "Invalid clip")?;
        let reply = self
            .http
            .post(format!("{host}/transcode"))
            .timeout(Duration::from_secs(180))
            .header("X-Access-Token", self.token.clone())
            .header("X-Conversation-Id", conversation)
            .multipart(Form::new().part("file", part))
            .authed(self)
            .await
            .map_err(|_| "Could not upload video")?;
        if !reply.status().is_success() {
            return Err(format!(
                "Video upload rejected ({})",
                reply.status().as_u16()
            ));
        }
        let job = status(
            &reply
                .json()
                .await
                .map_err(|_| "Missing video upload status")?,
        )?;
        // Reconstruct the URL on the trusted host, never forward the token to a returned URL.
        let finish = tokio::time::Instant::now() + Duration::from_secs(180);
        loop {
            let res = self
                .http
                .get(format!("{host}/status"))
                .query(&[("job", &job)])
                .header("X-Access-Token", self.token.clone())
                .authed(self)
                .await
                .map_err(|_| "Could not check video processing")?;
            if !res.status().is_success() {
                return Err(format!(
                    "Video processing failed ({})",
                    res.status().as_u16()
                ));
            }
            let v: Value = res
                .json()
                .await
                .map_err(|_| "Invalid video processing status")?;
            match v["status"].as_str() {
                Some("complete") => {
                    let field = |key: &str| {
                        v[key]
                            .as_str()
                            .filter(|u| {
                                u.starts_with("https://v.groupme.com/")
                                    || u.starts_with("https://m.groupme.com/")
                            })
                            .ok_or("Missing video or preview URL")
                    };
                    return Ok(
                        json!({"type":"video","url":field("url")?,"preview_url":field("thumbnail_url")?}),
                    );
                }
                Some("error" | "failed" | "cancelled") => {
                    return Err("GroupMe could not process this video.".into());
                }
                _ if tokio::time::Instant::now() >= finish => {
                    return Err("Video processing timed out. The message was not posted.".into());
                }
                _ => tokio::time::sleep(Duration::from_secs(2)).await,
            }
        }
    }
}
#[test]
fn rejects_untrusted_status_host() {
    assert!(
        status(&json!({"status_url":"https://video.groupme.com.example.org/status?job=boo"}))
            .is_err()
    );
}
