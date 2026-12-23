use super::*;
fn prepare_files(epoch: u64, i: usize, paths: Vec<PathBuf>) -> Task<Msg> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                paths
                    .into_iter()
                    .take(MAX_IMAGES)
                    .map(crate::prepare::prepare)
                    .collect()
            })
            .await
            .unwrap_or_else(|_| vec![Err("Image processing failed.".into())])
        },
        move |v| Msg::Prepared(epoch, i, v),
    )
}

pub(super) fn suggested_document_name(name: String) -> String {
    if chat_service::valid_document(&name) && !matches!(name.trim(), "." | "..") {
        name
    } else {
        "attachment.download".into()
    }
}

impl App {
    #[cfg(windows)]
    pub(super) fn take_photo(&mut self, id: Id, i: usize) -> Task<Msg> {
        self.desktop.panel = None;
        let c = &mut self.chats[i];
        if c.slots() == 0 || c.preparing != 0 {
            c.notice = "Finish preparing attachments or remove one first.".into();
            return Task::none();
        }
        c.notice.clear();
        c.preparing += 1;
        let epoch = self.epoch;
        crate::viewer::native_window(id).then(move |hwnd| {
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || crate::camera::capture(hwnd))
                        .await
                        .unwrap_or_else(|_| Err("Camera unavailable".into()))
                },
                move |r| Msg::Prepared(epoch, i, r.transpose().into_iter().collect()),
            )
        })
    }
    pub(super) fn save_file(
        &mut self,
        i: usize,
        name: String,
        source: chat_service::FileSource,
    ) -> Task<Msg> {
        let c = &mut self.chats[i];
        if c.gallery.save_error.take().as_ref() == Some(&c.notice) {
            c.notice.clear();
        }
        let service = self.active.service.clone();
        let chat = self.chats[i].id.clone();
        let epoch = self.epoch;
        Task::perform(
            async move {
                let suggested = suggested_document_name(name);
                let Some(dest) = rfd::AsyncFileDialog::new()
                    .set_file_name(suggested)
                    .save_file()
                    .await
                else {
                    return Ok(());
                };
                let bytes = match source {
                    chat_service::FileSource::Remote(id) => {
                        service.download_file(&chat, &id).await?
                    }
                    chat_service::FileSource::Local(data) => data,
                };
                dest.write(&bytes)
                    .await
                    .map_err(|_| String::from("Couldn’t save the file."))?;
                crate::zone::mark_async(dest.path().to_owned()).await;
                Ok(())
            },
            move |r| Msg::FileSaved(epoch, i, r),
        )
    }
    pub(super) fn pick_documents(&mut self, i: usize) -> Task<Msg> {
        self.desktop.panel = None;
        let epoch = self.epoch;
        Task::perform(
            async {
                rfd::AsyncFileDialog::new()
                    .pick_files()
                    .await
                    .unwrap_or_default()
                    .iter()
                    .map(|f| f.path().to_owned())
                    .collect()
            },
            move |paths| Msg::Files(epoch, i, paths),
        )
    }
    pub(super) fn pick_media(&mut self, i: usize) -> Task<Msg> {
        self.desktop.panel = None;
        let epoch = self.epoch;
        Task::perform(
            async {
                rfd::AsyncFileDialog::new()
                    .add_filter(
                        "Photos and videos",
                        &[crate::photo::FORMATS, &["mp4"]].concat(),
                    )
                    .pick_files()
                    .await
                    .unwrap_or_default()
                    .iter()
                    .map(|f| f.path().to_owned())
                    .collect()
            },
            move |paths| Msg::Files(epoch, i, paths),
        )
    }
    pub(super) fn prepare_selection(
        &mut self,
        epoch: u64,
        i: usize,
        mut paths: Vec<PathBuf>,
    ) -> Task<Msg> {
        let c = &mut self.chats[i];
        c.notice.clear();
        let slots = c.slots();
        if paths.len() > slots {
            c.notice = "Up to 10 attachments per message.".into();
            paths.truncate(slots)
        }
        if !paths.is_empty() {
            c.preparing += 1;
            return prepare_files(epoch, i, paths);
        }
        Task::none()
    }
    pub(super) fn paste(&mut self, i: usize) -> Task<Msg> {
        let epoch = self.epoch;
        let clipboard = self.layers.copy.clipboard.clone();
        self.chats[i].preparing += 1;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || compose::clipboard(clipboard.file()))
                    .await
                    .unwrap_or_else(|_| Err("Clipboard unavailable".into()))
            },
            move |data| Msg::Pasted(epoch, i, data),
        )
    }
    pub(super) fn pasted(&mut self, i: usize, result: Result<compose::Paste, String>) -> Task<Msg> {
        let pop = self.current != i;
        let c = &mut self.chats[i];
        c.preparing = c.preparing.saturating_sub(1);
        match result {
            Ok(compose::Paste::Image(img)) => {
                c.notice.clear();
                return self.queue_reviews(i, vec![Ok(img)]);
            }
            Ok(compose::Paste::Text(s)) if !s.is_empty() => {
                let pos = c.insert(&s.replace("\r\n", "\n").replace('\r', "\n"));
                return focus_at(i, pop, pos);
            }
            Ok(compose::Paste::Text(_)) => {}
            Err(e) => c.notice = e,
        }
        Task::none()
    }
}
