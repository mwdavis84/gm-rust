use super::*;
use crate::prepare::Prepared;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    Start,
    Playhead,
    End,
}
#[derive(Clone)]
pub enum Op {
    Open(usize),
    Metadata(u64, usize, Vec<(String, String, u64)>),
    Cancel,
    Apply(bool),
    Settings(crate::export::Options),
    Menu(crate::export::Field),
    Scrub(Grip, u64),
    Finished(u64, usize, Result<Media, String>),
}
impl App {
    pub(super) fn request_details(
        &self,
        i: usize,
        entries: impl Iterator<Item = usize>,
    ) -> Task<Msg> {
        let chat = &self.chats[i];
        let ids: Vec<_> = entries
            .filter_map(|n| chat.entries.get(n))
            .flat_map(|entry| entry.media.iter().chain(&entry.extra_images))
            .filter_map(|media| match media {
                Media::File {
                    source: chat_service::FileSource::Remote(id),
                    size,
                    name,
                } if *size == 0 || name == "Attachment" => Some(id.clone()),
                _ => None,
            })
            .collect();
        if ids.is_empty() {
            return Task::none();
        }
        let service = self.active.service.clone();
        let epoch = self.epoch;
        let chat = chat.id.clone();
        Task::perform(
            async move { service.file_details(&chat, &ids).await },
            move |details| Msg::Review(Op::Metadata(epoch, i, details)),
        )
    }
    pub(super) fn queue_reviews(
        &mut self,
        i: usize,
        items: Vec<Result<Prepared, String>>,
    ) -> Task<Msg> {
        let chat = &mut self.chats[i];
        if chat.archived {
            return Task::none();
        }
        for item in items {
            if chat.slots() == 0 {
                chat.notice = "Up to 10 attachments per message.".into();
                break;
            }
            match item {
                Ok(Prepared::Ready(m)) => chat.add_images(vec![Ok(m)]),
                Ok(Prepared::Review(review)) => chat.reviews.push_back(review),
                Err(e) => chat.notice = e,
            }
        }
        self.show_review(i);
        #[cfg(all(windows, debug_assertions))]
        if std::env::args().any(|s| s == "--preview")
            && std::env::args().any(|s| s == "--trim-test")
        {
            if std::env::args().any(|s| s == "--trim-card") {
                return self.review_action(Op::Apply(false));
            }
            if std::env::args().any(|s| s == "--export-gif")
                && std::env::args().any(|s| s == "--local")
            {
                let _ = self.review_action(Op::Scrub(Grip::Start, 1000));
                let _ = self.review_action(Op::Scrub(Grip::End, 3500));
                return self.review_action(Op::Settings(crate::export::Options {
                    format: crate::export::Format::Gif,
                    ..Default::default()
                }));
            }
            if std::env::args().any(|s| s == "--trim-edited") {
                let _ = self.review_action(Op::Scrub(Grip::Start, 1000));
                return self.review_action(Op::Scrub(Grip::End, 3500));
            }
        }
        Task::none()
    }
    pub(super) fn show_review(&mut self, i: usize) {
        let Some(review) = self.chats[i].reviews.front() else {
            return;
        };
        if self.layers.editing.is_some() || self.chats[i].rendering {
            return;
        }
        let Some(id) = std::iter::once(self.main)
            .chain(self.windows.keys().copied())
            .filter(|w| self.showing(*w, i) && !self.layers.open(*w))
            .min_by_key(|w| self.fx.unfocused.contains(w))
        else {
            return;
        };
        #[cfg(windows)]
        if let crate::prepare::Review::Movie(cut) = review {
            self.layers.serial += 1;
            let mut player = crate::player::Player::new(id, self.layers.serial);
            player.start(cut.path.clone());
            player.send(crate::player::Control::Range(cut.start, cut.end));
            self.layers.player = Some(player);
        }
        #[cfg(not(windows))]
        let _ = review;
        self.layers.editing = Some((id, i));
    }
    fn end_review(&mut self, i: usize) {
        if let Some((id, chat)) = self.layers.editing
            && chat == i
        {
            self.layers.remove(id);
        }
        let chat = &mut self.chats[i];
        chat.reviews.pop_front();
        chat.edit_error.clear();
        self.show_review(i);
    }
    pub(super) fn review_action(&mut self, op: Op) -> Task<Msg> {
        if let Op::Metadata(epoch, i, details) = op {
            if epoch == self.epoch && !details.is_empty() {
                let chat = &mut self.chats[i];
                crate::viewer::hydrate_files(&mut chat.gallery.files, &details);
                for entry in &mut chat.entries {
                    for media in entry.media.iter_mut().chain(&mut entry.extra_images) {
                        if let Media::File {
                            source: chat_service::FileSource::Remote(id),
                            name,
                            size,
                        } = media
                            && let Some((_, title, bytes)) =
                                details.iter().find(|(key, _, _)| key == id)
                        {
                            name.clone_from(title);
                            *size = *bytes;
                            entry.version += 1;
                            entry.height.set([None, None]);
                        }
                    }
                }
                chat.revision += 1;
            }
            return Task::none();
        }
        if let Op::Open(i) = op {
            self.show_review(i);
            return Task::none();
        }
        if let Op::Finished(epoch, i, result) = op {
            if epoch != self.epoch || !self.chats[i].rendering {
                return Task::none();
            }
            self.chats[i].rendering = false;
            if let Some(crate::prepare::Review::Movie(cut)) = self.chats[i].reviews.front_mut()
                && cut.stopped()
            {
                cut.cancelled = Default::default();
                self.chats[i].edit_error =
                    "Export cancelled. Adjust the selection or try again.".into();
                self.show_review(i);
                return Task::none();
            }
            match result {
                Ok(item) => {
                    self.end_review(i);
                    self.chats[i].add_images(vec![Ok(item)]);
                }
                Err(error) => {
                    self.chats[i].edit_error = error;
                    self.show_review(i);
                }
            }
            return Task::none();
        }
        let Some((_, i)) = self.layers.editing else {
            return Task::none();
        };
        let chat = &mut self.chats[i];
        if chat.rendering {
            if matches!(op, Op::Cancel)
                && let Some(crate::prepare::Review::Movie(cut)) = chat.reviews.front()
                && cut.options.format != crate::export::Format::Original
            {
                cut.stop();
            }
            return Task::none();
        }
        let Some(review) = chat.reviews.front_mut() else {
            return Task::none();
        };
        match op {
            Op::Cancel => self.end_review(i),
            Op::Menu(field) => {
                if let crate::prepare::Review::Movie(cut) = review
                    && cut.encoder.is_some()
                {
                    cut.menu = (cut.menu != Some(field)).then_some(field);
                }
            }
            Op::Settings(opts) => {
                if let crate::prepare::Review::Movie(cut) = review
                    && cut.encoder.is_some()
                {
                    cut.menu = None;
                    cut.options = opts;
                    chat.edit_error.clear();
                }
            }
            Op::Scrub(grip, ms) => {
                if let crate::prepare::Review::Movie(cut) = review {
                    let position = match grip {
                        Grip::Start => {
                            cut.start = ms.min(cut.end - 1);
                            cut.start
                        }
                        Grip::End => {
                            cut.end = ms.max(cut.start + 1).min(cut.duration);
                            cut.end
                        }
                        Grip::Playhead => ms.clamp(cut.start, cut.end),
                    };
                    cut.poster_ms = position.clamp(cut.start, cut.end - 1);
                    #[cfg(windows)]
                    if let Some(player) = &self.layers.player {
                        player.scrub(cut.start, cut.end, position);
                    }
                }
            }
            Op::Apply(compress) => {
                if let crate::prepare::Review::Movie(cut) = review {
                    cut.menu = None;
                    cut.compress = compress;
                    #[cfg(not(windows))]
                    if cut.options.format == crate::export::Format::Original
                        && (cut.changed() || compress)
                    {
                        cut.options = crate::export::Options {
                            format: crate::export::Format::Mp4,
                            edge: if cut.compress {
                                640
                            } else {
                                cut.width.max(cut.height)
                            },
                            ..Default::default()
                        };
                    }
                    #[cfg(windows)]
                    if let Some(player) = &self.layers.player
                        && player.state.lock().unwrap().playing
                    {
                        player.send(crate::player::Control::Toggle);
                    }
                }

                let review = review.clone();
                chat.rendering = true;
                chat.edit_error.clear();
                let epoch = self.epoch;
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || review.finish())
                            .await
                            .unwrap_or_else(|_| Err("Media editing failed.".into()))
                    },
                    move |res| Msg::Review(Op::Finished(epoch, i, res)),
                );
            }
            _ => {}
        }
        Task::none()
    }
}
