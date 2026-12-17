use super::*;
use chat_service::LinkPreview;

// Use GroupMe's metadata service. Never execute HTML embeds, forward the
// access token to a destination site or automatically load tracking pixels.
fn parse(url: &str, data: &Value) -> Option<LinkPreview> {
    let meta = &data["meta"];
    let title = meta["title"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect::<String>();
    let description = meta["description"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(500)
        .collect::<String>();
    let image = ["thumbnail", "file"]
        .iter()
        .filter_map(|k| data["links"][k][0]["href"].as_str())
        .find(|src| {
            url::Url::parse(src).is_ok_and(|u| {
                u.scheme() == "https"
                    && matches!(
                        u.host_str(),
                        Some(
                            "i.groupme.com"
                                | "m.groupme.com"
                                | "cdn.groupme.com"
                                | "cdn2.groupme.com"
                                | "image.groupme.com"
                        )
                    )
            })
        })
        .map(|s| Media::Remote(s.to_owned()));
    let external_thumbnail = if image.is_none() {
        data["links"]["thumbnail"][0]["href"]
            .as_str()
            .filter(|u| u.starts_with("https://"))
            .map(str::to_owned)
    } else {
        None
    };
    (!title.is_empty()
        || !description.is_empty()
        || image.is_some()
        || external_thumbnail.is_some())
    .then(|| LinkPreview {
        external_thumbnail,
        url: url.into(),
        title,
        description,
        image,
    })
}
impl Session {
    // Only on an explicit click. No GroupMe credentials, cookies, proxy,
    // redirects or second DNS resolution on this independent request.
    pub(crate) async fn thumbnail(&self, src: &str) -> Option<Media> {
        let url = url::Url::parse(src).ok()?;
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        let domain = url.domain()?;
        let key = format!("thumbnail/{src}");
        if let Some(c) = self.account.cache.get()
            && let Some(bytes) = c.get(&key, DAY).await
        {
            return Some(Media::Encoded(key, bytes.into()));
        }
        let addr = tokio::net::lookup_host((domain, 443))
            .await
            .ok()?
            .find(|addr| match addr.ip() {
                std::net::IpAddr::V4(ip) => {
                    !ip.is_private()
                        && !ip.is_loopback()
                        && !ip.is_link_local()
                        && !ip.is_documentation()
                        && !ip.is_multicast()
                        && !matches!(
                            ip.octets(),
                            [0, ..]
                                | [100, 64..=127, ..]
                                | [192, 0, 0, _]
                                | [198, 18..=19, ..]
                                | [240..=255, ..]
                        )
                }
                _ => false,
            })?;
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .resolve(domain, addr)
            .timeout(Duration::from_secs(10))
            .build()
            .ok()?;
        let mut r = client.get(url).send().await.ok()?;
        if !r.status().is_success()
            || !r
                .headers()
                .get("content-type")?
                .to_str()
                .ok()?
                .starts_with("image/")
        {
            return None;
        }
        let mut bytes = vec![];
        while let Some(chunk) = r.chunk().await.ok()? {
            if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        if let Some(c) = self.account.cache.get() {
            c.put(&key, bytes.clone()).await;
        }
        Some(Media::Encoded(key, bytes.into()))
    }
    pub(crate) async fn fetch_preview(&self, url: &str) -> Option<LinkPreview> {
        let target = url::Url::parse(url).ok()?;
        if !matches!(target.scheme(), "http" | "https")
            || !target.has_host()
            || !target.username().is_empty()
            || target.password().is_some()
        {
            return None;
        }
        let key = format!("preview2/{url}");
        if let Some(c) = self.account.cache.get()
            && let Some(v) = c.json::<Value>(&key, DAY).await
        {
            return parse(url, &v);
        }
        static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
        let _permit = LIMIT.acquire().await.ok()?;
        let res = self
            .http
            .get("https://api.groupme.com/v1/urls/preview")
            .header("X-Access-Token", self.token.clone())
            .query(&[("url", url)])
            .authed(self)
            .await
            .ok()?;
        let data = res.error_for_status().ok()?.json::<Value>().await.ok()?;
        let result = parse(url, &data)?;
        if let Some(c) = self.account.cache.get() {
            let thumb = match &result.image {
                Some(Media::Remote(src)) => Some(src),
                _ => result.external_thumbnail.as_ref(),
            };
            c.save(&key,&json!({"meta":{"title":result.title,"description":result.description},"links":{"thumbnail":[{"href":thumb}]}})).await;
        }
        Some(result)
    }
}
#[cfg(test)]
#[test]
fn reads_card_ignoring_html_and_external_images() {
    let data = json!({"html":"embed","meta":{"title":"Example","description":"Caption"},"links":{"thumbnail":[{"href":"https://example.com/pixel"}]}});
    let p = parse("https://example.com", &data).unwrap();
    assert_eq!(p.title, "Example");
    assert!(p.image.is_none());
    assert!(p.external_thumbnail.is_some());
}
