use super::*;
pub mod details;
use desktop::Panel;

#[derive(Default)]
pub struct Editor {
    pub details: Option<details::Form>,
    pub name: String,
    pub photo: Option<Media>,
    pub error: String,
    pub picking: bool,
    pub saving: bool,
    pub(super) serial: u64,
}
impl Editor {
    pub fn changed(&self, me: &User) -> bool {
        self.name.trim() != me.name || self.photo.is_some()
    }
}
#[derive(Clone)]
pub enum Edit {
    Details(Box<details::Op>),
    Open,
    Name(String),
    Pick,
    Photo(u64, u64, Result<Option<Media>, String>),
    Undo,
    Save,
    Saved(u64, u64, Result<User, String>),
}
impl App {
    pub(super) fn edit_account(&mut self, op: Edit) -> Task<Msg> {
        use Edit::*;
        if !self.active.caps.edit_profile || self.pending.is_some() {
            return Task::none();
        }
        let epoch = self.epoch;
        let open = matches!(self.desktop.panel, Some((_, Panel::Account, _)));
        let editor = &mut self.desktop.account;
        let serial = editor.serial;
        if let Details(op) = op {
            return self.account_details(*op, open);
        }
        match op {
            Open if !editor.saving => {
                *editor = Editor {
                    name: self.active.me.name.clone(),
                    serial: serial + 1,
                    ..Default::default()
                };
                self.desktop.panel = Some((self.main, Panel::Account, std::time::Instant::now()));
            }
            Saved(e, n, result) if e == epoch && n == serial && editor.saving => {
                editor.saving = false;
                match result {
                    Ok(user) if user.id == self.active.me.id => {
                        self.active.me = user;
                        editor.photo = None;
                        if open {
                            self.desktop.panel = None;
                        }
                    }
                    other => {
                        let error = other
                            .err()
                            .unwrap_or_else(|| "The returned account did not match.".into());
                        if open {
                            editor.error = error;
                        } else {
                            self.status = error;
                        }
                    }
                }
            }
            Photo(e, n, result) if e == epoch && n == serial && open && editor.picking => {
                editor.picking = false;
                match result {
                    Ok(Some(photo)) => editor.photo = Some(photo),
                    Err(error) => editor.error = error,
                    _ => {}
                }
            }
            _ if !open || editor.saving || editor.picking || editor.details.is_some() => {}
            Name(name) => {
                editor.name = name;
                editor.error.clear();
            }
            Undo => {
                editor.photo = None;
                editor.error.clear();
            }
            Pick => {
                editor.picking = true;
                editor.error.clear();
                return Task::perform(
                    async {
                        let Some(file) = rfd::AsyncFileDialog::new()
                            .add_filter("Account picture", &["png", "jpg", "jpeg", "gif"])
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
                    move |result| Msg::AccountEdit(Photo(epoch, serial, result)),
                );
            }
            Save if editor.changed(&self.active.me) => {
                let name = editor.name.trim();
                let changed = (name != self.active.me.name).then(|| name.to_owned());
                if changed.is_some() && name.split_whitespace().count() < 2 {
                    editor.error = "Enter a first and last name.".into();
                    return Task::none();
                }
                let avatar = match &editor.photo {
                    Some(Media::Encoded(_, bytes)) => Some(bytes.clone()),
                    _ => None,
                };
                editor.saving = true;
                editor.error.clear();
                let service = self.active.service.clone();
                return Task::perform(
                    async move { service.update_profile(changed, avatar).await },
                    move |result| Msg::AccountEdit(Saved(epoch, serial, result)),
                );
            }
            _ => {}
        }
        Task::none()
    }
}
