use super::*;
fn poll(public: bool, multi: bool, choices: Vec<String>) -> PlanData {
    PlanData::Poll(Poll {
        public,
        multi,
        selected: vec![],
        options: choices
            .into_iter()
            .enumerate()
            .map(|(i, title)| Choice {
                id: (i + 1).to_string(),
                title,
                count: Some(0),
                voters: vec![],
            })
            .collect(),
    })
}
pub(super) fn seed(me: &User, messages: &mut [Message]) -> Vec<Plan> {
    let now = Utc::now().timestamp();
    let start = (now / 3600 + 26) * 3600;
    let mut event = Plan {
        key: PlanKey(Section::Calendar, "walk".into()),
        title: "Sunset hike".into(),
        creator: me.id.clone(),
        end: start + 7200,
        state: Phase::Active,
        data: PlanData::Event(Box::new(Event {
            spec: EventSpec {
                start,
                end: start + 7200,
                location: "Blue Ridge trailhead".into(),
                description: "Meet by the sign. Bring water and a headlamp.".into(),
                zone: "UTC".into(),
                reminders: vec![3600],
                ..Default::default()
            },
            people: vec![(me.id.clone(), Rsvp::Going)],
            going_count: 1,
            ..Default::default()
        })),
    };
    let mut question = Plan {
        key: PlanKey(Section::Polls, "food".into()),
        title: "What should we bring for the picnic?".into(),
        creator: me.id.clone(),
        end: now + 86400,
        state: Phase::Active,
        data: poll(
            true,
            true,
            vec!["Sandwiches".into(), "Fresh fruit".into(), "Brownies".into()],
        ),
    };
    let mut plans = vec![event.clone(), question.clone()];
    for (offset, p) in [(6, &question), (11, &event)] {
        let m = &mut messages[messages.len() - offset];
        m.kind = MessageKind::Plan(p.key.clone());
        m.body = p.title.clone();
        m.author = me.clone();
        m.media = None;
    }
    event.key.1 = "brunch".into();
    event.title = "Sunday brunch".into();
    event.end -= 604800;
    if let PlanData::Event(e) = &mut event.data {
        e.spec.start -= 604800;
        e.spec.end = event.end;
        e.spec.description.clear();
        e.spec.location = "Main Street Café".into();
    }
    plans.push(event);
    question.key.1 = "day".into();
    question.end = now - 90000;
    question.title = "Saturday or Sunday?".into();
    question.data = poll(false, false, vec!["Saturday".into(), "Sunday".into()]);
    if let PlanData::Poll(p) = &mut question.data {
        p.options[0].count = Some(4);
        p.options[1].count = Some(7);
    }
    plans.push(question.clone());
    question.key.1 = "rain".into();
    question.state = Phase::Cancelled;
    question.title = "Rain date".into();
    question.data = poll(true, false, vec!["Friday".into(), "Monday".into()]);
    plans.push(question);
    plans
}
impl LocalService {
    pub(super) fn apply_plan(
        &self,
        t: &mut Thread,
        id: Option<&str>,
        change: PlanChange,
    ) -> Result<Plan> {
        let section = change.section();
        let me = &self.user_id;
        let now = Utc::now();
        let index = id
            .map(|k| {
                t.plans
                    .iter()
                    .position(|p| p.key.0 == section && p.key.1 == k)
                    .ok_or("Item not found")
            })
            .transpose()?;
        let prior = index.map(|n| &t.plans[n]);
        change.validate(prior, me, now.timestamp(), t.group.is_some())?;
        if matches!(change, PlanChange::Ask { .. })
            && t.plans
                .iter()
                .filter(|p| p.key.0 == Section::Polls && p.phase(now.timestamp()) == Phase::Active)
                .count()
                >= 50
        {
            return Err("A group can have up to 50 active polls".into());
        }
        if prior.is_none()
            && t.group
                .as_ref()
                .is_some_and(|g| g.announcement && !g.admin(me))
        {
            return Err("Only admins can post here".into());
        }
        let key = PlanKey(
            section,
            id.map(str::to_owned)
                .unwrap_or_else(|| format!("item-{}", t.messages.len())),
        );
        let mut copies = vec![];
        let whole = matches!(
            change,
            PlanChange::Respond(_, true) | PlanChange::Cancel(true)
        );
        let plan = match change {
            PlanChange::Ask {
                title,
                choices,
                multi,
                public,
                end,
            } => Plan {
                key,
                title,
                end,
                state: Phase::Active,
                creator: me.clone(),
                data: poll(public, multi, choices),
            },
            PlanChange::Schedule { title, spec, cover } => {
                let mut event = match prior.map(|p| &p.data) {
                    Some(PlanData::Event(e)) => e.clone(),
                    _ => Box::new(Event {
                        people: vec![(me.clone(), Rsvp::Going)],
                        going_count: 1,
                        ..Default::default()
                    }),
                };
                if let Some(bytes) = cover {
                    let name = format!(
                        "local:event:{}:{}",
                        t.info.id,
                        now.timestamp_nanos_opt().unwrap_or_default()
                    );
                    self.photos
                        .lock()
                        .map_err(|_| "Picture unavailable")?
                        .insert(name.clone(), bytes);
                    event.cover = Some(name);
                }
                event.spec = *spec;
                if let Some((cadence, count)) = event.spec.repeat.take() {
                    event.series = Some(key.1.clone());
                    for j in 1..count {
                        let mut copy = event.clone();
                        let start = cadence.occurrence(event.spec.start, j)?;
                        let first = cadence.occurrence(event.spec.start, 0)?;
                        let delta = (start.date_naive() - first.date_naive()).num_days();
                        let end = cadence
                            .occurrence(event.spec.end, 0)?
                            .checked_add_days(chrono::Days::new(delta as u64))
                            .ok_or("Invalid repeat end")?;
                        copy.spec.start = start.timestamp();
                        copy.spec.end = end.timestamp();
                        copies.push(Plan {
                            key: PlanKey(section, format!("{}-{j}", key.1)),
                            title: title.clone(),
                            end: copy.spec.end,
                            state: Phase::Active,
                            creator: me.clone(),
                            data: PlanData::Event(copy),
                        });
                    }
                }
                Plan {
                    key,
                    title,
                    end: event.spec.end,
                    state: Phase::Active,
                    creator: me.clone(),
                    data: PlanData::Event(event),
                }
            }
            other => {
                let mut plan = prior.cloned().ok_or("Not found")?;
                match (other, &mut plan.data) {
                    (PlanChange::Vote(ids), PlanData::Poll(p)) => {
                        for o in &mut p.options {
                            let selected = ids.contains(&o.id);
                            let n = o
                                .count
                                .unwrap_or_default()
                                .saturating_sub(usize::from(p.selected.contains(&o.id)));
                            o.count = Some(n + usize::from(selected));
                            o.voters.retain(|v| v != me);
                            if selected && p.public {
                                o.voters.push(me.clone());
                            }
                        }
                        p.selected = ids;
                    }
                    (PlanChange::Respond(answer, _), PlanData::Event(e)) => {
                        let full = e.full() && e.answer(me) != Some(Rsvp::Going);
                        e.people.retain(|(id, _)| id != me);
                        if let Some(mut a) = answer {
                            if a == Rsvp::Going && full {
                                a = Rsvp::Waiting;
                            }
                            e.people.push((me.clone(), a));
                        }
                        e.going_count = e.people.iter().filter(|x| x.1 == Rsvp::Going).count();
                    }
                    (PlanChange::End, _) => {
                        plan.end = now.timestamp();
                        plan.state = Phase::Past;
                    }
                    (PlanChange::Cancel(_), _) => plan.state = Phase::Cancelled,
                    _ => return Err("Invalid change".into()),
                }
                plan
            }
        };
        if let Some(n) = index {
            if whole && let PlanData::Event(e) = &plan.data {
                for other in &mut t.plans {
                    if other.phase(now.timestamp()) == Phase::Active
                        && let PlanData::Event(o) = &mut other.data
                        && o.series == e.series
                    {
                        if plan.state == Phase::Cancelled {
                            other.state = Phase::Cancelled;
                        } else {
                            o.people.retain(|(id, _)| id != me);
                            if let Some(a) = e.answer(me) {
                                o.people.push((me.clone(), a));
                            }
                            o.going_count = o.people.iter().filter(|x| x.1 == Rsvp::Going).count();
                        }
                    }
                }
            }
            t.plans[n] = plan.clone();
        } else {
            t.messages.push(Message {
                edited: None,
                source_guid: None,
                kind: MessageKind::Plan(plan.key.clone()),
                id: format!("{}-{}", t.info.id, plan.key.1),
                author: t
                    .group
                    .as_ref()
                    .and_then(|g| g.find(me))
                    .map(|m| m.user.clone())
                    .unwrap_or_else(|| self.me.lock().unwrap().clone()),
                timestamp: now.timestamp(),
                body: plan.title.clone(),
                media: None,
                voice_notes: vec![],
                reactions: vec![],
                mentions: vec![],
                extra_images: vec![],
                reply: None,
                links: vec![],
                place: None,
                other_attachment: true,
            });
            t.plans.push(plan.clone());
            t.plans.extend(copies);
        }
        Ok(plan)
    }
}
