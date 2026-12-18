use super::*;
use chat_service::GroupSignals;
use desktop::Panel;

#[derive(Default)]
pub struct Form {
    pub settings: Option<GroupSignals>,
    pub choice: Option<Icon>,
    pub picking: bool,
    pub status: String,
}
#[derive(Clone)]
pub enum Op {
    Open(Id, usize),
    Pick(bool),
    Choose(Icon),
    Save,
    Result(u64, u64, usize, bool, Result<GroupSignals, String>),
}
pub fn msg(op: Op) -> Msg {
    Msg::Signals(Box::new(op))
}
impl App {
    pub(super) fn signals(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        let epoch = self.epoch;
        if let Result(e, n, i, write, result) = op {
            if epoch != e {
                return Task::none();
            }
            let Some(c) = self.chats.get_mut(i) else {
                return Task::none();
            };
            if write {
                c.admin_busy = false;
            }
            let current = self.desktop.signal_generation == n
                && matches!(self.desktop.panel,Some((_,Panel::Signals(j,_),_)) if i==j);
            if !write && !current {
                return Task::none();
            }
            if let Ok(settings) = &result {
                c.default_reaction = settings.icon.clone();
                c.revision += 1;
            }
            if current && let Some((_, Panel::Signals(_, form), _)) = &mut self.desktop.panel {
                match result {
                    Ok(settings) => {
                        form.choice = None;
                        form.status = if write {
                            "Group like updated.".into()
                        } else {
                            String::new()
                        };
                        form.settings = Some(settings);
                        if cfg!(debug_assertions)
                            && !write
                            && std::env::args().any(|a| a == "--preview")
                            && std::env::args().any(|a| a == "--local")
                            && std::env::args().any(|a| a == "--like-preview")
                        {
                            form.choice = Some(Icon::Power(0, 0));
                        }
                    }
                    Err(reason) => {
                        form.status = reason;
                        form.settings = None;
                        form.choice = None;
                    }
                }
            } else if let Err(reason) = result {
                c.notice = reason;
            }
            return Task::none();
        }
        if let Open(id, i) = op {
            if !self.showing(id, i)
                || !self
                    .chats
                    .get(i)
                    .is_some_and(|c| c.group && !c.archived && !c.admin_busy)
            {
                return Task::none();
            }
            self.desktop.signal_generation += 1;
            let n = self.desktop.signal_generation;
            self.desktop.panel = Some((
                id,
                Panel::Signals(
                    i,
                    Box::new(Form {
                        status: "Checking permissions…".into(),
                        ..Default::default()
                    }),
                ),
                std::time::Instant::now(),
            ));
            let service = self.active.service.clone();
            let key = self.chats[i].id.clone();
            return Task::perform(
                async move { service.group_signals(&key, None).await },
                move |r| msg(Result(epoch, n, i, false, r)),
            );
        }
        let Some((id, Panel::Signals(i, _), _)) = self.desktop.panel else {
            return Task::none();
        };
        if !self.showing(id, i) {
            return Task::none();
        }
        let Some((_, Panel::Signals(_, f), _)) = &mut self.desktop.panel else {
            return Task::none();
        };
        if matches!(op, Pick(false)) {
            f.picking = false;
            self.fx.picker_search.clear();
            return Task::none();
        }
        let c = &mut self.chats[i];
        let Some(settings) = &f.settings else {
            return Task::none();
        };
        if c.archived
            || c.admin_busy
            || !settings.admin
            || !c
                .details
                .as_ref()
                .is_some_and(|g| g.admin(&self.active.me.id))
        {
            return Task::none();
        }
        match op {
            Pick(show) => {
                f.picking = show;
                self.fx.picker_search.clear();
                if show && self.packs.is_empty() && !self.catalog_pending {
                    self.catalog_pending = true;
                    let service = self.active.service.clone();
                    return Task::perform(async move { service.packs().await }, move |p| {
                        Msg::Packs(epoch, p)
                    });
                }
            }
            Choose(icon) => {
                if icon != Icon::default()
                    && !matches!(icon,Icon::Power(pack,n) if f.picking && self.packs.iter().any(|p|p.id==pack && (n as usize)<p.labels.len()))
                {
                    return Task::none();
                }
                f.picking = false;
                f.choice = (icon != settings.icon).then_some(icon);
                f.status.clear();
            }
            Save if !f.picking => {
                let Some(next) = f.choice.take() else {
                    return Task::none();
                };
                let old = settings.icon.clone();
                c.admin_busy = true;
                f.status = "Updating group like…".into();
                let service = self.active.service.clone();
                let key = c.id.clone();
                let n = self.desktop.signal_generation;
                return Task::perform(
                    async move { service.group_signals(&key, Some((old, next))).await },
                    move |r| msg(Result(epoch, n, i, true, r)),
                );
            }
            _ => {}
        }
        Task::none()
    }
}
