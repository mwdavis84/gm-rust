use super::{Attachment, Session, auth::Authed, original};
use chat_service::{
    Choice, Event, EventLink, EventSpec, Phase, Plan, PlanChange, PlanData, PlanKey, Poll, Result,
    Rsvp, Section,
};
use chrono::{DateTime, Local, Utc};
use serde_json::{Value, json};

fn string(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| v.as_u64().map(|n| n.to_string()))
}
fn ids(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(string)
        .collect()
}
fn valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
pub(super) fn reference(event: &Value, attachments: &[Attachment]) -> Option<PlanKey> {
    let key = attachments
        .iter()
        .find_map(|a| match a.kind.as_str() {
            "poll" => Some(PlanKey(Section::Polls, string(a.poll_id.as_ref()?)?)),
            "event" => Some(PlanKey(Section::Calendar, string(a.event_id.as_ref()?)?)),
            _ => None,
        })
        .or_else(|| {
            let d = &event["data"];
            match event["type"].as_str()? {
                ty if ty.starts_with("calendar.event.user.") => {
                    Some(PlanKey(Section::Calendar, string(&d["event"]["id"])?))
                }
                "calendar.event.created"
                | "calendar.event.updated"
                | "calendar.event.cancelled"
                | "calendar.event.deleted" => {
                    Some(PlanKey(Section::Calendar, string(&d["event"]["id"])?))
                }
                "poll.created" | "poll.finished" | "poll.cancelled" => {
                    Some(PlanKey(Section::Polls, string(&d["poll"]["id"])?))
                }
                _ => None,
            }
        });
    key.filter(|k| valid(&k.1))
}
fn instant(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str()?.parse().ok())
        .or_else(|| Some(DateTime::parse_from_rfc3339(v.as_str()?).ok()?.timestamp()))
}
fn decode(section: Section, value: &Value) -> Option<Plan> {
    let v = if value["data"].is_object() {
        &value["data"]
    } else {
        value
    };
    let state = match v["status"].as_str() {
        Some("cancelled" | "canceled" | "deleted") => Phase::Cancelled,
        _ if v["cancelled"] == true
            || v["canceled"] == true
            || !v["deleted_at"].is_null()
            || !v["cancelled_at"].is_null() =>
        {
            Phase::Cancelled
        }
        Some("active") => Phase::Active,
        Some("upcoming" | "ongoing") | None if section == Section::Calendar => Phase::Active,
        _ => Phase::Past,
    };
    let (id, title, creator, end, data) = match section {
        Section::Polls => {
            let public = v["visibility"] == "public";
            let mut selected = ids(&value["user_votes"]);
            if selected.is_empty()
                && let Some(k) = string(&value["user_vote"])
            {
                selected.push(k);
            }
            let options = v["options"]
                .as_array()?
                .iter()
                .filter_map(|o| {
                    let id = string(&o["id"])?;
                    if !valid(&id) {
                        return None;
                    }
                    Some(Choice {
                        id,
                        title: string(&o["title"])?,
                        count: o["votes"].as_u64().map(|n| n as usize),
                        voters: if public { ids(&o["voter_ids"]) } else { vec![] },
                    })
                })
                .collect();
            (
                string(&v["id"])?,
                string(&v["subject"])?,
                string(&v["owner_id"]),
                instant(&v["expiration"])?,
                PlanData::Poll(Poll {
                    multi: v["type"] == "multi",
                    public,
                    selected,
                    options,
                }),
            )
        }
        Section::Calendar => {
            let mut people = vec![];
            for (name, answer) in [
                ("going", Rsvp::Going),
                ("not_going", Rsvp::Declined),
                ("maybe_going", Rsvp::Maybe),
                ("waitlisted", Rsvp::Waiting),
            ] {
                people.extend(ids(&v[name]).into_iter().map(|id| (id, answer)));
            }
            let going_count = v["going_count"].as_u64().map_or_else(
                || people.iter().filter(|x| x.1 == Rsvp::Going).count(),
                |n| n as usize,
            );
            let end = instant(&v["end_at"])?;
            let spec = EventSpec {
                repeat: None,
                start: instant(&v["start_at"])?,
                end,
                all_day: v["is_all_day"] == true,
                zone: string(&v["timezone"]).unwrap_or_default(),
                location: string(&v["location"]["name"]).unwrap_or_default(),
                address: string(&v["location"]["address"]).unwrap_or_default(),
                description: string(&v["description"]).unwrap_or_default(),
                call: v["scheduled_call"] == true,
                capacity: v["capacity"]
                    .as_u64()
                    .filter(|n| *n > 0)
                    .map(|n| n as usize),
                waitlist: v["waitlist_enabled"] == true,
                reminders: v["reminders"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x.as_u64().map(|n| n as u32))
                    .collect(),
                links: v["links"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|l| {
                        Some(EventLink {
                            kind: string(&l["type"])?,
                            name: string(&l["name"])?,
                            url: string(&l["url"]).unwrap_or_default(),
                        })
                    })
                    .collect(),
            };
            let e = Event {
                spec,
                people,
                going_count,
                deadline: instant(&v["rsvp_deadline"]),
                series: string(&v["series_id"]),
                cover: string(&v["image_url"]).map(original),
            };
            (
                string(&v["event_id"]).or_else(|| string(&v["id"]))?,
                string(&v["name"])?,
                string(&v["creator_id"]),
                end,
                PlanData::Event(Box::new(e)),
            )
        }
    };
    valid(&id).then_some(Plan {
        key: PlanKey(section, id),
        title,
        creator: creator.unwrap_or_default(),
        end,
        state,
        data,
    })
}
fn timestamp(seconds: i64) -> Result<String> {
    Ok(DateTime::from_timestamp(seconds, 0)
        .ok_or("Invalid date")?
        .with_timezone(&Local)
        .to_rfc3339())
}
fn event_fields(title: &str, s: &EventSpec, previous: Option<&Plan>) -> Result<Value> {
    let mut body = json!({});
    let old = previous.and_then(|p| match &p.data {
        PlanData::Event(e) => Some(&e.spec),
        _ => None,
    });
    if previous.is_none_or(|p| p.title != title) {
        body["name"] = json!(title);
    }
    if old.is_none_or(|o| (s.start, s.end, s.all_day) != (o.start, o.end, o.all_day)) {
        body["start_at"] = json!(timestamp(s.start)?);
        body["end_at"] = json!(timestamp(s.end)?);
        body["timezone"] = json!(s.zone);
        body["is_all_day"] = json!(s.all_day);
    }
    if old.is_none_or(|o| o.call != s.call) {
        body["scheduled_call"] = json!(s.call);
    }
    if old.is_none() {
        if let Some((cadence, n)) = s.repeat {
            use chat_service::Cadence;
            use chrono::Datelike;
            let first = cadence.occurrence(s.start, 0)?;
            let last =
                cadence.occurrence(s.start, n.checked_sub(1).ok_or("Invalid repeat count")?)?;
            let until = last
                .date_naive()
                .and_hms_opt(23, 59, 59)
                .and_then(|t| t.and_local_timezone(Local).single())
                .ok_or("Invalid series end")?
                .to_utc();
            let rule = match cadence {
                Cadence::Daily => "DAILY".into(),
                Cadence::Weekly => format!(
                    "WEEKLY;BYDAY={}",
                    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
                        [first.weekday().num_days_from_monday() as usize]
                ),
                Cadence::Monthly => format!(
                    "MONTHLY;BYMONTHDAY={}",
                    match first.day() {
                        31 => "-1".into(),
                        30 => "28,29,30;BYSETPOS=-1".into(),
                        29 => "28,29;BYSETPOS=-1".into(),
                        n => n.to_string(),
                    }
                ),
                Cadence::Yearly => "YEARLY".into(),
            };
            body["rrule"] = json!(format!(
                "FREQ={rule};UNTIL={}",
                until.format("%Y%m%dT%H%M%SZ")
            ));
        }
        if let Some(n) = s.capacity {
            body["capacity"] = json!(n);
            body["waitlist_enabled"] = json!(s.waitlist);
        }
    }
    if old.is_none_or(|o| o.reminders != s.reminders) {
        body["reminders"] = json!(s.reminders);
    }
    if old.map_or(!s.description.is_empty(), |o| {
        o.description != s.description
    }) {
        body["description"] = json!(s.description);
    }
    if old.map_or(!s.location.is_empty(), |o| {
        o.location != s.location || o.address != s.address
    }) {
        body["location"] = if s.location.is_empty() {
            Value::Null
        } else {
            json!({"name":s.location,"address":s.address})
        };
    }
    if old.map_or(!s.links.is_empty(), |o| o.links != s.links) {
        body["links"] = Value::Array(
            s.links
                .iter()
                .map(|l| {
                    let mut obj = json!({"type":l.kind,"name":l.name});
                    if !l.url.is_empty() {
                        obj["url"] = json!(l.url);
                    }
                    obj
                })
                .collect(),
        );
    }
    Ok(body)
}

impl Session {
    pub(crate) async fn load_plans(
        &self,
        chat: &str,
        section: Section,
        id: Option<&str>,
    ) -> Result<Vec<Plan>> {
        let key = self.conversation_key(chat)?;
        if section == Section::Polls && chat.starts_with("dm:") {
            return Err("Polls require a group".into());
        }
        if let Some(id) = id {
            if !valid(id) {
                return Err("Invalid item ID".into());
            }
            let (path, field) = match section {
                Section::Polls => (format!("poll/{key}/{id}"), "poll"),
                Section::Calendar => (
                    format!("conversations/{key}/events/show?event_id={id}"),
                    "event",
                ),
            };
            let data = match self.get::<Value>(&path).await {
                Err(e) if e == "GroupMe returned HTTP 404" => return Ok(vec![]),
                r => r?.ok_or("No details returned")?,
            };
            return Ok(vec![
                decode(section, &data[field])
                    .filter(|p| p.key.1 == id)
                    .ok_or("Could not read details")?,
            ]);
        }
        let (path, field) = match section {
            Section::Polls => (format!("poll/{key}"), "polls"),
            Section::Calendar => (format!("conversations/{key}/events/list"), "events"),
        };
        let mut query = String::new();
        if section == Section::Calendar {
            let start = Utc::now()
                .checked_sub_months(chrono::Months::new(12))
                .ok_or("Invalid date")?;
            query = format!("?end_at={}&limit=100", start.format("%Y-%m-%dT%H:%M:%SZ"));
        }
        let mut items = vec![];
        let mut seen = std::collections::HashSet::new();
        for _ in 0..10 {
            let Some(v) = self.get::<Value>(&format!("{path}{query}")).await? else {
                break;
            };
            let list = v[field].as_array().ok_or("Unexpected list from GroupMe")?;
            for item in list {
                if let Some(p) = decode(section, item)
                    && seen.insert(p.key.clone())
                {
                    items.push(p);
                }
            }
            if !list.is_empty() && items.is_empty() {
                return Err("Could not read this list".into());
            }
            // Follow only the cursor. Never forward an access token to a supplied URL.
            let Some(next) = v["next"]
                .as_str()
                .and_then(|s| s.split_once('?'))
                .map(|x| x.1)
            else {
                break;
            };
            if section != Section::Calendar
                || next.is_empty()
                || query.trim_start_matches('?') == next
            {
                break;
            }
            query = format!("?{next}");
        }
        Ok(items)
    }
    pub(crate) async fn submit_plan(
        &self,
        chat: &str,
        id: Option<&str>,
        change: PlanChange,
    ) -> Result<Option<Plan>> {
        let key = self.conversation_key(chat)?;
        let section = change.section();
        let me = self.fetch_profile().await?.id;
        let mut prior = if let Some(k) = id {
            Some(
                self.load_plans(chat, section, Some(k))
                    .await?
                    .pop()
                    .ok_or("Item unavailable")?,
            )
        } else {
            None
        };
        change.validate(
            prior.as_ref(),
            &me,
            Utc::now().timestamp(),
            !chat.starts_with("dm:"),
        )?;
        if id.is_none() && !chat.starts_with("dm:") {
            let g = self.details(chat).await?;
            if g.announcement && !g.admin(&me) {
                return Err("Only admins can post here".into());
            }
        }
        let item = id.unwrap_or_default();
        let polls = format!("{}/poll/{key}", self.base);
        let events = format!("{}/conversations/{key}/events", self.base);
        let mut reload = false;
        let request = match change {
            PlanChange::Ask {
                title,
                choices,
                public,
                multi,
                end,
            } => {
                let options: Vec<_> = choices.into_iter().map(|t| json!({"title": t})).collect();
                self.http.post(polls).json(&json!({
                    "subject": title,
                    "options": options,
                    "type": if multi { "multi" } else { "single" },
                    "visibility": if public { "public" } else { "anonymous" },
                    "expiration": end
                }))
            }
            PlanChange::Vote(votes) => {
                let url = format!("{polls}/{item}");
                let multi =
                    matches!(prior.as_ref().map(|p| &p.data), Some(PlanData::Poll(p)) if p.multi);
                if multi {
                    self.http.post(url).json(&json!({"votes": votes}))
                } else {
                    self.http.post(format!("{url}/{}", votes[0]))
                }
            }
            PlanChange::End => self.http.post(format!("{polls}/{item}/end")),
            PlanChange::Schedule { title, spec, cover } => {
                let mut body = event_fields(&title, &spec, prior.as_ref())?;
                if let Some(bytes) = cover {
                    body["image_url"] = json!(self.upload(&bytes).await?);
                }
                if body == json!({}) {
                    return Ok(prior);
                }
                let path = if id.is_some() {
                    format!("update?event_id={item}")
                } else {
                    "create".into()
                };
                self.http.post(format!("{events}/{path}")).json(&body)
            }
            PlanChange::Cancel(series) => {
                let suffix = if series { "&delete_series=true" } else { "" };
                if let Some(p) = prior.as_mut() {
                    p.state = Phase::Cancelled;
                }
                self.http
                    .delete(format!("{events}/delete?event_id={item}{suffix}"))
            }
            PlanChange::Respond(None, false) => {
                reload = true;
                self.http
                    .delete(format!("{events}/rsvp/delete?event_id={item}"))
            }
            PlanChange::Respond(a, series) => {
                reload = true;
                let status = match a {
                    Some(Rsvp::Going) => "GOING",
                    Some(Rsvp::Declined) => "NOT_GOING",
                    Some(Rsvp::Maybe) => "MAYBE",
                    None => "NONE",
                    _ => return Err("Invalid RSVP".into()),
                };
                let host = self.api_host("v4");
                self.http
                    .put(format!("{host}/conversations/{key}/events/{item}/rsvp"))
                    .json(&json!({"status": status, "apply_to_series": series}))
            }
        };
        let response = request
            .header("X-Access-Token", self.token.clone())
            .authed(self)
            .await
            .map_err(|_| "Could not confirm this change. Refresh before trying again.")?;
        if !response.status().is_success() {
            return Err(format!(
                "GroupMe declined this change (HTTP {})",
                response.status().as_u16()
            ));
        }
        if prior.as_ref().is_some_and(|p| p.state == Phase::Cancelled) {
            return Ok(prior);
        }
        if !reload && let Ok(v) = response.json::<Value>().await {
            let field = if section == Section::Polls {
                "poll"
            } else {
                "event"
            };
            if let Some(p) = decode(section, &v["response"][field])
                && id.is_none_or(|k| k == p.key.1)
            {
                return Ok(Some(p));
            }
        }
        // A successful write may have an empty response. Don't retry a creation.
        if id.is_some() {
            return Ok(self
                .load_plans(chat, section, id)
                .await
                .ok()
                .and_then(|mut v| v.pop()));
        }
        Ok(None)
    }
}
