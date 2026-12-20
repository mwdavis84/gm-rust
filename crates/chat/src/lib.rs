//! UI-independent contract. IDs are opaque and unique within one service session.

mod discovery;
mod groups;
mod plans;
use async_trait::async_trait;
pub use bytes::Bytes;
pub use discovery::*;
pub use groups::*;
pub mod campus;
pub use plans::*;
mod showcase;
pub use showcase::*;
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq)]
pub struct PinnedMessage {
    pub id: String,
    pub author: String,
    pub text: String,
    pub deleted: bool,
}

pub type Service = Arc<dyn ChatService>;
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, PartialEq)]
pub struct User {
    pub id: String,
    pub name: String,
    pub photo: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Topic(Topic),
    Group { members: Option<usize> },
    Direct,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Topic {
    pub parent: String,
    pub name: String,
    pub access: TopicAccess,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TopicAccess {
    Members,
    Admins,
    Unknown,
}

#[derive(Clone)]
pub struct Conversation {
    pub peer: Option<String>,
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub avatar: Option<&'static [u8]>,
    pub photo: Option<String>,
    pub default_reaction: Icon,
    pub unread: u32,
    pub latest: Option<Message>,
}

#[derive(Clone)]
pub enum Media {
    Remote(String),
    Encoded(String, Bytes),
    Clip(Bytes, Option<(String, Bytes)>),
    File {
        name: String,
        size: u64,
        source: FileSource,
    },
    Illustration(&'static [u8]),
    Video {
        url: String,
        preview: Option<String>,
    },
}

#[derive(Clone)]
pub enum FileSource {
    Local(Bytes),
    Remote(String),
}

pub const MAX_VIDEO_BYTES: usize = 350 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: usize = 25 * 1024 * 1024;
pub const MAX_FILE_BYTES: usize = 50 * 1024 * 1024;

/// Whether a file name may be uploaded, or suggested when saving an
/// attachment. Unsafe names are saved as `attachment.download` instead.
///
/// The list blocks programs, scripts, installers, shortcuts, add-ins and disk
/// images that run code or carry other files past Mark-of-the-Web when opened.
/// Documents that can hold macros or markup (`docm`, `xlsm`, `html`, `one`, `svg`)
/// stay allowed: people share them routinely, and saved copies are tagged as
/// Internet content on Windows so Office and browsers open them restricted.
pub fn valid_document(name: &str) -> bool {
    const BLOCKED: &str = "action apk app application appref-ms appx appxbundle bash bat bin cer chm cmd com command cpl csh der diagcab dmg exe gadget hta img inx ipa iso isu jar job js jse ksh library-ms lnk msc msh msh1 msh1xml msh2 msh2xml mshxml msi msix msixbundle msp mst osx out pif ppam prg ps1 ps1xml ps2 ps2xml psc1 psc2 py reg rgs run scf scr search-ms searchconnector-ms settingcontent-ms sfx sh url vb vbe vbs vhd vhdx website ws wsc wsf wsh xlam xll zsh";
    !name.trim().is_empty()
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
        && !name
            .trim_end_matches([' ', '.'])
            .rsplit_once('.')
            .is_some_and(|(_, ext)| {
                BLOCKED
                    .split_whitespace()
                    .any(|x| x.eq_ignore_ascii_case(ext))
            })
}

/// One slot per attachment. A transport reports submitted bytes and only marks
/// completion once the service has returned a usable attachment reference.
#[derive(Clone, Default)]
pub struct Progress {
    uploads: Arc<[std::sync::atomic::AtomicU8]>,
    guid: Arc<std::sync::OnceLock<String>>,
    resolved: Arc<std::sync::atomic::AtomicBool>,
}
impl Progress {
    pub fn new(count: usize) -> Self {
        Self {
            uploads: (0..count)
                .map(|_| std::sync::atomic::AtomicU8::new(0))
                .collect(),
            ..Self::default()
        }
    }
    pub fn guid(&self) -> Option<&str> {
        self.guid.get().map(String::as_str)
    }
    /// A definitive rejection or matching echo ends delivery uncertainty.
    pub fn resolve(&self) {
        self.resolved
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
    pub fn uncertain(&self) -> bool {
        self.guid().is_some() && !self.resolved.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn set_guid(&self, guid: String) {
        let _ = self.guid.set(guid);
    }
    pub fn matches(&self, m: &Message) -> bool {
        self.guid()
            .is_some_and(|g| m.source_guid.as_deref() == Some(g))
    }
    pub fn percent(&self, i: usize) -> u8 {
        self.uploads
            .get(i)
            .map_or(0, |v| v.load(std::sync::atomic::Ordering::Relaxed))
    }
    pub fn transferred(&self, i: usize, bytes: usize, total: usize) {
        if let Some(v) = self.uploads.get(i) {
            v.fetch_max(
                (100u64 * bytes as u64 / total.max(1) as u64).min(99) as u8,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
    }
    pub fn finish(&self, i: usize) {
        if let Some(v) = self.uploads.get(i) {
            v.store(100, std::sync::atomic::Ordering::Relaxed);
        }
    }
}
pub const MAX_IMAGES: usize = 10;
pub const GALLERY_PAGE: usize = 40;

/// UTF-8 byte range in the display string. Adapters translate wire offsets.
#[derive(Clone, Debug, PartialEq)]
pub struct Mention {
    pub user_id: String,
    pub range: std::ops::Range<usize>,
}

/// Keep unchanged mentions on either side of an edit. Edited names lose
/// their link, so manually changing a name cannot ping the original user.
pub fn track_edit(old: &str, new: &str, mentions: &mut Vec<Mention>) {
    if mentions.is_empty() || old == new {
        return;
    }
    let prefix = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take_while(|(a, b)| a == b)
        .count()
        .min(old.len().min(new.len()) - prefix);
    mentions.retain_mut(|m| {
        if m.range.start >= old.len() - suffix {
            let delta = new.len() as isize - old.len() as isize;
            m.range = m.range.start.saturating_add_signed(delta)
                ..m.range.end.saturating_add_signed(delta);
        } else if m.range.end > prefix {
            return false;
        }
        new.get(m.range.clone()).is_some()
    });
}

#[derive(Clone, Default)]
pub struct Reply {
    pub attachment: bool,
    pub id: String,
    pub base: String,
    pub sender: String,
    pub text: String,
}
#[derive(Clone, Default)]
pub struct ProfileDetails {
    pub bio: Option<String>,
    pub photos: Vec<Media>,
    pub interests: Vec<String>,
    pub tags: Vec<String>,
    pub schools: Vec<String>,
    pub majors: Vec<String>,
    pub graduation: Option<String>,
    pub spotify_track: Option<String>,
    pub groups: Option<Vec<SharedGroup>>,
}
impl ProfileDetails {
    pub fn song_link(&self) -> Option<String> {
        self.spotify_track
            .as_ref()
            .filter(|id| id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
            .map(|id| format!("https://open.spotify.com/track/{id}"))
    }
}

#[derive(Clone)]
pub struct SharedGroup {
    pub id: String,
    pub name: String,
    pub photo: Option<String>,
}
/// A manually selected static location. No device tracking or geocoding.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    name: String,
    latitude: f64,
    longitude: f64,
}
impl Place {
    pub fn new(name: &str, lat: f64, lng: f64) -> Result<Self> {
        let name = name.trim();
        if name.is_empty() || name.chars().any(char::is_control) {
            return Err("Enter a place name.".into());
        }
        if !(-90.0..=90.0).contains(&lat) {
            return Err("Latitude must be between −90 and 90.".into());
        }
        if !(-180.0..=180.0).contains(&lng) {
            return Err("Longitude must be between −180 and 180.".into());
        }
        Ok(Self {
            name: name.into(),
            latitude: lat,
            longitude: lng,
        })
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn lat(&self) -> f64 {
        self.latitude
    }
    pub fn lng(&self) -> f64 {
        self.longitude
    }
    pub fn coordinates(&self) -> String {
        format!("{}, {}", self.latitude, self.longitude)
    }
}
pub const MESSAGE_LIMIT: usize = 1000;

pub fn message_len(body: &str) -> usize {
    encode_body(body).0.chars().count()
}

pub fn encode_body(body: &str) -> (String, Vec<[u32; 2]>) {
    let mut text = String::new();
    let mut codes = vec![];
    let mut tail = body;
    while let Some((head, rest)) = tail.split_once(":gm_") {
        text.push_str(head);
        if let Some((code, left)) = rest.split_once(':')
            && let Some(Icon::Power(p, i)) = Icon::parse_token(&format!(":gm_{code}:"))
        {
            text.push('�');
            codes.push([p, i]);
            tail = left;
        } else {
            text.push_str(":gm_");
            tail = rest;
        }
    }
    text.push_str(tail);
    (text, codes)
}

#[derive(Clone)]
pub struct MessageEdit {
    pub original: String,
    pub body: String,
    pub mentions: Vec<Mention>,
}

pub fn edit_allowed(sent: i64, now: i64, announcement_admin: bool) -> bool {
    let window = if announcement_admin {
        30 * 86400
    } else {
        15 * 60
    };
    (0..window).contains(&now.saturating_sub(sent))
}

#[derive(Clone, Default)]
pub struct Draft {
    pub place: Option<Place>,
    pub reply: Option<Reply>,
    pub body: String,
    pub images: Vec<Media>,
    pub mentions: Vec<Mention>,
}
#[derive(Clone)]
pub struct GalleryItem {
    pub id: String,
    pub image: Media,
    pub message: Option<Arc<Message>>,
}
#[derive(Clone, Default)]
pub struct GalleryPage {
    pub items: Vec<GalleryItem>,
    pub before: Option<String>,
}

#[derive(Clone)]
pub struct LinkPreview {
    pub external_thumbnail: Option<String>,
    pub url: String,
    pub title: String,
    pub description: String,
    pub image: Option<Media>,
}

#[derive(Clone)]
pub enum Live {
    Typing(String, String, std::time::Instant),
    Seen(String, String),
    Connected,
    Message(String, Box<Message>),
    Changed(String),
    PlanChanged(String, PlanKey),
    Reconnecting,
    Resync,
    /// The service stopped accepting this account's sign-in. The app should
    /// sign out.
    SignedOut,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroupUpdate {
    Topic,
    Role,
    Pin(Option<String>),
    Details,
    Like,
}
#[derive(Clone, Default)]
pub struct GroupSignals {
    pub icon: Icon,
    pub admin: bool,
    pub all: Option<bool>,
    pub categories: Vec<(String, Vec<String>)>,
    pub copilot: Option<String>,
}
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub enum MessageKind {
    #[default]
    Normal,
    System,
    Update(GroupUpdate),
    Plan(PlanKey),
    PlanNotice(PlanKey),
    Joined,
    Left,
    Removed,
    Deleted,
    Deletion(String),
    /// A hidden revision notice targeting the original in this conversation.
    Edit(String),
}
/// An opaque audio key. Resolve it through the originating service only on Play.
#[derive(Clone, Default)]
pub struct VoiceNote {
    pub seconds: Option<u32>,
    pub peaks: Vec<u8>,
    pub audio: Option<String>,
    pub transcript_link: bool,
}
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Revision {
    pub at: i64,
    /// Transport-specific ordering of updates in the same second.
    pub sequence: u128,
}

#[derive(Clone)]
pub struct Message {
    pub edited: Option<Revision>,
    pub voice_notes: Vec<VoiceNote>,
    pub source_guid: Option<String>,
    pub place: Option<Place>,
    pub other_attachment: bool,
    pub kind: MessageKind,
    pub reply: Option<Reply>,
    pub links: Vec<LinkPreview>,
    pub id: String,
    pub author: User,
    pub timestamp: i64,
    pub body: String,
    pub media: Option<Media>,
    pub reactions: Vec<Reaction>,
    pub mentions: Vec<Mention>,
    pub extra_images: Vec<Media>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Unicode(String),
    Power(u32, u32),
}
impl Default for Icon {
    fn default() -> Self {
        Self::Unicode("❤️".into())
    }
}
impl Icon {
    pub fn token(&self) -> String {
        match self {
            Self::Unicode(s) => s.clone(),
            Self::Power(p, i) => format!(":gm_{p}_{i}:"),
        }
    }
    pub fn parse_token(s: &str) -> Option<Self> {
        let (p, i) = s.strip_prefix(":gm_")?.strip_suffix(':')?.split_once('_')?;
        Some(Self::Power(p.parse().ok()?, i.parse().ok()?))
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Reaction {
    pub icon: Icon,
    pub count: usize,
    pub mine: bool,
    pub users: Vec<String>,
}
pub fn replace_reaction(items: &mut Vec<Reaction>, next: Option<Icon>, me: &str) {
    for item in items.iter_mut().filter(|r| r.mine) {
        item.mine = false;
        item.users.retain(|id| id != me);
        item.count = item.count.saturating_sub(1);
    }
    items.retain(|r| r.count > 0);
    if let Some(icon) = next {
        if let Some(item) = items.iter_mut().find(|r| r.icon == icon) {
            item.count += 1;
            item.mine = true;
            item.users.push(me.into());
        } else {
            items.push(Reaction {
                icon,
                count: 1,
                mine: true,
                users: vec![me.into()],
            });
        }
    }
}
#[derive(Clone)]
pub struct Pack {
    pub cover: Option<String>,
    pub id: u32,
    pub name: String,
    pub labels: Vec<String>,
}

pub const PAGE: usize = 40;
#[derive(Clone, Copy, Default)]
pub struct Capabilities {
    pub group_moderation: bool,
    pub send: bool,
    pub like: bool,
    pub images: bool,
    pub edit_profile: bool,
}

/// Each instance is scoped to one signed-in account. History is oldest first.
/// Optional operations fail closed unless the implementation supports them.
/// The result of reopening a remembered sign-in at launch.
#[derive(Clone)]
pub enum Resume {
    /// The stored credential is still accepted.
    Ready(Service),
    /// Nothing is stored, or the service rejected the stored credential and it
    /// was forgotten.
    SignedOut,
    /// The service could not be reached. The credential is kept for a retry.
    Offline(String),
}

#[async_trait]
pub trait ChatService: Send + Sync {
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }
    /// Forget any credential remembered for this account. Called on sign-out.
    async fn sign_out(&self) {}
    async fn plans(&self, _chat: &str, _section: Section, _id: Option<&str>) -> Result<Vec<Plan>> {
        Err("Calendar and polls unavailable".into())
    }
    async fn update_campus(
        &self,
        _school: &str,
        _old: &campus::Settings,
        _new: campus::Settings,
    ) -> Result<campus::Page> {
        Err("Campus editing unavailable.".into())
    }
    async fn campus(&self, _query: campus::Query) -> Result<Option<campus::Page>> {
        Err("Campus unavailable.".into())
    }
    async fn change_plan(
        &self,
        _chat: &str,
        _id: Option<&str>,
        _change: PlanChange,
    ) -> Result<Option<Plan>> {
        Err("Calendar and polls unavailable".into())
    }
    async fn profile(&self) -> Result<User>;
    async fn change_sharing(
        &self,
        _previous: Option<String>,
    ) -> std::result::Result<Showcase, ShareError> {
        Err("Sharing unavailable.".into())
    }
    async fn showcase(&self) -> Result<Showcase> {
        Err("Profile unavailable".into())
    }
    async fn save_showcase(&self, _patch: ShowcasePatch) -> Result<Showcase> {
        Err("Profile editing unavailable".into())
    }
    async fn update_profile(&self, _name: Option<String>, _avatar: Option<Bytes>) -> Result<User> {
        Err("Account profile editing unavailable".into())
    }
    async fn conversations(&self) -> Result<Vec<Conversation>>;
    /// Ordered inbox pins. DMs use the same dm:peer keys as the inbox.
    async fn chat_pins(&self) -> Result<Vec<String>> {
        Err("Chat pin sync unavailable".into())
    }
    async fn replace_chat_pins(&self, _expected: &[String], _order: &[String]) -> Result<()> {
        Err("Chat pin sync unavailable".into())
    }
    async fn refresh_conversations(&self) -> Result<Vec<Conversation>> {
        self.conversations().await
    }
    async fn external_thumbnail(&self, _url: &str) -> Option<Media> {
        None
    }
    async fn preview(&self, _url: &str) -> Option<LinkPreview> {
        None
    }
    fn supports_message_pins(&self) -> bool {
        false
    }
    async fn message_pins(&self, _id: &str) -> Result<Vec<PinnedMessage>> {
        Err("Pinned messages unavailable.".into())
    }
    async fn set_message_pin(&self, _id: &str, _mid: &str, _pin: bool) -> Result<()> {
        Err("Pin changes unavailable.".into())
    }
    async fn directs(&self) -> Result<Vec<Conversation>> {
        Ok(vec![])
    }
    async fn direct(&self, _user: &User) -> Result<Conversation> {
        Err("Direct messages unavailable".into())
    }
    async fn profile_details(&self, _user: &str) -> Result<ProfileDetails> {
        Err("Profile details unavailable".into())
    }
    fn supports_blocks(&self) -> bool {
        false
    }
    async fn blocked_users(&self) -> Result<Vec<String>> {
        Err("Block list unavailable".into())
    }
    async fn block_between(&self, _other: &str) -> Result<bool> {
        Err("Block status unavailable".into())
    }
    async fn set_blocked(&self, _other: &str, _blocked: bool) -> Result<()> {
        Err("Blocking unavailable".into())
    }
    async fn delete(&self, _id: &str, _mid: &str) -> Result<()> {
        Err("Deletion unavailable".into())
    }
    async fn quote(&self, _id: &str, _mid: &str) -> Option<Message> {
        None
    }
    /// If message identifiers are ordered, stop paging after passing a missing quote.
    fn may_precede(&self, _target: &str, _oldest: &str) -> bool {
        true
    }
    fn check_live(&self) {}
    async fn mark_all_read(&self, markers: &[(String, String)]) {
        for (id, last) in markers {
            self.mark_read(id, last).await
        }
    }
    async fn discover(&self, _query: DiscoveryQuery) -> Result<DiscoveryPage> {
        Err("Group discovery is unavailable.".into())
    }
    async fn my_join_requests(&self) -> Result<Vec<Listing>> {
        Err("Pending requests unavailable.".into())
    }
    async fn cancel_join(&self, _id: &str) -> Result<()> {
        Err("Cancellation unavailable.".into())
    }
    async fn invitation_preview(&self, _id: &str, _token: &str) -> Result<Listing> {
        Err("Invitation preview unavailable.".into())
    }
    async fn request_join(
        &self,
        _group: &Listing,
        _token: Option<&str>,
        _answer: &str,
    ) -> Result<JoinStatus> {
        Err("Request access in GroupMe.".into())
    }
    fn supports_join_decisions(&self) -> bool {
        false
    }
    async fn discovery_preview(&self, _id: &str) -> Result<Listing> {
        Err("Preview unavailable.".into())
    }
    async fn mark_read(&self, _id: &str, _last: &str) {}
    async fn listen(&self, _tx: tokio::sync::mpsc::Sender<Live>) {
        std::future::pending::<()>().await;
    }
    fn activity_available(&self, _id: &str) -> bool {
        false
    }
    fn watch_activity(&self, _visible: Vec<(String, bool)>) {}
    fn typing(&self, _id: &str) {}
    async fn history(&self, conversation: &str) -> Result<Vec<Message>>;
    fn supports_edits(&self, _direct: bool) -> bool {
        false
    }
    async fn edit_message(&self, _id: &str, _mid: &str, _edit: MessageEdit) -> Result<Message> {
        Err("Editing is unavailable for this conversation".into())
    }
    async fn send_with_progress(
        &self,
        id: &str,
        draft: Draft,
        progress: Progress,
    ) -> Result<Message> {
        for i in 0..draft.images.len() {
            progress.finish(i);
        }
        self.send(id, draft).await
    }
    async fn file_details(&self, _id: &str, _ids: &[String]) -> Vec<(String, String, u64)> {
        vec![]
    }
    async fn download_file(&self, _chat: &str, _file: &str) -> Result<Bytes> {
        Err("File unavailable".into())
    }
    fn supports_pins(&self) -> bool {
        false
    }
    async fn send(&self, _conversation: &str, _draft: Draft) -> Result<Message> {
        Err("Sending is unavailable for this account".into())
    }
    fn supports_former_groups(&self) -> bool {
        false
    }
    async fn former_groups(&self) -> Result<Vec<FormerGroup>> {
        Err("Former groups unavailable".into())
    }
    async fn rejoin(&self, _id: &str) -> Result<Rejoin> {
        Err("Rejoining unavailable".into())
    }
    async fn group_info(&self, id: &str) -> Result<GroupInfo> {
        let members = self
            .members(id)
            .await?
            .into_iter()
            .map(|user| Member {
                id: String::new(),
                user,
                role: Role::Member,
                status: Status::Active,
            })
            .collect();
        Ok(GroupInfo {
            members,
            ..Default::default()
        })
    }
    async fn contacts(&self) -> Result<Vec<User>> {
        Err("Contacts unavailable".into())
    }
    /// Incoming requests requiring action, grouped by the owning group ID.
    async fn join_request_counts(&self) -> Result<Vec<(String, usize)>> {
        Err("Join request summary unavailable.".into())
    }
    fn supports_group_creation(&self) -> bool {
        false
    }
    async fn create_group(&self, _group: NewGroup) -> Result<CreatedGroup> {
        Err("Group creation unavailable.".into())
    }
    async fn join_requests(&self, id: &str) -> Result<Vec<JoinRequest>> {
        self.group_info(id)
            .await?
            .actionable_requests
            .ok_or("Join requests unavailable".into())
    }
    async fn former(&self, _id: &str) -> Result<Vec<Member>> {
        Err("Former members unavailable".into())
    }
    async fn change_group(&self, _id: &str, _change: GroupChange) -> Result<()> {
        Err("Group changes unavailable".into())
    }
    async fn members(&self, _conversation: &str) -> Result<Vec<User>> {
        Ok(vec![])
    }
    async fn gallery(&self, _conversation: &str, _before: Option<&str>) -> Result<GalleryPage> {
        Ok(GalleryPage::default())
    }
    async fn voice_audio(&self, _key: &str) -> Result<Bytes> {
        Err("Voice note unavailable".into())
    }
    async fn video(&self, _url: &str) -> Result<Bytes> {
        Err("Video unavailable".into())
    }
    async fn older(&self, _conversation: &str, _before: &str) -> Result<Vec<Message>> {
        Ok(vec![])
    }
    async fn cached_history(&self, _conversation: &str) -> Option<Vec<Message>> {
        None
    }
    async fn react(
        &self,
        _conversation: &str,
        _message: &str,
        _choice: Option<Icon>,
    ) -> Result<()> {
        Err("Reactions unavailable".into())
    }
    async fn group_signals(
        &self,
        _id: &str,
        _change: Option<(Icon, Icon)>,
    ) -> Result<GroupSignals> {
        Err("Group reactions unavailable.".into())
    }
    async fn packs(&self) -> Result<Vec<Pack>> {
        Ok(vec![])
    }
    // Resolve asset identity before scheduling so every view can share the same job.
    fn image_key(&self, source: &str, _avatar_px: Option<u32>) -> String {
        source.to_owned()
    }
    fn power_image(&self, _pack: u32, _index: u32) -> Option<Media> {
        None
    }
    async fn image(&self, _key: &str) -> Result<Bytes> {
        Err("Image unavailable".into())
    }
}
impl Message {
    pub fn tombstone(&mut self) {
        self.kind = MessageKind::Deleted;
        self.edited = None;
        self.place = None;
        self.other_attachment = false;
        self.body = "Message deleted".into();
        self.reply = None;
        self.links.clear();
        self.voice_notes.clear();
        self.media = None;
        self.extra_images.clear();
        self.reactions.clear();
        self.mentions.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::valid_document;

    #[test]
    fn programs_shortcuts_add_ins_and_disk_images_are_blocked() {
        for name in [
            "setup.exe",
            "site.URL",
            "deploy.appref-ms",
            "package.msixbundle",
            "app.Appx",
            "fix.diagcab",
            "folder.library-ms",
            "query.search-ms",
            "source.searchconnector-ms",
            "panel.settingcontent-ms",
            "pinned.website",
            "addin.xll",
            "addin.xlam",
            "addin.ppam",
            "photos.ISO",
            "disk.img",
            "drive.vhd",
            "drive.VHDX",
            // Windows drops trailing dots and spaces when it creates a file.
            "invoice.pdf.iso. .",
            "shortcut.url ",
        ] {
            assert!(!valid_document(name), "{name} should be blocked");
        }
    }

    #[test]
    fn common_documents_remain_allowed() {
        for name in [
            "notes.pdf",
            "budget.xlsx",
            "budget.xlsm",
            "letter.docm",
            "deck.pptx",
            "page.html",
            "diagram.svg",
            "photos.zip",
            "README",
            "image.jpeg",
            // An extension only counts after the last dot.
            "iso.standards.pdf",
        ] {
            assert!(valid_document(name), "{name} should be allowed");
        }
    }
}
