//! All fixture data and mutations live in this instance. No I/O, no credentials.
mod directory;
mod fixtures;
mod membership;
mod plans;
use async_trait::async_trait;
use chat_service::*;
use chrono::Utc;
use std::sync::{Mutex, MutexGuard};

#[derive(Clone)]
struct Thread {
    plans: Vec<Plan>,
    group: Option<GroupInfo>,
    former: Vec<Member>,
    info: Conversation,
    messages: Vec<Message>,
}
pub struct LocalService {
    featured_group: String,
    outgoing: Mutex<std::collections::BTreeMap<String, (String, String)>>,
    me: Mutex<User>,
    pinned: Mutex<std::collections::HashMap<String, Vec<String>>>,
    user_id: String,
    showcase: Mutex<Showcase>,
    group_counter: std::sync::atomic::AtomicU64,
    link_counter: std::sync::atomic::AtomicU64,
    campus_profile: Mutex<campus::Settings>,
    chat_pins: Mutex<Vec<String>>,
    threads: Mutex<Vec<Thread>>,
    blocked: Mutex<std::collections::BTreeSet<String>>,
    photos: Mutex<std::collections::HashMap<String, Bytes>>,
    past_groups: Mutex<Vec<(FormerGroup, Thread)>>,
}

fn user(name: &str) -> User {
    User {
        id: format!("local:{name}"),
        name: name.into(),
        photo: None,
    }
}

/// Inert service for the signed-out shell. Never constructs a fixture or grants chat capabilities.
pub struct SignedOut;

#[async_trait]
impl ChatService for SignedOut {
    async fn profile(&self) -> Result<User> {
        Ok(User {
            id: String::new(),
            name: String::new(),
            photo: None,
        })
    }

    async fn conversations(&self) -> Result<Vec<Conversation>> {
        Ok(Vec::new())
    }

    async fn history(&self, _: &str) -> Result<Vec<Message>> {
        Err("Sign in to read messages".into())
    }
}

impl LocalService {
    fn threads(&self) -> Result<MutexGuard<'_, Vec<Thread>>> {
        self.threads
            .lock()
            .map_err(|_| "Local service unavailable".into())
    }
    fn with_thread<T>(&self, id: &str, f: impl FnOnce(&mut Thread) -> Result<T>) -> Result<T> {
        let mut threads = self.threads()?;
        let t = threads
            .iter_mut()
            .find(|t| t.info.id == id)
            .ok_or("Unknown conversation")?;
        f(t)
    }
}

#[async_trait]
impl ChatService for LocalService {
    async fn chat_pins(&self) -> Result<Vec<String>> {
        Ok(self.chat_pins.lock().unwrap().clone())
    }
    async fn replace_chat_pins(&self, expected: &[String], order: &[String]) -> Result<()> {
        let mut current = self.chat_pins.lock().unwrap();
        if current.as_slice() != expected {
            return Err("Pins changed on another device. Refresh to compare.".into());
        }
        *current = order.to_vec();
        Ok(())
    }
    async fn plans(&self, chat: &str, section: Section, id: Option<&str>) -> Result<Vec<Plan>> {
        self.with_thread(chat, |t| {
            Ok(t.plans
                .iter()
                .filter(|p| p.key.0 == section && id.is_none_or(|k| k == p.key.1))
                .cloned()
                .collect())
        })
    }
    async fn update_campus(
        &self,
        school: &str,
        old: &campus::Settings,
        new: campus::Settings,
    ) -> Result<campus::Page> {
        self.save_campus(school, old, new)
    }
    async fn campus(&self, q: campus::Query) -> Result<Option<campus::Page>> {
        self.campus_page(q)
    }
    async fn change_plan(
        &self,
        chat: &str,
        id: Option<&str>,
        change: PlanChange,
    ) -> Result<Option<Plan>> {
        self.with_thread(chat, |t| self.apply_plan(t, id, change).map(Some))
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            group_moderation: true,
            send: true,
            like: true,
            images: true,
            edit_profile: true,
        }
    }
    async fn profile(&self) -> Result<User> {
        Ok(self.me.lock().unwrap().clone())
    }
    async fn change_sharing(
        &self,
        previous: Option<String>,
    ) -> std::result::Result<Showcase, ShareError> {
        let mut value = self.showcase.lock().unwrap();
        if value.share != previous {
            return Err("Sharing changed. Reopen your profile.".into());
        }
        value.share = if previous.is_some() {
            None
        } else {
            let n = self
                .link_counter
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Some(format!("https://groupme.com/contact/000000/FixtureOnly{n}"))
        };
        Ok(value.clone())
    }
    async fn showcase(&self) -> Result<Showcase> {
        Ok(self.showcase.lock().unwrap().clone())
    }
    async fn save_showcase(&self, patch: ShowcasePatch) -> Result<Showcase> {
        patch.validate()?;
        let mut saved = self.showcase.lock().unwrap();
        if let Some(v) = patch.bio {
            saved.bio = Some(v);
        }
        if let Some(v) = patch.song {
            saved.song = Some(v);
        }
        if let Some(v) = patch.gallery {
            saved.gallery = Some(v);
        }
        Ok(saved.clone())
    }
    async fn update_profile(&self, name: Option<String>, avatar: Option<Bytes>) -> Result<User> {
        let mut me = self.me.lock().unwrap();
        if let Some(name) = name {
            if name.split_whitespace().count() < 2 {
                return Err("Enter a first and last name.".into());
            }
            me.name = name.trim().into();
        }
        if let Some(bytes) = avatar {
            let mut photos = self.photos.lock().unwrap();
            let key = format!("account-avatar-{}", photos.len());
            photos.insert(key.clone(), bytes);
            me.photo = Some(key);
        }
        Ok(me.clone())
    }
    async fn conversations(&self) -> Result<Vec<Conversation>> {
        let threads = self.threads()?;
        Ok(threads.iter().filter(|t|!matches!(&t.info.kind,Kind::Topic(topic) if !threads.iter().any(|p|p.info.id==topic.parent)))
            .map(|t| Conversation {
                latest: t.messages.last().cloned(),
                ..t.info.clone()
            })
            .collect())
    }
    async fn discover(&self, q: DiscoveryQuery) -> Result<DiscoveryPage> {
        if q.directory == Directory::Nearby && q.point.is_none() {
            return Err("Choose a location first.".into());
        }
        let mut groups: Vec<_> = [
            "Summit hiking club",
            "Campus cycling",
            "Neighborhood garden",
            "Blue Ridge Crew",
            "Saturday runners",
            "Birding circle",
            "River cleanup",
            "Museum nights",
            "Lake kayaking",
            "Coffee and books",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, name)| Listing {
            id: if i == 3 {
                self.featured_group.clone()
            } else {
                format!("fixture-{i}")
            },
            name: name.into(),
            count: Some(128 - i as u64 * 11),
            category: if i == 1 {
                "Campus"
            } else if q.directory == Directory::Nearby {
                "Nearby"
            } else if i % 2 == 0 {
                "Popular"
            } else {
                "Trending"
            },
            description: if i == 0 {
                "Join weekend day hikes around the Blue Ridge. All experience levels welcome."
            } else {
                "Local meetups, shared plans and conversation."
            }
            .into(),
            pending: self
                .outgoing
                .lock()
                .unwrap()
                .contains_key(&format!("fixture-{i}")),
            approval: matches!(i, 0 | 2),
            ..Default::default()
        })
        .filter(|g| g.name.to_lowercase().contains(&q.keyword.to_lowercase()))
        .collect();
        if q.directory == Directory::Trending {
            groups.reverse();
        }
        let next = (groups.len() > q.offset + 5).then_some(q.offset + 5);
        Ok(DiscoveryPage {
            groups: groups.into_iter().skip(q.offset).take(5).collect(),
            next,
        })
    }
    async fn join_request_counts(&self) -> Result<Vec<(String, usize)>> {
        Ok(self
            .threads()?
            .iter()
            .filter_map(|thread| {
                let group = thread.group.as_ref()?;
                let count = group.actionable_requests.as_ref()?.len();
                (count > 0 && group.admin(&self.user_id)).then(|| (thread.info.id.clone(), count))
            })
            .collect())
    }
    fn supports_group_creation(&self) -> bool {
        true
    }
    async fn create_group(&self, group: chat_service::NewGroup) -> Result<CreatedGroup> {
        self.new_owned_group(group)
    }
    fn supports_join_decisions(&self) -> bool {
        true
    }
    async fn my_join_requests(&self) -> Result<Vec<Listing>> {
        Ok(self
            .outgoing
            .lock()
            .unwrap()
            .iter()
            .map(|(id, (name, _))| Listing {
                id: id.clone(),
                name: name.clone(),
                category: "Group",
                pending: true,
                ..Default::default()
            })
            .collect())
    }
    async fn cancel_join(&self, id: &str) -> Result<()> {
        self.outgoing
            .lock()
            .unwrap()
            .remove(id)
            .map(|_| ())
            .ok_or_else(|| "Request no longer pending.".into())
    }
    async fn invitation_preview(&self, id: &str, token: &str) -> Result<Listing> {
        if id != "900002" || token != "FixtureOnly" {
            return Err("Invalid invitation.".into());
        }
        self.discovery_preview(id).await
    }
    async fn request_join(
        &self,
        g: &Listing,
        token: Option<&str>,
        answer: &str,
    ) -> Result<JoinStatus> {
        let fresh = match token {
            Some(key) => self.invitation_preview(&g.id, key).await?,
            None if g.id.starts_with("fixture-") => self.discovery_preview(&g.id).await?,
            _ => return Err("Invalid invitation.".into()),
        };
        if fresh.question != g.question {
            return Err("Join question changed.".into());
        }
        fresh.validate_answer(answer)?;
        let mut requests = self.outgoing.lock().unwrap();
        requests
            .entry(g.id.clone())
            .or_insert((g.name.clone(), answer.trim().to_owned()));
        Ok(JoinStatus::Pending)
    }
    async fn discovery_preview(&self, id: &str) -> Result<Listing> {
        Ok(Listing {
            id: id.into(),
            name: if id == "900002" {
                "Trail volunteers".into()
            } else {
                String::new()
            },
            approval: matches!(id, "fixture-0" | "fixture-2" | "900002"),
            pending: self.outgoing.lock().unwrap().contains_key(id),
            question: matches!(id, "fixture-0" | "900002")
                .then(|| "What’s your favorite local trail?".into()),
            ..Default::default()
        })
    }
    async fn mark_read(&self, id: &str, _last: &str) {
        let _ = self.with_thread(id, |t| {
            t.info.unread = 0;
            Ok(())
        });
    }
    fn supports_message_pins(&self) -> bool {
        true
    }
    async fn message_pins(&self, id: &str) -> Result<Vec<PinnedMessage>> {
        self.with_thread(id, |t| {
            let pins = self.pinned.lock().unwrap();
            Ok(pins
                .get(id)
                .into_iter()
                .flatten()
                .map(|mid| {
                    let m = t
                        .messages
                        .iter()
                        .find(|m| m.id == *mid && m.kind != MessageKind::Deleted);
                    PinnedMessage {
                        id: mid.clone(),
                        author: m.map_or_else(String::new, |m| m.author.name.clone()),
                        text: m.map_or_else(String::new, |m| m.body.clone()),
                        deleted: m.is_none(),
                    }
                })
                .collect())
        })
    }
    async fn set_message_pin(&self, id: &str, mid: &str, pin: bool) -> Result<()> {
        self.with_thread(id, |t| {
            if t.group
                .as_ref()
                .is_some_and(|g| g.announcement && !g.admin(&self.user_id))
            {
                return Err("Only admins can change these pins.".into());
            }
            let mut pins = self.pinned.lock().unwrap();
            let list = pins.entry(id.into()).or_default();
            if pin {
                if !t
                    .messages
                    .iter()
                    .any(|m| m.id == mid && m.kind == MessageKind::Normal)
                {
                    return Err("Message unavailable.".into());
                }
                if !list.iter().any(|m| m == mid) {
                    list.insert(0, mid.into());
                }
            } else {
                list.retain(|m| m != mid);
            }
            Ok(())
        })
    }
    async fn direct(&self, u: &User) -> Result<Conversation> {
        if u.id == self.user_id {
            return Err("Choose another person".into());
        }
        let mut threads = self.threads()?;
        if let Some(t) = threads.iter().find(|t| t.info.peer.as_ref() == Some(&u.id)) {
            return Ok(t.info.clone());
        }
        let info = Conversation {
            id: format!("dm:{}", u.id),
            name: u.name.clone(),
            peer: Some(u.id.clone()),
            photo: u.photo.clone(),
            kind: Kind::Direct,
            avatar: None,
            default_reaction: Icon::default(),
            latest: None,
            unread: 0,
        };
        threads.push(Thread {
            group: None,
            plans: vec![],
            former: vec![],
            info: info.clone(),
            messages: vec![],
        });
        Ok(info)
    }
    async fn profile_details(&self, user: &str) -> Result<ProfileDetails> {
        let groups = self
            .threads()?
            .iter()
            .filter(|t| t.group.as_ref().is_some_and(|g| g.find(user).is_some()))
            .map(|t| SharedGroup {
                id: t.info.id.clone(),
                name: t.info.name.clone(),
                photo: t.info.photo.clone(),
            })
            .collect();
        let mut details = ProfileDetails {
            groups: Some(groups),
            ..Default::default()
        };
        if user == "local:Jamie Taylor" || user == "local:Maya Chen" {
            details.bio =
                Some("Weekend hiker, film photographer and volunteer trail guide.".into());
            details.tags = vec!["Trail crew".into(), "Volunteer".into()];
            details.interests = vec!["Photography".into(), "Hiking".into()];
            details.schools = vec!["Blue Ridge University".into()];
            details.majors = vec!["Environmental science".into()];
            details.graduation = Some("2027".into());
            details.photos = vec![
                Media::Illustration(include_bytes!("../assets/ridge.svg")),
                Media::Illustration(include_bytes!("../assets/trail.svg")),
            ];
            details.spotify_track = Some("0000000000000000000000".into());
        }
        Ok(details)
    }
    fn supports_blocks(&self) -> bool {
        true
    }
    async fn blocked_users(&self) -> Result<Vec<String>> {
        Ok(self.blocked.lock().unwrap().iter().cloned().collect())
    }
    async fn block_between(&self, other: &str) -> Result<bool> {
        if other == self.user_id || other.is_empty() {
            return Err("Choose another person.".into());
        }
        if other == "local:Offline" {
            return Err("Status unavailable".into());
        }
        Ok(self.blocked.lock().unwrap().contains(other))
    }
    async fn set_blocked(&self, other: &str, blocked: bool) -> Result<()> {
        if other == self.user_id || other.is_empty() || other == "local:Unavailable" {
            return Err("Could not change this block.".into());
        }
        let mut list = self.blocked.lock().unwrap();
        if blocked {
            list.insert(other.into());
        } else {
            list.remove(other);
        }
        Ok(())
    }
    async fn quote(&self, id: &str, mid: &str) -> Option<Message> {
        self.with_thread(id, |t| Ok(t.messages.iter().find(|m| m.id == mid).cloned()))
            .ok()
            .flatten()
    }
    async fn delete(&self, id: &str, mid: &str) -> Result<()> {
        let mut threads = self.threads()?;
        let index = threads
            .iter()
            .position(|t| t.info.id == id)
            .ok_or("Unknown conversation")?;
        let t = &threads[index];
        let pos = t
            .messages
            .iter()
            .position(|m| m.id == mid && m.kind == MessageKind::Normal)
            .ok_or("Message unavailable")?;
        let author = &t.messages[pos].author.id;
        let group = match &t.info.kind {
            Kind::Direct => None,
            Kind::Group { .. } => t.group.as_ref(),
            Kind::Topic(topic) => threads
                .iter()
                .find(|p| p.info.id == topic.parent)
                .and_then(|p| p.group.as_ref()),
        };
        if !group.map_or(author == &self.user_id, |g| {
            g.allows_deletion(&self.user_id, author)
        }) {
            return Err("You can’t delete this message.".into());
        }
        let t = &mut threads[index];
        t.messages[pos].tombstone();
        for m in &mut t.messages {
            if let Some(reply) = &mut m.reply
                && reply.id == mid
            {
                reply.text = "Message deleted".into();
                reply.attachment = false;
            }
        }
        Ok(())
    }
    fn activity_available(&self, id: &str) -> bool {
        id.starts_with("local-") || id == "900001"
    }
    async fn history(&self, id: &str) -> Result<Vec<Message>> {
        self.with_thread(id, |t| {
            t.info.unread = 0;
            Ok(t.messages[t.messages.len().saturating_sub(PAGE)..].to_vec())
        })
    }
    async fn preview(&self, url: &str) -> Option<LinkPreview> {
        (url == "https://example.com/").then(|| LinkPreview {
            url: url.to_owned(),
            title: "Blue Ridge trail guide".into(),
            description: "A local sample card with a mountain view.".into(),
            image: Some(Media::Illustration(include_bytes!("../assets/ridge.svg"))),
            external_thumbnail: None,
        })
    }
    async fn group_signals(&self, id: &str, change: Option<(Icon, Icon)>) -> Result<GroupSignals> {
        self.with_thread(id, |t| {
            let g = t.group.as_ref().ok_or("Choose a group.")?;
            let admin = g.admin(&self.user_id);
            if let Some((old, next)) = change {
                if !admin || old != t.info.default_reaction {
                    return Err("Group permissions or icon changed.".into());
                }
                if next != Icon::default() && !matches!(next, Icon::Power(0, 0..=1)) {
                    return Err("Choose a PowerUp.".into());
                }
                t.info.default_reaction = next;
            }
            Ok(GroupSignals {
                icon: t.info.default_reaction.clone(),
                admin,
                all: Some(false),
                categories: vec![
                    ("Membership".into(), vec!["Joined".into(), "Left".into()]),
                    ("Events".into(), vec!["Created".into()]),
                ],
                copilot: Some("Admins".into()),
            })
        })
    }
    async fn packs(&self) -> Result<Vec<Pack>> {
        Ok(vec![Pack {
            cover: None,
            id: 0,
            name: "Local trails".into(),
            labels: vec!["Sunrise".into(), "Blue ridge".into()],
        }])
    }
    fn power_image(&self, pack: u32, index: u32) -> Option<Media> {
        match (pack, index) {
            (0, 0) => Some(Media::Illustration(include_bytes!("../assets/trail.svg"))),
            (0, 1) => Some(Media::Illustration(include_bytes!("../assets/ridge.svg"))),
            _ => None,
        }
    }
    async fn older(&self, id: &str, before: &str) -> Result<Vec<Message>> {
        self.with_thread(id, |t| {
            let end = t
                .messages
                .iter()
                .position(|m| m.id == before)
                .ok_or("Invalid cursor")?;
            Ok(t.messages[end.saturating_sub(PAGE)..end].to_vec())
        })
    }
    async fn members(&self, id: &str) -> Result<Vec<User>> {
        Ok(self
            .group_info(id)
            .await?
            .members
            .into_iter()
            .map(|m| m.user)
            .collect())
    }
    fn supports_former_groups(&self) -> bool {
        true
    }
    async fn former_groups(&self) -> Result<Vec<FormerGroup>> {
        Ok(self
            .past_groups
            .lock()
            .unwrap()
            .iter()
            .map(|(g, _)| g.clone())
            .collect())
    }
    async fn rejoin(&self, id: &str) -> Result<Rejoin> {
        let uid = self.profile().await?.id;
        let mut threads = self.threads()?;
        let mut past = self.past_groups.lock().unwrap();
        let i = past
            .iter()
            .position(|(g, _)| g.id == id)
            .ok_or("Group unavailable")?;
        if id == "past-4" {
            past[i].0.eligibility = Eligibility::Denied;
        }
        if past[i].0.eligibility != Eligibility::Left {
            return Ok(Rejoin::Inactive(past[i].0.eligibility));
        }
        if past[i]
            .1
            .group
            .as_ref()
            .and_then(|g| g.find(&uid))
            .is_none()
        {
            return Ok(Rejoin::Inactive(Eligibility::Unavailable));
        }
        let (_, thread) = past.remove(i);
        let info = thread.info.clone();
        threads.push(thread);
        Ok(Rejoin::Active(Box::new(info)))
    }
    async fn group_info(&self, id: &str) -> Result<GroupInfo> {
        self.with_thread(id, |t| {
            let mut g = t.group.clone().ok_or("This is a direct chat")?;
            if !g.admin(&self.user_id) {
                g.actionable_requests = None;
            }
            Ok(g)
        })
    }
    async fn former(&self, id: &str) -> Result<Vec<Member>> {
        self.with_thread(id, |t| {
            if t.group.as_ref().is_some_and(|g| g.admin(&self.user_id)) {
                Ok(t.former.clone())
            } else {
                Err("Admin permission required".into())
            }
        })
    }
    async fn contacts(&self) -> Result<Vec<User>> {
        Ok([
            "Alex",
            "Avery Tate",
            "Cameron Hill",
            "Drew Lee",
            "Harper Kelly",
            "Jo Bell",
            "Kai Cruz",
            "Morgan Park",
            "Taylor Blake",
            "Zoe Kim",
        ]
        .into_iter()
        .map(user)
        .collect())
    }
    async fn voice_audio(&self, key: &str) -> Result<Bytes> {
        if key == "fixture:voice" {
            Ok(Bytes::from_static(include_bytes!("../assets/voice.m4a")))
        } else {
            Err("Voice note unavailable".into())
        }
    }
    async fn image(&self, key: &str) -> Result<Bytes> {
        self.photos
            .lock()
            .unwrap()
            .get(key)
            .cloned()
            .ok_or("Image unavailable".into())
    }
    async fn change_group(&self, id: &str, change: GroupChange) -> Result<()> {
        self.apply_group_change(id, change)
    }
    async fn file_details(&self, chat: &str, ids: &[String]) -> Vec<(String, String, u64)> {
        let mut details = vec![];
        for id in ids {
            if let Ok(bytes) = self.download_file(chat, id).await {
                let name = if id == "route" {
                    "Blue Ridge route.txt"
                } else {
                    "Packing list.txt"
                };
                details.push((id.clone(), name.into(), bytes.len() as u64));
            }
        }
        details
    }
    async fn download_file(&self, chat: &str, file: &str) -> Result<Bytes> {
        self.with_thread(chat, |t| {
            if t.messages.iter().any(|m| matches!(&m.media, Some(Media::File{source:FileSource::Remote(id),..}) if id==file)) {
                match file {
                    "route"=>return Ok(Bytes::from_static(b"Trailhead to the overlook, 4 miles round trip.")),
                    "packing"=>return Ok(Bytes::from_static(b"Water, snacks, rain jacket.")),
                    _=>{}
                }
            }
            Err("File unavailable".into())
        })
    }
    async fn gallery(&self, id: &str, before: Option<&str>) -> Result<GalleryPage> {
        self.with_thread(id, |t| {
            let end = match before {
                Some(s) => t
                    .messages
                    .iter()
                    .position(|m| m.id == s)
                    .ok_or("Invalid gallery cursor")?,
                None => t.messages.len(),
            };
            let mut items = vec![];
            let mut cursor = None;
            for m in t.messages[..end].iter().rev() {
                for (j, image) in m.media.iter().chain(&m.extra_images).enumerate() {
                    items.push(GalleryItem {
                        message: Some(std::sync::Arc::new(m.clone())),
                        id: format!("{}/{j}", m.id),
                        image: image.clone(),
                    });
                }
                if items.len() >= GALLERY_PAGE {
                    cursor = Some(m.id.clone());
                    break;
                }
            }
            Ok(GalleryPage {
                items,
                before: cursor,
            })
        })
    }
    async fn send_with_progress(
        &self,
        id: &str,
        draft: Draft,
        progress: chat_service::Progress,
    ) -> Result<Message> {
        // Exercise the same pending UI without making a network request.
        for i in 0..draft.images.len() {
            for n in 1..=12 {
                tokio::time::sleep(std::time::Duration::from_millis(35)).await;
                progress.transferred(i, n, 12);
            }
            progress.finish(i);
        }
        if !draft.images.is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(160)).await;
        }
        self.send(id, draft).await
    }
    fn supports_edits(&self, _direct: bool) -> bool {
        true
    }
    async fn edit_message(&self, id: &str, mid: &str, edit: MessageEdit) -> Result<Message> {
        self.with_thread(id, |t| {
            let announcement_admin = match (&t.info.kind, &t.group) {
                (Kind::Direct, _) => false,
                (Kind::Group { .. }, Some(group)) if !group.announcement => false,
                (Kind::Group { .. }, Some(group)) if group.admin(&self.user_id) => true,
                _ => return Err("Editing is unavailable in this conversation".into()),
            };
            let m = t
                .messages
                .iter_mut()
                .find(|m| m.id == mid)
                .ok_or("Message unavailable")?;
            let now = Utc::now().timestamp();
            if m.author.id != self.user_id
                || m.kind != MessageKind::Normal
                || m.other_attachment
                || !edit_allowed(m.timestamp, now, announcement_admin)
            {
                return Err("Editing is unavailable or the edit window has closed".into());
            }
            if m.body != edit.original
                || edit.body.trim().is_empty()
                || message_len(&edit.body) > MESSAGE_LIMIT
            {
                return Err("Check the original message and new text".into());
            }
            m.body = edit.body;
            m.mentions = edit.mentions;
            m.links.clear();
            m.edited = Some(Revision {
                at: now,
                sequence: m.edited.map_or(1, |v| v.sequence + 1),
            });
            Ok(m.clone())
        })
    }
    fn supports_pins(&self) -> bool {
        true
    }
    async fn send(&self, id: &str, draft: Draft) -> Result<Message> {
        if draft.images.len() > MAX_IMAGES {
            return Err("Choose up to 10 images".into());
        }
        if draft.body.trim().is_empty() && draft.images.is_empty() && draft.place.is_none() {
            return Err("Empty message".into());
        }
        let topic_author = {
            let threads = self.threads()?;
            if let Some(Kind::Topic(topic)) = threads
                .iter()
                .find(|t| t.info.id == id)
                .map(|t| &t.info.kind)
            {
                let parent = threads
                    .iter()
                    .find(|t| t.info.id == topic.parent)
                    .and_then(|p| p.group.as_ref())
                    .ok_or("Parent unavailable")?;
                if topic.access == TopicAccess::Unknown
                    || (topic.access == TopicAccess::Admins && !parent.admin(&self.user_id))
                {
                    return Err("Posting not allowed".into());
                }
                Some(
                    parent
                        .find(&self.user_id)
                        .ok_or("Not a member")?
                        .user
                        .clone(),
                )
            } else {
                None
            }
        };
        self.with_thread(id, |t| {
            let mut images = draft.images.into_iter();
            let message = Message {
                edited: None,
                source_guid: None,
                place: draft.place,
                other_attachment: false,
                kind: MessageKind::Normal,
                reply: draft.reply,
                links: vec![],
                voice_notes: vec![],
                id: format!(
                    "{id}-{}",
                    Utc::now().timestamp_nanos_opt().unwrap_or_default()
                ),
                author: topic_author
                    .or_else(|| {
                        t.group
                            .as_ref()
                            .and_then(|g| g.find(&self.user_id))
                            .map(|m| m.user.clone())
                    })
                    .unwrap_or_else(|| self.me.lock().unwrap().clone()),
                timestamp: Utc::now().timestamp(),
                body: draft.body,
                media: images.next(),
                mentions: draft.mentions,
                reactions: vec![],
                extra_images: images.collect(),
            };
            t.messages.push(message.clone());
            Ok(message)
        })
    }
    async fn react(&self, id: &str, message: &str, choice: Option<Icon>) -> Result<()> {
        self.with_thread(id, |t| {
            let m = t
                .messages
                .iter_mut()
                .find(|m| m.id == message)
                .ok_or("Unknown message")?;
            replace_reaction(&mut m.reactions, choice, &self.user_id);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[tokio::test]
    async fn only_moderators_can_delete_others_messages() {
        let service = LocalService::default();
        let chats = service.conversations().await.unwrap();
        for (index, allowed) in [
            (0, true),
            (1, false),
            (2, true),
            (3, false),
            (68, true),
            (71, false),
        ] {
            let id = &chats[index].id;
            let m = service
                .history(id)
                .await
                .unwrap()
                .into_iter()
                .find(|m| m.author.id != service.user_id && m.kind == MessageKind::Normal)
                .unwrap();
            assert_eq!(service.delete(id, &m.id).await.is_ok(), allowed);
            assert_eq!(
                service.quote(id, &m.id).await.unwrap().kind == MessageKind::Deleted,
                allowed
            );
            assert!(service.delete(id, &m.id).await.is_err());
        }
    }
    #[tokio::test]
    async fn local_service_is_stateful_and_isolated() {
        let service: Service = Arc::new(LocalService::default());
        let chats = service.conversations().await.unwrap();
        assert!(chats.iter().any(|c| c.kind == Kind::Direct));
        let id = &chats[0].id;
        let before = service.history(id).await.unwrap();
        let sent = service
            .send(
                id,
                Draft {
                    body: "Hello".into(),
                    ..Draft::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(sent.author, service.profile().await.unwrap());
        let saved = service.history(id).await.unwrap();
        assert_eq!(saved.len(), PAGE);
        assert_eq!(
            service
                .older(id, &saved[0].id)
                .await
                .unwrap()
                .last()
                .unwrap()
                .id,
            before[0].id
        );
        assert_eq!(saved.last().unwrap().id, sent.id);
        assert_eq!(
            service.conversations().await.unwrap()[0]
                .latest
                .as_ref()
                .unwrap()
                .body,
            "Hello"
        );
        assert_eq!(
            LocalService::default().history(id).await.unwrap().len(),
            before.len()
        );
        assert!(service.send(id, Draft::default()).await.is_err());
        assert!(service.history("missing").await.is_err());
    }

    #[tokio::test]
    async fn images_and_likes_round_trip() {
        let service = LocalService::default();
        let id = &service.conversations().await.unwrap()[0].id;
        let image = service
            .history(id)
            .await
            .unwrap()
            .into_iter()
            .find_map(|m| m.media)
            .unwrap();
        let sent = service
            .send(
                id,
                Draft {
                    body: String::new(),
                    images: vec![image],
                    ..Draft::default()
                },
            )
            .await
            .unwrap();
        assert!(sent.media.is_some());
        for liked in [true, false] {
            service
                .react(id, &sent.id, liked.then(Icon::default))
                .await
                .unwrap();
            assert_eq!(
                service
                    .history(id)
                    .await
                    .unwrap()
                    .last()
                    .unwrap()
                    .reactions
                    .iter()
                    .any(|r| r.mine),
                liked
            );
        }
    }
}
