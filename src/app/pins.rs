use super::*;
use desktop::Panel;

#[derive(Default)]
pub struct Form {
    pub name: String,
    pub lat: String,
    pub lng: String,
    pub error: String,
}
impl Form {
    pub fn pin(&self) -> Result<chat_service::Place, String> {
        let number = |s: &str| {
            s.trim()
                .parse::<f64>()
                .map_err(|_| "Use decimal degrees for both coordinates.")
        };
        chat_service::Place::new(&self.name, number(&self.lat)?, number(&self.lng)?)
    }
}
#[derive(Clone)]
pub enum Op {
    Open(Id, usize),
    Name(String),
    Lat(String),
    Lng(String),
    Attach,
    Remove(usize),
}
impl App {
    pub(super) fn pin_action(&mut self, op: Op) {
        if !self.active.service.supports_pins() || !self.active.caps.send {
            return;
        }
        match op {
            Op::Open(id, i)
                if self.showing(id, i)
                    && self.chats[i].can_post(&self.active.me.id)
                    && !self.chats[i].writing =>
            {
                let form = self.chats[i]
                    .pin
                    .as_ref()
                    .map(|p| Form {
                        name: p.name().into(),
                        lat: p.lat().to_string(),
                        lng: p.lng().to_string(),
                        error: String::new(),
                    })
                    .unwrap_or_default();
                self.desktop.panel =
                    Some((id, Panel::Pin(i, Box::new(form)), std::time::Instant::now()));
            }
            Op::Remove(i) => self.chats[i].pin = None,
            _ => {
                let Some((id, Panel::Pin(i, form), _)) = &mut self.desktop.panel else {
                    return;
                };
                form.error.clear();
                match op {
                    Op::Name(s) => form.name = s,
                    Op::Lat(s) => form.lat = s,
                    Op::Lng(s) => form.lng = s,
                    Op::Attach => {
                        let (id, i) = (*id, *i);
                        match form.pin() {
                            Err(error) => form.error = error,
                            Ok(pin) => {
                                if self.showing(id, i)
                                    && !self.chats[i].writing
                                    && self.chats[i].can_post(&self.active.me.id)
                                {
                                    self.chats[i].pin = Some(pin);
                                    self.desktop.panel = None;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}
