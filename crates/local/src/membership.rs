use super::*;
impl LocalService {
    fn store_avatar(&self, data: Bytes) -> String {
        let mut map = self.photos.lock().unwrap();
        let key = format!("demo-avatar-{}", map.len());
        map.insert(key.clone(), data);
        key
    }
    pub(super) fn new_owned_group(&self, input: chat_service::NewGroup) -> Result<CreatedGroup> {
        let name = input.validate()?.to_owned();
        let access = input.access.unwrap_or_default();
        let me = self
            .me
            .lock()
            .map_err(|_| "Local profile unavailable.")?
            .clone();
        let n = self
            .group_counter
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let created = CreatedGroup {
            id: format!("local-created-{n}"),
            warning: None,
            info: GroupInfo {
                name,
                photo: input.avatar.map(|data| self.store_avatar(data)),
                topic: input.topic.trim().into(),
                open: access.open,
                members: vec![Member {
                    id: format!("owner-{n}"),
                    user: me,
                    role: Role::Owner,
                    status: Status::Active,
                }],
                admission: Admission {
                    searchable: Some(access.searchable),
                    approval: Some(access.approval),
                    ask: Some(!access.question.trim().is_empty()),
                    question: access.question.trim().into(),
                    ..Default::default()
                },
                actionable_requests: Some(vec![]),
                ..Default::default()
            },
        };
        self.threads()?.push(Thread {
            info: created.conversation(),
            group: Some(created.info.clone()),
            messages: vec![],
            plans: vec![],
            former: vec![],
        });
        Ok(created)
    }
    pub(super) fn apply_group_change(&self, id: &str, change: GroupChange) -> Result<()> {
        let mut threads = self.threads()?;
        let pos = threads
            .iter()
            .position(|t| t.info.id == id)
            .ok_or("Unknown conversation")?;
        let t = &mut threads[pos];
        let g = t.group.as_mut().ok_or("Group required")?;
        let uid = &self.user_id;
        g.validate(uid, &change)?;

        match change {
            GroupChange::Admission { after, .. } => g.admission = after,
            GroupChange::Decide { requests, approve } => {
                if let Some(pending) = &mut g.actionable_requests {
                    pending.retain(|r| !requests.contains(r));
                }
                if approve {
                    g.members.extend(requests.into_iter().map(|r| Member {
                        id: r.membership,
                        user: r.user,
                        role: Role::Member,
                        status: Status::Active,
                    }));
                }
            }
            GroupChange::Details {
                name,
                topic,
                avatar,
            } => {
                if let Some(name) = name {
                    g.name = name.clone();
                    t.info.name = name
                }
                if let Some(topic) = topic {
                    g.topic = topic
                }
                if let Some(b) = avatar {
                    g.photo = Some(self.store_avatar(b));
                    t.info.photo = g.photo.clone();
                    t.info.avatar = None
                }
            }
            GroupChange::Personal { nickname, avatar } => {
                let m = g.members.iter_mut().find(|m| m.user.id == *uid).unwrap();
                if let Some(n) = nickname {
                    m.user.name = n
                }
                if let Some(b) = avatar {
                    m.user.photo = Some(self.store_avatar(b))
                }
            }
            GroupChange::Add(users) => {
                if users.iter().any(|u| {
                    t.former.iter().any(|m| {
                        matches!(m.status, Status::Banned | Status::Removed) && m.user.id == u.id
                    })
                }) {
                    return Err("Cannot add a blocked contact".into());
                }
                for u in users {
                    t.former.retain(|m| m.user.id != u.id);
                    g.members.push(Member {
                        id: format!("new-{}-{}", g.members.len(), u.id),
                        user: u,
                        role: Role::Member,
                        status: Status::Active,
                    })
                }
            }
            GroupChange::Member(action, mut target) => {
                if action == MemberAction::Ban {
                    let m = t
                        .former
                        .iter_mut()
                        .find(|m| **m == target)
                        .ok_or("Membership changed")?;
                    m.status = Status::Banned;
                } else {
                    let j = g
                        .members
                        .iter()
                        .position(|m| m.id == target.id)
                        .ok_or("Membership changed")?;
                    match action {
                        MemberAction::Promote => g.members[j].role = Role::Admin,
                        MemberAction::Demote => g.members[j].role = Role::Member,
                        MemberAction::Transfer => {
                            for m in &mut g.members {
                                if m.role == Role::Owner {
                                    m.role = Role::Admin
                                }
                            }
                            g.members[j].role = Role::Owner;
                        }
                        MemberAction::Remove => {
                            g.members.remove(j);
                            target.status = Status::Removed;
                            t.former.push(target)
                        }
                        MemberAction::Ban => unreachable!(),
                    }
                }
            }
            GroupChange::Leave | GroupChange::Delete => {
                let thread = threads.remove(pos);
                if matches!(change, GroupChange::Leave) {
                    self.past_groups.lock().unwrap().push((
                        FormerGroup {
                            id: thread.info.id.clone(),
                            name: thread.info.name.clone(),
                            eligibility: Eligibility::Left,
                        },
                        thread,
                    ));
                }
                return Ok(());
            }
        }
        t.info.kind = Kind::Group {
            members: Some(g.members.len()),
        };
        Ok(())
    }
}
