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
    }
}

impl Default for LocalService {
    fn default() -> Self {
        let me = user("Jamie Taylor");
        let now = Utc::now().timestamp();
        let line = |name: &str, ago: i64, body: &str| Message {
            id: format!("seed-{ago}"),
            author: user(name),
            timestamp: now - 60 * ago,
            body: body.into(),
            media: None,
            liked: false,
        };
        let mut photo = line(
            "Maya Chen",
            6,
            "Made a little print of the view from last time.",
        );
        photo.media = Some(Media::Illustration(include_bytes!("../assets/ridge.svg")));
        photo.liked = true;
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
        let threads = [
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
                id: format!("local-{i}"),
                name: name.into(),
                kind,
                unread,
                avatar: (i == 0).then_some(include_bytes!("../assets/trail.svg").as_slice()),
                latest: None,
            },
            messages,
        })
        .collect();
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
    async fn history(&self, id: &str) -> Result<Vec<Message>> {
        self.with_thread(id, |t| {
            t.info.unread = 0;
            Ok(t.messages.clone())
        })
    }
    async fn send(&self, id: &str, draft: Draft) -> Result<Message> {
        if draft.body.trim().is_empty() && draft.media.is_none() {
            return Err("Empty message".into());
        }
        self.with_thread(id, |t| {
            let message = Message {
                id: format!("{id}-{}", t.messages.len()),
                author: self.me.clone(),
                timestamp: Utc::now().timestamp(),
                body: draft.body.trim().into(),
                media: draft.media,
                liked: false,
            };
            t.messages.push(message.clone());
            Ok(message)
        })
    }
    async fn set_liked(&self, id: &str, message: &str, liked: bool) -> Result<Message> {
        self.with_thread(id, |t| {
            let m = t
                .messages
                .iter_mut()
                .find(|m| m.id == message)
                .ok_or("Unknown message")?;
            m.liked = liked;
            Ok(m.clone())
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
                    media: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(sent.author, service.profile().await.unwrap());
        let saved = service.history(id).await.unwrap();
        assert_eq!(saved.len(), before.len() + 1);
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
                    media: Some(image),
                },
            )
            .await
            .unwrap();
        assert!(sent.media.is_some());
        for liked in [true, false] {
            service.set_liked(id, &sent.id, liked).await.unwrap();
            assert_eq!(
                service.history(id).await.unwrap().last().unwrap().liked,
                liked
            );
        }
    }
}
