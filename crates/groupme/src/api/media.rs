use super::*;
impl Session {
    pub async fn gallery_page(
        &self,
        id: &str,
        before: Option<&str>,
    ) -> Result<GalleryPage, String> {
        let key = self.conversation_key(id)?;
        let mut path = format!("conversations/{key}/gallery?acceptFiles=1&limit={GALLERY_PAGE}");
        if let Some(ts) = before {
            path.push_str("&before=");
            path.extend(url::form_urlencoded::byte_serialize(ts.as_bytes()));
        }
        let Some(page) = self.get::<History>(&path).await? else {
            return Ok(GalleryPage::default());
        };
        let next = page
            .messages
            .last()
            .and_then(|p| p.gallery_ts.clone())
            .filter(|s| Some(s.as_str()) != before);
        let mut items = Vec::new();
        for m in self.convert(id, page.messages) {
            let m = Arc::new(m);
            for (j, image) in m.media.iter().chain(&m.extra_images).enumerate() {
                items.push(GalleryItem {
                    id: format!("{}/{j}", m.id),
                    image: image.clone(),
                    message: Some(m.clone()),
                });
            }
        }
        Ok(GalleryPage {
            items,
            before: next,
        })
    }
    pub(super) async fn upload(&self, bytes: &Bytes) -> Result<String, String> {
        self.upload_progress(bytes, &Default::default(), 0).await
    }
    pub(super) async fn upload_progress(
        &self,
        bytes: &Bytes,
        progress: &chat_service::Progress,
        index: usize,
    ) -> Result<String, String> {
        if bytes.len() > chat_service::MAX_IMAGE_BYTES {
            return Err("Image exceeds 25 MiB".into());
        }
        let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "image/png"
        } else if bytes.starts_with(b"GIF8") {
            "image/gif"
        } else if bytes.starts_with(&[255, 216, 255]) {
            "image/jpeg"
        } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
            "image/webp"
        } else {
            return Err("Unsupported picture format".into());
        };
        let send = |kind: &'static str| {
            self.http
                .post(&self.pictures)
                .header("X-Access-Token", self.token.clone())
                .header("Content-Type", kind)
                .body(files::stream(bytes, progress, index))
                .timeout(Duration::from_secs(180))
                .authed(self)
        };
        let mut r = send(mime).await.map_err(|_| "Image upload failed")?;
        // Legacy pictures service sometimes accepts only the JPEG header,
        // even for a GIF or PNG. Keep the original image payload intact.
        if matches!(r.status().as_u16(), 400 | 415) && mime != "image/jpeg" {
            r = send("image/jpeg")
                .await
                .map_err(|_| "Image upload failed")?;
        }
        if !r.status().is_success() {
            return Err(format!(
                "Image upload returned HTTP {}",
                r.status().as_u16()
            ));
        }
        let data = r
            .json::<Value>()
            .await
            .map_err(|_| "Invalid picture response")?;
        let v = &data["payload"];
        v["picture_url"]
            .as_str()
            .or_else(|| v["url"].as_str())
            .filter(|s| s.starts_with("https://"))
            .map(str::to_owned)
            .ok_or_else(|| "Picture URL missing".into())
    }
}
