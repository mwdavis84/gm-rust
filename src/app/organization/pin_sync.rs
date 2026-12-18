use super::*;
use std::collections::HashSet;

pub enum PinSync {
    Loading,
    Saving(HashSet<String>),
    Error(String),
    Done(&'static str),
    Review {
        available: HashSet<String>,
        remote: Vec<String>,
        merged: Vec<String>,
        removed: Vec<String>,
    },
}
impl Layout {
    fn compare(&self, chats: &[Chat], remote: Vec<String>) -> PinSync {
        let available: HashSet<_> = chats
            .iter()
            .filter(|c| !c.archived)
            .map(|c| c.id.clone())
            .collect();
        let mut local = self.pins.iter().filter(|id| available.contains(*id));
        let pinned: HashSet<_> = local.clone().collect();
        let mut merged = Vec::new();
        let mut removed = Vec::new();
        // Only rearrange slots occupied by local pins. Keep server-only pins
        // in place unless the user explicitly unpinned a loaded conversation.
        for id in &remote {
            if available.contains(id) && self.unpinned.contains(id) {
                removed.push(id.clone())
            } else if pinned.contains(id) {
                merged.push(local.next().unwrap().clone())
            } else {
                merged.push(id.clone())
            }
        }
        merged.extend(local.cloned());
        PinSync::Review {
            available,
            remote,
            merged,
            removed,
        }
    }
    fn accept(&mut self, available: &HashSet<String>, order: Vec<String>) {
        // Keep local slots for chats omitted by a partial inbox refresh.
        let mut visible = order.into_iter().filter(|id| available.contains(id));
        let mut pins = Vec::new();
        for id in self.pins.drain(..) {
            if !available.contains(&id) {
                pins.push(id)
            } else if let Some(next) = visible.next() {
                pins.push(next)
            }
        }
        pins.extend(visible);
        self.pins = pins;
        self.unpinned.retain(|id| !available.contains(id));
    }
}

impl App {
    pub(super) fn pin_sync(&mut self, change: Change) -> Task<Msg> {
        use Change::*;
        use PinSync::*;
        if matches!(self.organization.sync, Some(Saving(_))) {
            return Task::none();
        }
        let service = self.active.service.clone();
        let epoch = self.epoch;
        self.organization.serial = self.organization.serial.wrapping_add(1);
        let serial = self.organization.serial;
        match change {
            CancelPins => self.organization.sync = None,
            ComparePins => {
                self.organization.menu = None;
                self.organization.sync = Some(Loading);
                return Task::perform(async move { service.chat_pins().await }, move |r| {
                    Msg::PinsLoaded(epoch, serial, r)
                });
            }
            RestorePins | PublishPins => {
                let Some(Review {
                    available,
                    remote,
                    merged,
                    ..
                }) = self.organization.sync.take()
                else {
                    return Task::none();
                };
                if matches!(change, RestorePins) {
                    return self.accept_pins(
                        available,
                        remote,
                        "Restored this device from GroupMe.",
                    );
                }
                self.organization.sync = Some(Saving(available));
                return Task::perform(
                    async move {
                        service.replace_chat_pins(&remote, &merged).await?;
                        Ok(merged)
                    },
                    move |r| Msg::PinsLoaded(epoch, serial, r),
                );
            }
            _ => {}
        }
        Task::none()
    }
    pub(in crate::app) fn pins_loaded(
        &mut self,
        epoch: u64,
        serial: u64,
        r: Result<Vec<String>, String>,
    ) -> Task<Msg> {
        use PinSync::*;
        if epoch != self.epoch
            || serial != self.organization.serial
            || !matches!(self.organization.sync, Some(Loading | Saving(_)))
        {
            return Task::none();
        }
        self.organization.sync = Some(match (self.organization.sync.take(), r) {
            (_, Err(e)) => Error(e),
            (Some(Saving(available)), Ok(order)) => {
                return self.accept_pins(available, order, "Pin order verified with GroupMe.");
            }
            (_, Ok(order)) => self.layout().compare(&self.chats, order),
        });
        Task::none()
    }
    fn accept_pins(
        &mut self,
        available: HashSet<String>,
        order: Vec<String>,
        message: &'static str,
    ) -> Task<Msg> {
        self.organization
            .layout_mut(&self.active.me.id)
            .accept(&available, order);
        self.organization.sync = Some(PinSync::Done(message));
        self.sidebar.jump(0.)
    }
    pub fn loaded_pins(&self) -> Vec<String> {
        self.layout()
            .pins
            .iter()
            .filter(|id| self.chats.iter().any(|c| !c.archived && c.id == **id))
            .cloned()
            .collect()
    }
}
