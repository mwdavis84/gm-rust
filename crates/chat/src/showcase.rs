use super::*;

#[derive(Debug)]
pub enum ShareError {
    Declined,
    Unknown(String),
}
impl From<&str> for ShareError {
    fn from(s: &str) -> Self {
        Self::Unknown(s.into())
    }
}
impl From<String> for ShareError {
    fn from(s: String) -> Self {
        Self::Unknown(s)
    }
}
/// Account-only fields. None means the server omitted the field.
#[derive(Clone, Default)]
pub struct Showcase {
    pub bio: Option<String>,
    pub song: Option<String>,
    pub gallery: Option<Vec<Media>>,
    pub interest_count: Option<usize>,
    pub share: Option<String>,
    pub can_toggle: bool,
}
#[derive(Clone, Default)]
pub struct ShowcasePatch {
    pub bio: Option<String>,
    pub song: Option<String>,
    pub gallery: Option<Vec<Media>>,
}
impl ShowcasePatch {
    pub fn validate(&self) -> Result<()> {
        if self.bio.is_none() && self.song.is_none() && self.gallery.is_none() {
            return Err("No changes to save.".into());
        }
        if let Some(link) = &self.song
            && !link.is_empty()
        {
            let track = link
                .strip_prefix("https://open.spotify.com/track/")
                .unwrap_or("")
                .split('?')
                .next()
                .unwrap_or("");
            if track.len() != 22
                || !track.bytes().all(|b| b.is_ascii_alphanumeric())
                || link.chars().any(char::is_whitespace)
            {
                return Err("Use a Spotify track link.".into());
            }
        }
        if self.gallery.as_ref().is_some_and(|g| g.len() < 3) {
            return Err("Keep at least three gallery photos.".into());
        }
        Ok(())
    }
}
