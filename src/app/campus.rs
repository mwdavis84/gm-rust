use super::*;
use chat_service::campus::{LIMIT, Page, Query, Settings, Tab};
use desktop::Panel;

#[derive(Default)]
pub struct Form {
    pub draft: Option<Settings>,
    pub confirm: bool,
    pub audience_open: bool,
    pub school: String,
    pub destination: Option<usize>,
    pub query: Query,
    pub name: String,
    pub page: Option<Page>,
    pub message: String,
    pub loading: bool,
}
#[derive(Clone)]
pub enum Op {
    Browse(Tab),
    Invite,
    EditYear(String),
    EditMajors(String),
    Visibility(String),
    Audience,
    Review,
    Cancel,
    Save,
    Saved(u64, u64, Result<Page, String>),
    Back,
    Switch(Tab),
    Name(String),
    Year(String),
    Major(String),
    Search,
    Next,
    Previous,
    Pick(u64, String),
    Loaded(u64, u64, Result<Option<Page>, String>),
}
pub fn msg(op: Op) -> Msg {
    Msg::Campus(Box::new(op))
}
impl Form {
    pub fn matches(&self, name: &str) -> bool {
        name.to_lowercase()
            .contains(&self.name.trim().to_lowercase())
    }
}
impl App {
    fn campus_destination(&self, id: Id, i: usize) -> bool {
        let form = &self.desktop.manage;
        form.page == manage::Page::Invite
            && !form.loading
            && form.confirm.is_none()
            && self.showing(id, i)
            && self.chats.get(i).is_some_and(|c| {
                !c.archived
                    && !c.admin_busy
                    && c.details
                        .as_ref()
                        .is_some_and(|g| g.manage(&self.active.me.id))
            })
    }
    pub(super) fn campus(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        if let Saved(epoch, n, result) = op {
            if epoch == self.epoch && n == self.desktop.campus_serial && self.desktop.campus_saving
            {
                self.desktop.campus_saving = false;
                if let Some((_, Panel::Campus(f), _)) = &mut self.desktop.panel {
                    f.confirm = false;
                    match result {
                        Ok(page) => {
                            f.draft = page.profile.clone();
                            f.page = Some(page);
                            f.message = "Campus profile saved.".into();
                        }
                        Err(reason) => f.message = reason,
                    }
                } else {
                    self.status = match result {
                        Ok(_) => "Campus profile saved.".into(),
                        Err(reason) => format!("Campus profile · {reason}"),
                    };
                }
            }
            return Task::none();
        }
        if self.desktop.campus_saving {
            if !matches!(self.desktop.panel, Some((_, Panel::Campus(_), _))) {
                self.status = "Saving campus profile…".into();
            }
            return Task::none();
        }
        if self.welcome || self.pending.is_some() {
            return Task::none();
        }
        let epoch = self.epoch;
        let open = match op {
            Browse(tab) => Some((self.main, None, tab)),
            Invite => {
                let Some((id, Panel::Members(i), _)) = self.desktop.panel else {
                    return Task::none();
                };
                if !self.campus_destination(id, i) {
                    return Task::none();
                }
                Some((id, Some(i), Tab::Students))
            }
            _ => None,
        };
        if let Some((id, destination, tab)) = open {
            let form = Form {
                destination,
                query: Query {
                    tab,
                    ..Default::default()
                },
                ..Default::default()
            };
            self.desktop.panel =
                Some((id, Panel::Campus(Box::new(form)), std::time::Instant::now()));
        }
        let Some((id, Panel::Campus(f), _)) = &self.desktop.panel else {
            return Task::none();
        };
        let id = *id;
        if let Some(i) = f.destination
            && !self.campus_destination(id, i)
        {
            self.desktop.panel = None;
            return Task::none();
        }
        let serial = self.desktop.campus_serial;
        if let Back | Pick(..) = &op {
            let Some(i) = f.destination else {
                return Task::none();
            };
            if let Pick(n, uid) = op {
                if n != serial {
                    return Task::none();
                }
                let Some(s) = f
                    .page
                    .iter()
                    .flat_map(|p| &p.students)
                    .find(|s| s.user.id == uid && f.matches(&s.user.name))
                else {
                    return Task::none();
                };
                if self.chats[i]
                    .details
                    .as_ref()
                    .is_some_and(|g| g.find(&uid).is_some())
                    || self.desktop.manage.selected.iter().any(|u| u.id == uid)
                {
                    return Task::none();
                }
                self.desktop.manage.selected.push(s.user.clone());
            }
            self.desktop.panel = Some((id, Panel::Members(i), std::time::Instant::now()));
            return Task::none();
        }
        let Some((_, Panel::Campus(f), _)) = &mut self.desktop.panel else {
            return Task::none();
        };
        if matches!(op, Audience) && !f.confirm && f.draft.is_some() {
            f.audience_open = !f.audience_open;
            return Task::none();
        }
        f.audience_open = false;
        match op {
            EditYear(_) | EditMajors(_) | Visibility(_) | Review | Cancel | Save => {
                let Some(page) = &f.page else {
                    return Task::none();
                };
                let (Some(old), Some(new)) = (&page.profile, &mut f.draft) else {
                    return Task::none();
                };
                f.message.clear();
                match op {
                    Cancel => {
                        f.confirm = false;
                        f.draft = Some(old.clone());
                    }
                    EditYear(v) if !f.confirm => new.year = v,
                    EditMajors(v) if !f.confirm => {
                        new.majors = v.split(',').map(String::from).collect()
                    }
                    Visibility(v) if !f.confirm => new.visibility = v,
                    Review if !f.confirm => {
                        new.majors = new.majors.iter().map(|s| s.trim().to_owned()).collect();
                        match new.validate(old) {
                            Ok(()) => f.confirm = true,
                            Err(reason) => f.message = reason,
                        }
                    }
                    Save if f.confirm => {
                        self.desktop.campus_saving = true;
                        let service = self.active.service.clone();
                        let (school, old, new) = (page.id.clone(), old.clone(), new.clone());
                        return Task::perform(
                            async move { service.update_campus(&school, &old, new).await },
                            move |r| msg(Saved(epoch, serial, r)),
                        );
                    }
                    _ => {}
                }
                return Task::none();
            }
            Loaded(e, n, result) if epoch == e && n == serial && f.loading => {
                f.loading = false;
                match result {
                    Ok(Some(page)) => {
                        f.query.school = Some(page.id.clone());
                        f.school = page.school.clone();
                        f.draft = page.profile.clone();
                        f.page = Some(page);
                        f.message.clear();
                    }
                    Ok(None) => {
                        f.query.school = None;
                        f.school.clear();
                        f.message =
                            "No verified school directory. Verify your school in GroupMe.".into();
                    }
                    Err(reason) => f.message = reason,
                }
                return Task::none();
            }
            Name(name) => {
                f.name = name;
                return Task::none();
            }
            Year(_) | Major(_) if f.query.tab == Tab::Students => {
                if let Year(year) = op {
                    f.query.year = year;
                } else if let Major(major) = op {
                    f.query.major = major;
                }
                f.page = None;
                f.loading = false;
                self.desktop.campus_serial += 1;
                f.message = "Apply filters to update the results.".into();
                return Task::none();
            }
            Switch(tab) if f.destination.is_none() => {
                f.name.clear();
                f.query = Query {
                    school: f.query.school.take(),
                    tab,
                    ..Default::default()
                };
            }
            Browse(_) | Invite | Search => f.query.offset = 0,
            Next if f.page.as_ref().is_some_and(|p| p.more) => f.query.offset += LIMIT,
            Previous if f.query.offset >= LIMIT => f.query.offset -= LIMIT,
            _ => return Task::none(),
        }
        self.desktop.campus_serial += 1;
        let serial = self.desktop.campus_serial;
        f.page = None;
        f.loading = true;
        f.message = "Checking school membership…".into();
        f.draft = None;
        f.confirm = false;
        let q = f.query.clone();
        let service = self.active.service.clone();
        Task::batch([
            operation::scroll_to("campus-results", AbsoluteOffset { x: 0., y: 0. }),
            Task::perform(async move { service.campus(q).await }, move |r| {
                msg(Loaded(epoch, serial, r))
            }),
        ])
    }
}
