//! All fixture data and mutations live in this instance. No I/O, no credentials.
mod plans;
use async_trait::async_trait;
use chat_service::*;
use chrono::Utc;
use std::sync::{Mutex, MutexGuard};

struct Thread {
    plans: Vec<Plan>,
    group: Option<GroupInfo>,
    former: Vec<Member>,
    info: Conversation,
    messages: Vec<Message>,
}
pub struct LocalService {
    me: Mutex<User>,
    user_id: String,
    campus_profile: Mutex<campus::Settings>,
    threads: Mutex<Vec<Thread>>,
    photos: Mutex<std::collections::HashMap<String, Bytes>>,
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

impl Default for LocalService {
    fn default() -> Self {
        let me = user("Jamie Taylor");
        let now = Utc::now().timestamp();
        let line = |name: &str, ago: i64, body: &str| Message {
            source_guid: None,
            other_attachment: false,
            kind: MessageKind::Normal,
            reply: None,
            links: vec![],
            id: format!("seed-{ago}"),
            author: user(name),
            timestamp: now - 60 * ago,
            body: body.into(),
            media: None,
            reactions: vec![],
            mentions: vec![],
            extra_images: vec![],
        };
        let mut photo = line(
            "Maya Chen",
            6,
            "Made a little print of the view from last time.",
        );
        photo.media = Some(Media::Illustration(include_bytes!("../assets/ridge.svg")));
        photo.reactions = vec![
            Reaction {
                icon: Icon::default(),
                count: 3,
                mine: true,
                users: vec![me.id.clone(), user("Maya Chen").id, user("Noah Reed").id],
            },
            Reaction {
                icon: Icon::Unicode("🔥".into()),
                count: 2,
                mine: false,
                users: vec![user("Jules Rivera").id, user("Sam").id],
            },
        ];
        let trail = vec![
            line(
                "Noah Reed",
                18,
                "Are we still on for the ridge on Saturday?",
            ),
            line(
                &me.name,
                15,
                "Absolutely. Early start so we catch the sunrise?",
            ),
            photo,
            line("Noah Reed", 3, "Love those colors. I’ll bring the coffee."),
            line("Maya Chen", 0, "Meet at the trailhead at 6?"),
        ];
        let group = |count| Kind::Group {
            members: Some(count),
        };
        let mut threads: Vec<_> = [
            ("Blue Ridge Crew", group(8), trail, 0),
            (
                "Jules Rivera",
                Kind::Direct,
                vec![line("Jules Rivera", 24, "I found those concert tickets!")],
                2,
            ),
            (
                "Family",
                group(6),
                vec![line("Chris", 48, "Sunday lunch at our place?")],
                0,
            ),
            (
                "Pick-up Soccer",
                group(16),
                vec![line("Sam", 72, "Field 2 is open tonight.")],
                3,
            ),
            (
                "Maya Chen",
                Kind::Direct,
                vec![line("Maya Chen", 1440, "Just sent you the final version.")],
                0,
            ),
            (
                "Film Club",
                group(12),
                vec![line("Alex", 1450, "Let’s do the 7:30 showing.")],
                0,
            ),
            (
                "Noah Reed",
                Kind::Direct,
                vec![line(&me.name, 2880, "Thanks for the ride!")],
                0,
            ),
            (
                "Coffee Run",
                group(4),
                vec![line("Jules", 4320, "The new place has a patio.")],
                0,
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, kind, messages, unread))| Thread {
            group: None,
            plans: vec![],
            former: vec![],
            info: Conversation {
                peer: (kind == Kind::Direct).then(|| user(name).id),
                id: format!("local-{i}"),
                name: name.into(),
                kind,
                unread,
                photo: None,
                default_reaction: Icon::default(),
                avatar: (i == 0).then_some(include_bytes!("../assets/trail.svg").as_slice()),
                latest: None,
            },
            messages,
        })
        .collect();
        for n in 8..72 {
            let mut info = threads[3].info.clone();
            info.id = format!("local-{n}");
            info.name = format!(
                "{} · {}",
                [
                    "Weekend walks",
                    "Reading group",
                    "Travel plans",
                    "Neighbors",
                    "Sketch club"
                ][n % 5],
                n
            );
            info.unread = 0;
            threads.push(Thread {
                group: None,
                plans: vec![],
                former: vec![],
                info,
                messages: vec![line(
                    "Alex",
                    5000 + n as i64,
                    "Will everyone be around next week?",
                )],
            });
        }
        for (i, t) in threads.iter_mut().enumerate() {
            let start = (now - t.messages[0].timestamp) / 60;
            let mut past:Vec<_>=(1..=if i==0 {2000} else {80}).rev().map(|n|{
                let (name,body)=match n%6 {
                  0=>("Alex","What time should we meet?"),
                  1=>("Noah Reed","See you there!"),
                  2=>("Maya Chen","I’ll send the details this afternoon. We have a few options if the weather changes, so let me know what works best for you."),
                  3=>(&*me.name,"I can make it a little earlier if that helps."),
                  4=>("Sam","Sounds great to me."),
                  _=>("Jules","How about Saturday morning?"),
                };
                line(name,start+n*11,body)
            }).collect();
            if i < 2 {
                for (offset, file) in [(43, "route"), (57, "packing"), (66, "expired")] {
                    let n = past.len() - offset;
                    past[n].media = Some(Media::File {
                        source: FileSource::Remote(file.into()),
                        name: "Attachment".into(),
                        size: 0,
                    });
                }
                if i == 1 {
                    past[10].media =
                        Some(Media::Illustration(include_bytes!("../assets/trail.svg")));
                }
            }
            if i == 0 {
                for (n, m) in past.iter_mut().enumerate().step_by(18) {
                    m.media = Some(Media::Illustration(if n % 36 == 0 {
                        include_bytes!("../assets/ridge.svg")
                    } else {
                        include_bytes!("../assets/trail.svg")
                    }));
                }
            }
            past.append(&mut t.messages);
            if t.info.kind == Kind::Direct {
                for m in &mut past {
                    if m.author.id != me.id {
                        m.author = user(&t.info.name)
                    }
                }
            }
            if t.info.kind != Kind::Direct {
                let mut users = vec![me.clone()];
                for m in past.iter().rev() {
                    if !users.iter().any(|u| u.id == m.author.id) {
                        users.push(m.author.clone())
                    }
                    for uid in m.reactions.iter().flat_map(|r| &r.users) {
                        if let Some(name) = uid.strip_prefix("local:")
                            && !users.iter().any(|u| &u.id == uid)
                        {
                            users.push(user(name))
                        }
                    }
                }
                let owner = if i == 0 { 0 } else { 1 };
                let members = users
                    .into_iter()
                    .enumerate()
                    .map(|(j, user)| Member {
                        id: format!("m{i}-{j}"),
                        user,
                        role: if j == owner {
                            Role::Owner
                        } else if (i == 0 && j == 1) || (i == 2 && j == 0) {
                            Role::Admin
                        } else {
                            Role::Member
                        },
                        status: Status::Active,
                    })
                    .collect();
                t.group = Some(GroupInfo {
                    name: t.info.name.clone(),
                    topic: if i == 0 {
                        "Trail plans, photos and weekend meetups".into()
                    } else {
                        String::new()
                    },
                    members,
                    admission: Admission {
                        searchable: Some(i == 2),
                        approval: Some(i == 0),
                        ask: Some(i == 0),
                        question: "What’s your favorite trail?".into(),
                        campus: false,
                    },
                    limit: Some(500),
                    locations: vec!["Asheville, NC".into()],
                    category: Some("Outdoors".into()),
                    actionable_requests: Some(if i == 0 {
                        vec![
                            JoinRequest {
                                membership: "pending-a".into(),
                                user: user("Erin Jones"),
                                answer: Some("I love the views from Craggy Pinnacle.".into()),
                                mutuals: Some(2),
                            },
                            JoinRequest {
                                membership: "pending-b".into(),
                                user: user("Lee Taylor"),
                                answer: Some("Looking for new routes near Asheville.".into()),
                                mutuals: Some(0),
                            },
                        ]
                    } else {
                        vec![]
                    }),
                    open: i % 3 == 0,
                    ..Default::default()
                });
                t.former = vec![
                    Member {
                        id: "past-1".into(),
                        user: user("Morgan Park"),
                        role: Role::Member,
                        status: Status::Left,
                    },
                    Member {
                        id: "past-2".into(),
                        user: user("Riley Adams"),
                        role: Role::Member,
                        status: Status::Banned,
                    },
                ];
                if i == 0 {
                    for (m, name) in past
                        .iter_mut()
                        .rev()
                        .skip(7)
                        .take(3)
                        .zip(["Sam", "Alex", "Jules"])
                    {
                        m.author = user("GroupMe");
                        m.body = format!("{name} joined the group");
                        m.kind = MessageKind::Joined;
                        m.media = None;
                    }
                }
            }
            if i == 0 {
                t.plans = plans::seed(&me, &mut past);
            }
            t.messages = past;
        }
        threads[2].info.default_reaction = Icon::Unicode("👍".into());
        Self {
            user_id: me.id.clone(),
            me: Mutex::new(me),
            campus_profile: Mutex::new(campus::Settings {
                year: "2028".into(),
                majors: vec!["3702".into()],
                visibility: "major".into(),
            }),
            threads: Mutex::new(threads),
            photos: Default::default(),
        }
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
        new.validate(old)?;
        {
            let mut value = self.campus_profile.lock().unwrap();
            if school != "school-1" || &*value != old {
                return Err("Profile changed. Refresh Campus.".into());
            }
            *value = new;
        }
        self.campus(campus::Query {
            tab: campus::Tab::Profile,
            ..Default::default()
        })
        .await?
        .ok_or("Campus unavailable".into())
    }
    async fn campus(&self, q: campus::Query) -> Result<Option<campus::Page>> {
        use campus::*;
        q.validate()?;
        let mut page = Page {
            id: "school-1".into(),
            school: "Blue Ridge University".into(),
            ..Default::default()
        };
        if q.school.as_ref().is_some_and(|id| id != &page.id) {
            return Err("School changed.".into());
        }
        match q.tab {
            Tab::Profile => {
                page.profile = Some(self.campus_profile.lock().unwrap().clone());
            }
            Tab::Groups => {
                page.groups = [
                    ("Outdoor Club", "Weekend hikes and gear swaps"),
                    ("Campus Radio", "Student DJs and live sessions"),
                    ("Film Society", "Thursday screenings in the arts center"),
                    ("Community Garden", "Volunteer shifts and seed exchanges"),
                ]
                .into_iter()
                .map(|(name, d)| Group {
                    name: name.into(),
                    description: d.into(),
                })
                .collect()
            }
            Tab::Students => {
                page.students = [
                    ("Avery Tate", "2028", "3702"),
                    ("Mina Carter", "2027", "5506"),
                    ("Kai Cruz", "2028", "3702"),
                    ("Riley Park", "2029", "1001"),
                ]
                .into_iter()
                .map(|(name, year, major)| Student {
                    user: user(name),
                    year: year.into(),
                    majors: vec![major.into()],
                })
                .filter(|s| s.matches(&q))
                .collect()
            }
        }
        Ok(Some(page))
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
            send: true,
            like: true,
            images: true,
            edit_profile: true,
        }
    }
    async fn profile(&self) -> Result<User> {
        Ok(self.me.lock().unwrap().clone())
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
        Ok(self
            .threads()?
            .iter()
            .map(|t| Conversation {
                latest: t.messages.last().cloned(),
                ..t.info.clone()
            })
            .collect())
    }
    async fn mark_read(&self, id: &str, _last: &str) {
        let _ = self.with_thread(id, |t| {
            t.info.unread = 0;
            Ok(())
        });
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
    async fn shared_groups(&self, user: &str) -> Result<Vec<SharedGroup>> {
        Ok(self
            .threads()?
            .iter()
            .filter(|t| t.group.as_ref().is_some_and(|g| g.find(user).is_some()))
            .map(|t| SharedGroup {
                id: t.info.id.clone(),
                name: t.info.name.clone(),
                photo: t.info.photo.clone(),
            })
            .collect())
    }
    async fn quote(&self, id: &str, mid: &str) -> Option<Message> {
        self.with_thread(id, |t| Ok(t.messages.iter().find(|m| m.id == mid).cloned()))
            .ok()
            .flatten()
    }
    async fn delete(&self, id: &str, mid: &str) -> Result<()> {
        self.with_thread(id, |t| {
            let pos = t
                .messages
                .iter()
                .position(|m| m.id == mid && m.author.id == self.user_id)
                .ok_or("Only your own messages can be deleted")?;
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
        })
    }
    fn activity_available(&self, id: &str) -> bool {
        id.starts_with("local-")
    }
    async fn share_seen(&self, id: &str, mid: &str) -> Result<()> {
        self.with_thread(id, |t| {
            if t.messages
                .iter()
                .any(|m| m.id == mid && Some(&m.author.id) == t.info.peer.as_ref())
            {
                Ok(())
            } else {
                Err("Unavailable".into())
            }
        })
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
    async fn image(&self, key: &str) -> Result<Bytes> {
        self.photos
            .lock()
            .unwrap()
            .get(key)
            .cloned()
            .ok_or("Image unavailable".into())
    }
    async fn change_group(&self, id: &str, change: GroupChange) -> Result<()> {
        let mut threads = self.threads()?;
        let pos = threads
            .iter()
            .position(|t| t.info.id == id)
            .ok_or("Unknown conversation")?;
        let t = &mut threads[pos];
        let g = t.group.as_mut().ok_or("Group required")?;
        let uid = &self.user_id;
        g.validate(uid, &change)?;
        let photo = |data: Bytes| {
            let mut map = self.photos.lock().unwrap();
            let key = format!("demo-avatar-{}", map.len());
            map.insert(key.clone(), data);
            key
        };
        match change {
            GroupChange::Admission { after, .. } => g.admission = after,
            GroupChange::Decide { requests, approve } => {
                if let Some(pending) = &mut g.actionable_requests {
                    pending.retain(|r| !requests.contains(r));
                }
                if approve {
                    g.members.extend(requests.into_iter().map(|r| Member {
                        id: r.membership,
                        user: r.user,
                        role: Role::Member,
                        status: Status::Active,
                    }));
                }
            }
            GroupChange::Details {
                name,
                topic,
                avatar,
            } => {
                if let Some(name) = name {
                    g.name = name.clone();
                    t.info.name = name
                }
                if let Some(topic) = topic {
                    g.topic = topic
                }
                if let Some(b) = avatar {
                    g.photo = Some(photo(b));
                    t.info.photo = g.photo.clone();
                    t.info.avatar = None
                }
            }
            GroupChange::Personal { nickname, avatar } => {
                let m = g.members.iter_mut().find(|m| m.user.id == *uid).unwrap();
                if let Some(n) = nickname {
                    m.user.name = n
                }
                if let Some(b) = avatar {
                    m.user.photo = Some(photo(b))
                }
            }
            GroupChange::Add(users) => {
                if users.iter().any(|u| {
                    t.former.iter().any(|m| {
                        matches!(m.status, Status::Banned | Status::Removed) && m.user.id == u.id
                    })
                }) {
                    return Err("Cannot add a blocked contact".into());
                }
                for u in users {
                    t.former.retain(|m| m.user.id != u.id);
                    g.members.push(Member {
                        id: format!("new-{}-{}", g.members.len(), u.id),
                        user: u,
                        role: Role::Member,
                        status: Status::Active,
                    })
                }
            }
            GroupChange::Member(action, mut target) => {
                if action == MemberAction::Ban {
                    let m = t
                        .former
                        .iter_mut()
                        .find(|m| **m == target)
                        .ok_or("Membership changed")?;
                    m.status = Status::Banned;
                } else {
                    let j = g
                        .members
                        .iter()
                        .position(|m| m.id == target.id)
                        .ok_or("Membership changed")?;
                    match action {
                        MemberAction::Promote => g.members[j].role = Role::Admin,
                        MemberAction::Demote => g.members[j].role = Role::Member,
                        MemberAction::Transfer => {
                            for m in &mut g.members {
                                if m.role == Role::Owner {
                                    m.role = Role::Admin
                                }
                            }
                            g.members[j].role = Role::Owner;
                        }
                        MemberAction::Remove => {
                            g.members.remove(j);
                            target.status = Status::Removed;
                            t.former.push(target)
                        }
                        MemberAction::Ban => unreachable!(),
                    }
                }
            }
            GroupChange::Leave | GroupChange::Delete => {
                threads.remove(pos);
                return Ok(());
            }
        }
        t.info.kind = Kind::Group {
            members: Some(g.members.len()),
        };
        Ok(())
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
    async fn send(&self, id: &str, draft: Draft) -> Result<Message> {
        if draft.images.len() > MAX_IMAGES {
            return Err("Choose up to 10 images".into());
        }
        if draft.body.trim().is_empty() && draft.images.is_empty() {
            return Err("Empty message".into());
        }
        self.with_thread(id, |t| {
            let mut images = draft.images.into_iter();
            let message = Message {
                source_guid: None,
                other_attachment: false,
                kind: MessageKind::Normal,
                reply: draft.reply,
                links: vec![],
                id: format!(
                    "{id}-{}",
                    Utc::now().timestamp_nanos_opt().unwrap_or_default()
                ),
                author: t
                    .group
                    .as_ref()
                    .and_then(|g| g.find(&self.user_id))
                    .map(|m| m.user.clone())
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
