use super::*;
use chat_service::{Showcase, ShowcasePatch};
use iced::widget::image::Handle;

#[derive(Default)]
pub struct Form {
    pub sharing: bool,
    pub confirm_sharing: bool,
    pub original: Option<Showcase>,
    pub draft: Showcase,
    pub qr: Option<Handle>,
    pub status: String,
}
impl Form {
    fn gallery_changed(&self) -> bool {
        let Some(old) = self.original.as_ref().and_then(|v| v.gallery.as_ref()) else {
            return false;
        };
        let Some(new) = &self.draft.gallery else {
            return false;
        };
        old.len() != new.len()
            || old.iter().zip(new).any(|(a, b)| match (a, b) {
                (Media::Remote(x), Media::Remote(y)) => x != y,
                (Media::Encoded(x, u), Media::Encoded(y, v)) => x != y || u != v,
                (Media::Illustration(x), Media::Illustration(y)) => x != y,
                _ => true,
            })
    }

    fn patch(&self) -> Option<ShowcasePatch> {
        let old = self.original.as_ref()?;
        let new = &self.draft;
        Some(ShowcasePatch {
            bio: if new.bio != old.bio {
                new.bio.clone()
            } else {
                None
            },
            song: if new.song != old.song {
                new.song.clone()
            } else {
                None
            },
            gallery: if self.gallery_changed() {
                new.gallery.clone()
            } else {
                None
            },
        })
    }
    pub fn changed(&self) -> bool {
        self.original.as_ref().is_some_and(|o| {
            self.gallery_changed() || o.bio != self.draft.bio || o.song != self.draft.song
        })
    }
}
#[derive(Clone)]
pub enum Op {
    Open(bool),
    ConfirmSharing(bool),
    ToggleSharing,
    Declined(u64, u64),
    Back,
    Bio(String),
    Song(String),
    Left(usize),
    Remove(usize),
    Add,
    Save,
    Copy,
    Loaded(u64, u64, Result<(Showcase, Option<Handle>), String>),
    Added(u64, u64, Result<Option<Media>, String>),
}
pub fn msg(op: Op) -> Msg {
    Msg::AccountEdit(Edit::Details(Box::new(op)))
}

fn encode(url: &str) -> Option<image::GrayImage> {
    let qr = qrcode::QrCode::new(url).ok()?;
    let n = qr.width();
    let size = (n + 8) as u32 * 5;
    Some(image::GrayImage::from_fn(size, size, |x, y| {
        let (x, y) = ((x / 5) as usize, (y / 5) as usize);
        let dark = (4..n + 4).contains(&x)
            && (4..n + 4).contains(&y)
            && qr[(x - 4, y - 4)] == qrcode::Color::Dark;
        image::Luma([if dark { 0 } else { 255 }])
    }))
}
fn code(url: &str) -> Option<Handle> {
    let pixels = image::DynamicImage::ImageLuma8(encode(url)?).into_rgba8();
    Some(Handle::from_rgba(
        pixels.width(),
        pixels.height(),
        pixels.into_raw(),
    ))
}

impl App {
    pub(super) fn account_details(&mut self, op: Op, open: bool) -> Task<Msg> {
        use Op::*;
        let editor = &mut self.desktop.account;
        let epoch = self.epoch;
        let service = self.active.service.clone();
        if let Open(sharing) = op
            && open
            && !editor.picking
            && !editor.saving
            && editor.details.is_none()
        {
            editor.serial += 1;
            let serial = editor.serial;
            editor.details = Some(Form {
                sharing,
                status: "Loading profile…".into(),
                ..Default::default()
            });
            return Task::perform(
                async move {
                    let value = service.showcase().await?;
                    let qr = if sharing {
                        value.share.as_deref().and_then(code)
                    } else {
                        None
                    };
                    Ok((value, qr))
                },
                move |result| msg(Loaded(epoch, serial, result)),
            );
        }
        let serial = editor.serial;
        let Some(f) = &mut editor.details else {
            return Task::none();
        };
        match op {
            Declined(e, s) if e == epoch && s == serial && f.sharing && editor.saving => {
                editor.saving = false;
                f.status = "GroupMe declined the change.".into();
                if !open {
                    self.status = f.status.clone();
                }
            }
            Loaded(e, s, response) if e == epoch && s == serial => {
                let saving = editor.saving;
                editor.saving = false;
                match response {
                    Ok((mut value, qr)) => {
                        if saving && let Some(old) = f.original.take() {
                            value.bio = value.bio.or(old.bio);
                            value.song = value.song.or(old.song);
                            value.gallery = value.gallery.or(old.gallery);
                            value.interest_count = value.interest_count.or(old.interest_count);
                        }
                        f.original = Some(value.clone());
                        f.draft = value;
                        f.qr = qr;

                        f.status = if saving {
                            "Changes saved.".into()
                        } else {
                            String::new()
                        };
                    }
                    Err(reason) => {
                        if f.sharing {
                            f.original = None;
                            f.draft = Showcase::default();
                            f.qr = None;
                        }
                        if !open && saving {
                            self.status = reason.clone();
                        }
                        f.status = reason;
                    }
                }
            }
            Added(e, s, response) if e == epoch && s == serial && editor.picking => {
                editor.picking = false;
                if let Some(list) = &mut f.draft.gallery {
                    match response {
                        Ok(Some(photo @ Media::Encoded(..))) => {
                            list.push(photo);

                            f.status.clear();
                        }
                        Ok(None) => {}
                        _ => f.status = "Select a PNG, JPEG or GIF.".into(),
                    }
                }
            }
            _ if !open || editor.saving || editor.picking => {}
            ConfirmSharing(show) if f.sharing && f.draft.can_toggle => {
                f.confirm_sharing = show;
                f.status.clear();
            }
            ToggleSharing if f.sharing && f.draft.can_toggle && f.confirm_sharing => {
                let previous = f.draft.share.clone();
                f.confirm_sharing = false;
                f.status = "Updating sharing…".into();
                editor.saving = true;
                return Task::perform(
                    async move {
                        match service.change_sharing(previous).await {
                            Ok(value) => {
                                let qr = value.share.as_deref().and_then(code);
                                Loaded(epoch, serial, Ok((value, qr)))
                            }
                            Err(chat_service::ShareError::Declined) => Declined(epoch, serial),
                            Err(chat_service::ShareError::Unknown(reason)) => {
                                Loaded(epoch, serial, Err(reason))
                            }
                        }
                    },
                    msg,
                );
            }
            Back => {
                editor.details = None;
                editor.serial += 1;
            }
            Copy if f.sharing && !f.confirm_sharing => {
                if let Some(url) = f.draft.share.clone() {
                    f.status = "Copied to clipboard.".into();
                    return iced::clipboard::write(url);
                }
            }
            _ if f.sharing || f.original.is_none() => {}
            Bio(v) if f.draft.bio.is_some() => {
                f.draft.bio = Some(v);
                f.status.clear();
            }
            Song(v) if f.draft.song.is_some() => {
                f.draft.song = Some(v);
                f.status.clear();
            }
            Left(i) => {
                if let Some(g) = &mut f.draft.gallery
                    && i > 0
                    && i < g.len()
                {
                    g.swap(i - 1, i);

                    f.status.clear();
                }
            }
            Remove(i) => {
                if let Some(g) = &mut f.draft.gallery
                    && i < g.len()
                {
                    g.remove(i);

                    f.status.clear();
                }
            }
            Add if f.draft.gallery.is_some() => {
                editor.picking = true;
                return Task::perform(
                    async {
                        let Some(file) = rfd::AsyncFileDialog::new()
                            .add_filter("Gallery photo", &["png", "jpg", "jpeg", "gif"])
                            .pick_file()
                            .await
                        else {
                            return Ok(None);
                        };
                        tokio::task::spawn_blocking(move || compose::file(file.path().to_owned()))
                            .await
                            .map_err(|_| "Could not read photo")?
                            .map(Some)
                    },
                    move |r| msg(Added(epoch, serial, r)),
                );
            }
            Save if f.changed() => {
                let Some(patch) = f.patch() else {
                    return Task::none();
                };
                if let Err(reason) = patch.validate() {
                    f.status = reason;
                    return Task::none();
                }
                editor.saving = true;
                f.status = "Saving…".into();
                return Task::perform(
                    async move {
                        service
                            .save_showcase(patch)
                            .await
                            .map(|saved| (saved, None))
                    },
                    move |r| msg(Loaded(epoch, serial, r)),
                );
            }
            _ => {}
        }
        Task::none()
    }
}

#[test]
fn undo_gallery_keeps_bio_patch_sparse() {
    for mut list in [
        vec![],
        vec![Media::Remote("a".into()), Media::Remote("b".into())],
    ] {
        let mut f = Form {
            original: Some(Showcase {
                gallery: Some(list.clone()),
                ..Default::default()
            }),
            ..Default::default()
        };
        list.push(Media::Remote("c".into()));
        list.pop();
        if list.len() > 1 {
            list.swap(0, 1);
            list.swap(0, 1);
        }
        f.draft.gallery = Some(list);
        assert!(!f.changed());
        f.draft.bio = Some("update".into());
        let patch = f.patch().unwrap();
        assert!(patch.gallery.is_none() && patch.validate().is_ok());
    }
}
#[test]
fn profile_qr_round_trips() {
    let url = "https://groupme.com/contact/42/ExampleOnly";
    let mut scanned = rqrr::PreparedImage::prepare(encode(url).unwrap());
    let grids = scanned.detect_grids();
    assert_eq!(grids.len(), 1);
    assert_eq!(grids[0].decode().unwrap().1, url);
}
