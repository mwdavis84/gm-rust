//! All fixture data and mutations live in this instance. No I/O, no credentials.
use async_trait::async_trait;
use chat_service::*;
use chrono::Utc;
use std::sync::{Mutex, MutexGuard};

struct Thread {
    info: Conversation,
    messages: Vec<Message>,
}
pub struct LocalService {
    me: User,
    threads: Mutex<Vec<Thread>>,
}

fn user(name: &str) -> User {
    User {
        id: format!("local:{name}"),
        name: name.into(),
        photo: None,
    }
}

impl Default for LocalService {
    fn default() -> Self {
        let me = user("Jamie Taylor");
        let now = Utc::now().timestamp();
        let line = |name: &str, ago: i64, body: &str| Message {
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
            t.messages = past;
        }
        threads[2].info.default_reaction = Icon::Unicode("👍".into());
        Self {
            me,
            threads: Mutex::new(threads),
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
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            send: true,
            like: true,
            images: true,
        }
    }
    async fn profile(&self) -> Result<User> {
        Ok(self.me.clone())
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
        if *u == self.me {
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
            info: info.clone(),
            messages: vec![],
        });
        Ok(info)
    }
    async fn shared_groups(&self, user: &str) -> Result<Vec<SharedGroup>> {
        Ok(self
            .threads()?
            .iter()
            .filter(|t| {
                t.info.kind != Kind::Direct
                    && (user == self.me.id
                        || t.messages.iter().any(|m| {
                            m.author.id == user
                                || m.reactions
                                    .iter()
                                    .any(|r| r.users.iter().any(|id| id == user))
                        }))
            })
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
                .position(|m| m.id == mid && m.author.id == self.me.id)
                .ok_or("Only your own messages can be deleted")?;
            t.messages.remove(pos);
            for m in &mut t.messages {
                if let Some(reply) = &mut m.reply
                    && reply.id == mid
                {
                    reply.text = "Message deleted".into();
                }
            }
            Ok(())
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
        self.with_thread(id, |t| {
            let mut users = vec![self.me.clone()];
            for m in t.messages.iter().rev() {
                if !users.iter().any(|u| u.id == m.author.id) {
                    users.push(m.author.clone());
                }
            }
            for uid in t
                .messages
                .iter()
                .flat_map(|m| &m.reactions)
                .flat_map(|r| &r.users)
            {
                if let Some(name) = uid.strip_prefix("local:")
                    && !users.iter().any(|u| &u.id == uid)
                {
                    users.push(user(name))
                }
            }
            Ok(users)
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
                reply: draft.reply,
                links: vec![],
                id: format!(
                    "{id}-{}",
                    Utc::now().timestamp_nanos_opt().unwrap_or_default()
                ),
                author: self.me.clone(),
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
            replace_reaction(&mut m.reactions, choice, &self.me.id);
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
