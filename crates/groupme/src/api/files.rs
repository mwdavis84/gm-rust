use super::*;
use chat_service::{MAX_FILE_BYTES, Progress, valid_document};
use http_body::{Body, Frame, SizeHint};
use std::{
    pin::Pin,
    task::{Context, Poll},
};

struct Upload {
    remaining: Bytes,
    total: usize,
    progress: Progress,
    slot: usize,
}
impl Body for Upload {
    type Data = Bytes;
    type Error = std::convert::Infallible;
    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        let n = self.remaining.len().min(64 * 1024);
        if n == 0 {
            return Poll::Ready(None);
        }
        let chunk = self.remaining.split_to(n);
        self.progress
            .transferred(self.slot, self.total - self.remaining.len(), self.total);
        Poll::Ready(Some(Ok(Frame::data(chunk))))
    }
    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.remaining.len() as u64)
    }
}
pub(super) fn stream(data: &Bytes, progress: &Progress, slot: usize) -> reqwest::Body {
    reqwest::Body::wrap(Upload {
        remaining: data.clone(),
        total: data.len(),
        progress: progress.clone(),
        slot,
    })
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 160
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
impl Session {
    fn files_base(&self, chat: &str) -> String {
        #[cfg(test)]
        if self.base.starts_with("http://127.0.0.1:") {
            return format!("{}/{chat}", self.base);
        }
        format!("https://file.groupme.com/v1/{chat}")
    }
    pub(super) async fn upload_document(
        &self,
        chat: &str,
        name: &str,
        data: &Bytes,
        progress: &Progress,
        index: usize,
    ) -> Result<Value, String> {
        if !valid_document(name) || data.is_empty() || data.len() > MAX_FILE_BYTES {
            return Err("Unsupported file or larger than 50 MiB.".into());
        }
        let base = self.files_base(chat);
        let response = self
            .http
            .post(format!("{base}/files"))
            .query(&[("name", name)])
            .header("X-Access-Token", self.token.clone())
            .header("Content-Type", "application/octet-stream")
            .timeout(Duration::from_secs(180))
            .body(stream(data, progress, index))
            .authed(self)
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|_| "File upload failed")?
            .json::<Value>()
            .await
            .map_err(|_| "Invalid file response")?;
        // Take only the job identifier. Never follow a response URL with a token.
        let job = response["status_url"]
            .as_str()
            .and_then(|s| url::Url::parse(s).ok())
            .and_then(|u| {
                u.query_pairs()
                    .find(|(k, _)| k == "job")
                    .map(|(_, v)| v.into_owned())
            })
            .filter(|s| valid_id(s))
            .ok_or("Missing file job ID")?;
        for n in 0..90 {
            let result = self
                .http
                .get(format!("{base}/uploadStatus"))
                .header("X-Access-Token", self.token.clone())
                .query(&[("job", &job), ("cnt", &n.to_string())])
                .authed(self)
                .await
                .and_then(|r| r.error_for_status())
                .map_err(|_| "File status unavailable")?
                .json::<Value>()
                .await
                .map_err(|_| "Invalid file status")?;
            match result["status"].as_str() {
                Some("completed" | "complete") => {
                    let id = result["file_id"]
                        .as_str()
                        .filter(|s| valid_id(s))
                        .ok_or("Missing file ID")?;
                    return Ok(json!({"type":"file","file_id":id}));
                }
                Some("error" | "failed" | "cancelled") => {
                    return Err("File processing failed".into());
                }
                _ => tokio::time::sleep(Duration::from_secs(2)).await,
            }
        }
        Err("File processing timed out".into())
    }

    pub(crate) async fn documents(
        &self,
        id: &str,
        ids: &[String],
    ) -> Result<Vec<(String, String, u64)>, String> {
        let ids: Vec<_> = ids.iter().filter(|id| valid_id(id)).collect();
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let base = self.files_base(&self.conversation_key(id)?);
        let rows = self
            .http
            .post(format!("{base}/fileData"))
            .header("X-Access-Token", self.token.clone())
            .json(&json!({"file_ids":ids}))
            .authed(self)
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|_| "File details unavailable")?
            .json::<Vec<Value>>()
            .await
            .map_err(|_| "Invalid file details")?;
        Ok(rows
            .into_iter()
            .filter_map(|v| {
                let data = &v["file_data"];
                let file = v["file_id"]
                    .as_str()
                    .or_else(|| data["file_id"].as_str())
                    .or_else(|| (ids.len() == 1).then(|| ids[0].as_str()))?;
                let name = data["file_name"].as_str()?;
                let size = data["file_size"]
                    .as_u64()
                    .or_else(|| data["file_size"].as_str()?.parse().ok())
                    .unwrap_or(0);
                Some((file.to_owned(), name.to_owned(), size))
            })
            .collect())
    }

    pub(crate) async fn document(&self, id: &str, file: &str) -> Result<Bytes, String> {
        if !valid_id(file) {
            return Err("Invalid file ID".into());
        }
        let base = self.files_base(&self.conversation_key(id)?);
        let mut response = self
            .http
            .get(format!("{base}/files/{file}"))
            .header("X-Access-Token", self.token.clone())
            .timeout(Duration::from_secs(180))
            .authed(self)
            .await
            .map_err(|_| "File unavailable")?;
        if !response.status().is_success() {
            return Err(format!("File unavailable ({})", response.status().as_u16()));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "Incomplete download")? {
            if bytes.len() + chunk.len() > MAX_FILE_BYTES {
                return Err("File exceeds 50 MiB".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes.into())
    }
}
#[cfg(test)]
#[tokio::test]
async fn request_body_reports_chunks_before_confirmation() {
    let progress = Progress::new(1);
    let data = Bytes::from(vec![1; 128 * 1024]);
    let mut body = stream(&data, &progress, 0);
    for expected in [50, 99] {
        let frame = std::future::poll_fn(|cx| Pin::new(&mut body).poll_frame(cx))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(frame.data_ref().unwrap().len(), 64 * 1024);
        assert_eq!(progress.percent(0), expected);
    }
}
