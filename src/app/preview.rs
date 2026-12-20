use super::*;

impl App {
    pub(super) fn preview_history(&mut self, i: usize) -> Option<Task<Msg>> {
        let epoch = self.epoch;
        let c = &mut self.chats[i];

        #[cfg(windows)]
        if std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--voice-player")
            && let Some(e) = c
                .entries
                .iter()
                .rev()
                .find(|e| e.voice_notes.iter().any(|v| v.audio.is_some()))
        {
            let mid = e.id.clone();
            return Some(self.media_action(viewer::Action::Listen(self.main, i, mid, 0)));
        }
        if std::env::args().any(|s| s == "--rail-search") {
            return Some(self.update(Msg::Search("ri".into())));
        }
        if std::env::args().any(|s| s == "--rail-settings") {
            return Some(self.update(Msg::Desk(Command::Settings)));
        }
        if std::env::args().any(|s| s == "--message-search") {
            use search::{Edit, Field};
            let _ = self.message_search(Edit::Open(self.main));
            let _ = self.message_search(Edit::Input(Field::Text, "meet".into()));
            return Some(self.message_search(Edit::Run));
        }
        if std::env::args().any(|s| s == "--trim-test") {
            return Some(self.update(Msg::Files(epoch, i, vec!["target/color-sample.mp4".into()])));
        }
        if std::env::args().any(|s| s == "--pin") && std::env::args().any(|s| s == "--local") {
            use pins::Op;
            if std::env::args().any(|s| s == "--received")
                && let Some(entry) = c.entries.back_mut()
            {
                entry.place = chat_service::Place::new("Ridge trailhead", 35.5951, -82.5515).ok();
                return Some(Task::none());
            }
            for op in [
                Op::Open(self.main, i),
                Op::Name("Ridge trailhead".into()),
                Op::Lat("35.5951".into()),
                Op::Lng("-82.5515".into()),
            ] {
                self.pin_action(op);
            }
            if std::env::args().any(|s| s == "--attached") {
                self.pin_action(Op::Attach);
            }
            if std::env::args().any(|s| s == "--posted") {
                self.pin_action(Op::Attach);
                return Some(self.update(Msg::Send(i)));
            }
            return Some(Task::none());
        }
        if std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--delivery-test")
        {
            if let Some(entry) = c.entries.back_mut() {
                entry.edited = Some(chat_service::Revision {
                    at: entry.timestamp,
                    sequence: 1,
                });
                entry.invalidate();
            }
            let progress = chat_service::Progress::default();
            progress.set_guid("fixture".into());
            c.failure = Some(sending::Failure {
                draft: Draft {
                    body: "I can pick up Sam on the way.".into(),
                    ..Default::default()
                },
                progress,
                reason: "Timed out".into(),
                checked: false,
                discarding: false,
            });
            c.draft = "See you there!".into();
            return Some(Task::none());
        }
        if std::env::args().any(|s| s == "--pending-test") {
            c.draft = "Map and notes for tomorrow".into();
            if let Some(art) = c.entries.iter().find_map(|e| e.media.clone()) {
                c.attachments.push(art);
            }
            c.attachments.push(Media::File {
                name: "Trail notes.txt".into(),
                size: 5,
                source: chat_service::FileSource::Local(Bytes::from_static(b"notes")),
            });
            return Some(self.update(Msg::Send(i)));
        }
        if std::env::args().any(|s| s == "--local") && std::env::args().any(|s| s == "--highlights")
        {
            return Some(self.preview_highlights(i));
        }
        if std::env::args().any(|s| s == "--video-test")
            && let Ok(clip) = compose::attachment("target/color-sample.mp4".into())
        {
            return Some(self.media_action(viewer::Action::Play(self.main, i, clip)));
        }
        if std::env::args().any(|s| s == "--typing") && std::env::args().any(|s| s == "--local") {
            if std::env::args().any(|s| s == "--receipt") {
                if i == 0 {
                    self.chats[1].unread = 0;
                    return Some(self.update(Msg::Select(1)));
                }
                self.desktop.privacy.display = true;
                c.presence.seen = c
                    .entries
                    .iter()
                    .rev()
                    .find(|e| e.mine)
                    .map(|e| e.id.clone());
                return Some(self.update(Msg::Desk(Command::Info(self.main, i))));
            }
            if let Some(e) = c.entries.iter().rev().find(|e| !e.mine) {
                c.presence.typing.insert(
                    e.author.clone(),
                    std::time::Instant::now() + std::time::Duration::from_secs(5),
                );
            }
        }
        if std::env::args().any(|s| s == "--attach") {
            return Some(self.desktop_action(Command::Add(self.main, i)));
        }
        if std::env::args().any(|s| s == "--safety") {
            let user = User {
                id: "local:Maya Chen".into(),
                name: "Maya Chen".into(),
                photo: None,
            };
            let task = self.safety(safety::Op::Open(self.main, Some(user)));
            return Some(if std::env::args().any(|s| s == "--confirm") {
                task.chain(Task::done(Msg::Safety(safety::Op::Review(true))))
            } else {
                task
            });
        }
        if std::env::args().any(|s| s == "--info") {
            return Some(self.desktop_action(Command::Info(self.main, i)));
        }
        for (flag, section) in [
            ("--calendar", chat_service::Section::Calendar),
            ("--polls", chat_service::Section::Polls),
        ] {
            if std::env::args().any(|s| s == flag) {
                let page = if std::env::args().any(|s| s == "--create") {
                    planning::Page::Form
                } else if std::env::args().any(|s| s == "--detail") {
                    planning::Page::Detail(if flag == "--calendar" {
                        "walk".into()
                    } else {
                        "food".into()
                    })
                } else {
                    planning::Page::List
                };
                return Some(self.planning(planning::Op::Open(self.main, i, section, page)));
            }
        }
        if std::env::args().any(|s| s == "--local") {
            for (flag, page) in [
                ("--admission", manage::Page::Admission),
                ("--requests", manage::Page::Requests),
                ("--edit-group", manage::Page::Details),
            ] {
                if std::env::args().any(|s| s == flag) {
                    return Some(self.manage(manage::Edit::Open(self.main, i, page)));
                }
            }
        }
        if std::env::args().any(|s| s == "--settings") {
            return Some(self.manage(manage::Edit::Open(self.main, i, manage::Page::Settings)));
        }
        if std::env::args().any(|s| s == "--members") {
            return Some(self.desktop_action(Command::Members(self.main, i)));
        }
        if let Some(e) = c.entries.back() {
            if std::env::args().any(|s| s == "--profile") {
                let u = if std::env::args().any(|s| s == "--minimal") {
                    User {
                        id: "local:Sam".into(),
                        name: "Sam".into(),
                        photo: None,
                    }
                } else {
                    User {
                        id: e.author.clone(),
                        name: e.name.clone(),
                        photo: e.photo.clone(),
                    }
                };
                let task = self.desktop_action(Command::Profile(self.main, u));
                return Some(task.chain(Task::done(Msg::Desk(Command::ShowPhotos))));
            }
            if std::env::args().any(|s| s == "--reply") {
                let mid = e.id.clone();
                c.entries.back_mut().unwrap().body = "Great :gm_0_0: view :gm_0_1:".into();
                return Some(self.desktop_action(Command::Reply(self.main, i, mid)));
            }
        }
        if std::env::args().any(|s| s == "--viewer")
            && let Some(e) = c.entries.iter().rev().find(|m| m.media.is_some())
        {
            let action =
                viewer::Action::Post(self.main, e.media.clone().unwrap(), Box::new(e.clone()));
            return Some(self.media_action(action));
        }
        None
    }
}
