use super::*;

/// Only accept the authenticated M4A form observed on the media service.
/// Never submit a token to an attachment-supplied alternate origin.
pub(super) fn voice_source(key: &str) -> bool {
    let Ok(url) = url::Url::parse(key) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str() == Some("m.groupme.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && url.path().ends_with(".m4a")
        && url
            .path_segments()
            .is_some_and(|mut parts| parts.clone().count() == 3 && parts.all(|s| !s.is_empty()))
}
impl Session {
    pub async fn download_voice(&self, key: &str) -> Result<Bytes, String> {
        if !voice_source(key) {
            return Err("Unsupported voice note source".into());
        }
        let audio = self
            .download_media(key, false, true)
            .await
            .map_err(|_| "Voice note unavailable. It may have expired.")?;
        if audio.get(4..8) != Some(b"ftyp") {
            return Err("Unsupported voice note format".into());
        }
        Ok(audio)
    }

    pub async fn catalog(&self) -> Result<Vec<Pack>, String> {
        let cache = self.account.cache.get();
        let data = if let Some(c) = cache
            && let Some(data) = c.json("catalog", DAY).await
        {
            data
        } else {
            let data = self
                .http
                .get("https://powerup.groupme.com/powerups")
                .header("X-Access-Token", self.token.clone())
                .authed(self)
                .await
                .map_err(|_| "Cannot load PowerUps")?
                .error_for_status()
                .map_err(|_| "PowerUps unavailable")?
                .json::<Value>()
                .await
                .map_err(|_| "Invalid catalog")?;
            if let Some(c) = cache {
                c.save("catalog", &data).await;
            }
            data
        };
        let packs = data["powerups"]
            .as_array()
            .ok_or("Invalid PowerUps")?
            .iter()
            .filter_map(|p| {
                let meta = &p["meta"];
                let labels: Vec<_> = meta["transliterations"]
                    .as_array()?
                    .iter()
                    .map(|v| v.as_str().unwrap_or("Emoji").to_owned())
                    .collect();
                (!labels.is_empty()).then_some(Pack {
                    cover: meta["icon"]
                        .as_array()
                        .and_then(|a| a.iter().find_map(|v| v["image_url"].as_str()))
                        .map(str::to_owned),
                    id: meta["pack_id"].as_u64()? as u32,
                    name: p["name"].as_str()?.to_owned(),
                    labels,
                })
            })
            .collect();
        Ok(packs)
    }
    pub async fn download(&self, key: &str, video: bool) -> Result<Bytes, String> {
        self.download_media(key, video, false).await
    }
    async fn download_media(&self, key: &str, video: bool, voice: bool) -> Result<Bytes, String> {
        let url = url::Url::parse(key).map_err(|_| "Invalid image URL")?;
        if video
            && !matches!(
                url.host_str(),
                Some(
                    "v.groupme.com"
                        | "m.groupme.com"
                        | "cdn2.groupme.com"
                        | "cdn.groupme.com"
                        | "video.groupme.com"
                )
            )
        {
            return Err("Unsupported video source".into());
        }
        if url.scheme() != "https"
            || !matches!(
                url.host_str(),
                Some(
                    "m.groupme.com"
                        | "v.groupme.com"
                        | "cdn2.groupme.com"
                        | "cdn.groupme.com"
                        | "video.groupme.com"
                        | "image.groupme.com"
                        | "i.groupme.com"
                        | "powerups.s3.amazonaws.com"
                )
            )
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Unsupported image source".into());
        }
        let cache = self.account.cache.get().filter(|_| !video && !voice);
        if let Some(c) = cache
            && let Some(b) = c.get(key, DAY * 3).await
        {
            return Ok(b.into());
        }
        // Follow only the media service's known CDN handoff. Build a fresh
        // request without credentials, even when the redirect is permanent.
        let mut req = self.http.get(url.clone());
        if url.host_str() == Some("m.groupme.com") {
            req = req.header("X-Access-Token", self.token.clone());
        }
        let mut res = req.send().await.map_err(|_| "Image download failed")?;
        if res.status().is_redirection() {
            let next = res
                .headers()
                .get("location")
                .and_then(|h| url::Url::parse(h.to_str().ok()?).ok())
                .ok_or("Invalid CDN location")?;
            if next.scheme() != "https"
                || !matches!(
                    next.host_str(),
                    Some("cdn2.groupme.com" | "cdn.groupme.com" | "i.groupme.com")
                )
                || next.port().is_some()
                || !next.username().is_empty()
                || next.password().is_some()
            {
                return Err("Unsupported image redirect".into());
            }
            res = self
                .http
                .get(next)
                .send()
                .await
                .map_err(|_| "Image download failed")?;
        }
        if !res.status().is_success() {
            return Err("Image unavailable".into());
        }
        let mut data = Vec::new();
        while let Some(part) = res.chunk().await.map_err(|_| "Incomplete image")? {
            if data.len() + part.len()
                > if video {
                    chat_service::MAX_VIDEO_BYTES
                } else {
                    chat_service::MAX_IMAGE_BYTES
                }
            {
                return Err("Media file too large".into());
            }
            data.extend_from_slice(&part);
        }
        if let Some(c) = cache {
            c.put(key, data.clone()).await;
        }
        Ok(data.into())
    }
}
pub fn original(source: String) -> String {
    if source.starts_with("https://i.groupme.com/") {
        for suffix in [".avatar", ".preview", ".large"] {
            if let Some(base) = source.strip_suffix(suffix) {
                return base.to_owned();
            }
        }
    }
    source
}
pub fn variant(source: &str, avatar: Option<u32>) -> String {
    let Some(filename) = source.strip_prefix("https://i.groupme.com/") else {
        return source.into();
    };
    let base = source
        .strip_suffix(".avatar")
        .or_else(|| source.strip_suffix(".preview"))
        .or_else(|| source.strip_suffix(".large"))
        .unwrap_or(source);
    if filename.to_ascii_lowercase().contains(".gif.") {
        return base.into();
    }
    let suffix = match avatar {
        Some(0..=60) => ".avatar",
        Some(_) => ".preview",
        None => {
            let max = filename
                .split('.')
                .next()
                .and_then(|d| d.split_once('x'))
                .and_then(|(x, y)| Some(x.parse::<u32>().ok()?.max(y.parse().ok()?)));
            if max.is_some_and(|s| s <= 960) {
                ""
            } else {
                ".large"
            }
        }
    };
    format!("{base}{suffix}")
}
