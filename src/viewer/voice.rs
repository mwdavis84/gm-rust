//! Resolve an incoming voice note only after the user chooses Play.
use super::*;

impl App {
    pub(super) fn voice_action(&mut self, action: Action) -> Task<Msg> {
        let epoch = self.epoch;
        match action {
            Action::Listen(id, i, mid, index)
                if self.showing(id, i)
                    && !self.layers.open(id)
                    && self.layers.editing.is_none() =>
            {
                let Some(note) = self.chats[i]
                    .entries
                    .iter()
                    .find(|e| e.id == mid)
                    .and_then(|e| e.voice_notes.get(index))
                else {
                    return Task::none();
                };
                let Some(key) = note.audio.clone() else {
                    return Task::none();
                };
                self.layers.serial += 1;
                let serial = self.layers.serial;
                #[cfg(windows)]
                {
                    let mut player = crate::player::Player::new(id, serial);
                    player.voice = Some(crate::player::Voice {
                        peaks: note.peaks.clone(),
                        duration: u64::from(note.seconds.unwrap_or(0)) * 1000,
                        speed: 100,
                        menu: false,
                    });
                    self.layers.player = Some(player);
                }
                #[cfg(not(windows))]
                {
                    self.layers.pending_voice.insert(i, serial);
                    self.chats[i].notice = "Loading voice note…".into();
                }
                let service = self.active.service.clone();
                return Task::perform(
                    async move {
                        let bytes = service.voice_audio(&key).await?;
                        tokio::task::spawn_blocking(move || voice_file(bytes))
                            .await
                            .map_err(|_| "Voice note unavailable")?
                    },
                    move |result| {
                        Msg::View(Action::VoiceReady(
                            epoch,
                            id,
                            i,
                            serial,
                            mid.clone(),
                            index,
                            result,
                        ))
                    },
                );
            }
            Action::VoiceReady(e, id, i, serial, mid, index, result) if e == epoch => {
                #[cfg(windows)]
                if self
                    .layers
                    .player
                    .as_ref()
                    .is_none_or(|v| v.serial != serial || v.voice.is_none())
                {
                    return Task::none();
                }
                #[cfg(not(windows))]
                {
                    if self.layers.pending_voice.get(&i) != Some(&serial) {
                        return Task::none();
                    }
                    self.layers.pending_voice.remove(&i);
                    if let Some(c) = self.chats.get_mut(i)
                        && c.notice == "Loading voice note…"
                    {
                        c.notice.clear();
                    }
                }
                let note = self
                    .chats
                    .get(i)
                    .and_then(|c| c.entries.iter().find(|e| e.id == mid))
                    .and_then(|e| e.voice_notes.get(index));
                if !self.showing(id, i) || note.is_none() {
                    #[cfg(windows)]
                    {
                        self.layers.player = None;
                    }
                    return Task::none();
                }
                #[cfg(windows)]
                if let Some(p) = &mut self.layers.player {
                    match result {
                        Ok(path) => p.start(path),
                        Err(reason) => p.state.lock().unwrap().error = Some(reason),
                    }
                }
                #[cfg(not(windows))]
                match result {
                    Ok(path) => {
                        self.layers.last_voice = Some(path.clone());
                        return play(epoch, i, path);
                    }
                    Err(err) => self.chats[i].notice = err,
                }
            }
            _ => {}
        }
        Task::none()
    }
}
fn voice_file(data: Bytes) -> Result<Arc<tempfile::TempPath>, String> {
    use std::io::Write;
    if data.len() > chat_service::MAX_IMAGE_BYTES || data.get(4..8) != Some(b"ftyp") {
        return Err("Unsupported voice note format.".into());
    }
    let mut f = tempfile::Builder::new()
        .prefix("CrabMe-")
        .suffix(".m4a")
        .tempfile()
        .map_err(|_| "Cannot prepare voice note")?;
    f.write_all(&data).map_err(|_| "Cannot write voice note")?;
    let path = f.into_temp_path();
    crate::zone::mark(&path);
    Ok(Arc::new(path))
}
