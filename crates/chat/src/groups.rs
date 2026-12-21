//! Group membership IDs and user IDs have different lifetimes. Never apply a
//! confirmation to a replacement membership, even for the same person.
use super::{Bytes, Result, User};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Owner,
    Admin,
    Member,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Active,
    Left,
    Removed,
    Banned,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub id: String,
    pub user: User,
    pub role: Role,
    pub status: Status,
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Admission {
    pub searchable: Option<bool>,
    pub approval: Option<bool>,
    pub ask: Option<bool>,
    pub question: String,
    pub campus: bool,
}
impl Admission {
    pub fn audience(&self) -> String {
        let visibility = if self.campus {
            "Campus rules apply. Check visibility in GroupMe."
        } else {
            match self.searchable {
                Some(true) => "Anyone can find this group in Discover.",
                Some(false) => "Hidden from Discover. Existing invite links may still work.",
                None => "Discovery audience unavailable.",
            }
        };
        let join = match self.approval {
            Some(true) if self.ask == Some(true) => {
                "Joining requires an answer and admin approval."
            }
            Some(true) => "Joining requires admin approval.",
            Some(false) => "People with access can join without approval.",
            None => "Admission rules unavailable.",
        };
        format!("{visibility} {join}")
    }
    fn valid_edit(&self, next: &Self) -> bool {
        let question_changed = self.question != next.question;
        let ask_changed = self.ask != next.ask;
        let visibility_changed = self.searchable != next.searchable;
        self != next
            && self.campus == next.campus
            && !(visibility_changed && self.campus)
            && self.searchable.is_some() == next.searchable.is_some()
            && self.approval.is_some() == next.approval.is_some()
            && self.ask.is_some() == next.ask.is_some()
            && (!ask_changed || next.approval == Some(true) || next.ask == Some(false))
            && (!question_changed
                || (next.ask == Some(false) && next.question.is_empty())
                || (next.approval == Some(true)
                    && next.ask == Some(true)
                    && !next.question.trim().is_empty()))
    }
}
#[derive(Clone, PartialEq, Debug)]
pub struct JoinRequest {
    pub membership: String,
    pub user: User,
    pub answer: Option<String>,
    pub mutuals: Option<usize>,
}
#[derive(Clone, Default)]
pub struct GroupInfo {
    /// Existing private invitation. Never log or persist it.
    pub share_url: Option<String>,
    pub name: String,
    pub topic: String,
    pub photo: Option<String>,
    pub members: Vec<Member>,
    pub admission: Admission,
    pub locations: Vec<String>,
    pub category: Option<String>,
    pub limit: Option<u64>,
    // Only services supporting decisions populate this verified snapshot.
    pub actionable_requests: Option<Vec<JoinRequest>>,
    pub open: bool,
    pub announcement: bool,
    pub self_delete: Option<bool>,
    pub admin_delete: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MemberAction {
    Remove,
    Promote,
    Demote,
    Ban,
    Transfer,
}
#[derive(Clone)]
pub enum GroupChange {
    Admission {
        before: Admission,
        after: Admission,
    },
    Decide {
        requests: Vec<JoinRequest>,
        approve: bool,
    },
    Details {
        name: Option<String>,
        topic: Option<String>,
        avatar: Option<Bytes>,
    },
    Personal {
        nickname: Option<String>,
        avatar: Option<Bytes>,
    },
    Add(Vec<User>),
    Member(MemberAction, Member),
    Leave,
    Delete,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eligibility {
    Left,
    Removed,
    Pending,
    Unavailable,
    Denied,
}

#[derive(Clone)]
pub struct FormerGroup {
    pub id: String,
    pub name: String,
    pub eligibility: Eligibility,
}

#[derive(Clone)]
pub enum Rejoin {
    Active(Box<super::Conversation>),
    Inactive(Eligibility),
}
impl GroupInfo {
    pub fn find(&self, uid: &str) -> Option<&Member> {
        self.members
            .iter()
            .find(|m| m.user.id == uid && m.status == Status::Active)
    }
    pub fn owner(&self, uid: &str) -> bool {
        self.find(uid).is_some_and(|m| m.role == Role::Owner)
    }
    pub fn admin(&self, uid: &str) -> bool {
        self.find(uid)
            .is_some_and(|m| matches!(m.role, Role::Owner | Role::Admin))
    }
    pub fn manage(&self, uid: &str) -> bool {
        self.admin(uid) || (self.open && self.find(uid).is_some())
    }
    pub fn allows_deletion(&self, uid: &str, author: &str) -> bool {
        (uid == author && self.self_delete != Some(false)) || (self.admin_delete && self.admin(uid))
    }
    pub fn allows(&self, uid: &str, action: MemberAction, target: &Member) -> bool {
        if uid == target.user.id || target.id.is_empty() || target.role == Role::Owner {
            return false;
        }
        if action == MemberAction::Ban {
            return self.admin(uid)
                && target.status == Status::Left
                && self.find(&target.user.id).is_none();
        }
        if self.find(&target.user.id) != Some(target) {
            return false;
        }
        match action {
            MemberAction::Remove => {
                self.owner(uid) || (self.manage(uid) && target.role == Role::Member)
            }
            MemberAction::Promote => self.owner(uid) && target.role == Role::Member,
            MemberAction::Demote => self.owner(uid) && target.role == Role::Admin,
            MemberAction::Transfer => self.owner(uid),
            MemberAction::Ban => false,
        }
    }
    pub fn validate(&self, uid: &str, change: &GroupChange) -> Result<()> {
        self.validate_with_requests(uid, change, self.actionable_requests.as_deref())
    }
    pub fn validate_with_requests(
        &self,
        uid: &str,
        change: &GroupChange,
        pending: Option<&[JoinRequest]>,
    ) -> Result<()> {
        use GroupChange::*;
        let Some(me) = self.find(uid) else {
            return Err("You’re no longer an active member.".into());
        };
        let allowed = match change {
            Admission { before, after } => {
                if before != &self.admission {
                    return Err("Admission settings have changed. Refresh before editing.".into());
                }
                self.admin(uid) && before.valid_edit(after)
            }
            Decide { requests, .. } => {
                let mut seen = std::collections::HashSet::new();
                if requests.is_empty()
                    || requests.iter().any(|r| {
                        r.membership.is_empty()
                            || !seen.insert(&r.membership)
                            || self.find(&r.user.id).is_some()
                            || !pending.is_some_and(|list| list.contains(r))
                    })
                {
                    return Err("Request changed or no longer pending. Refresh the list.".into());
                }
                self.admin(uid)
            }
            Details {
                name,
                topic,
                avatar,
            } => {
                if name.as_ref().is_some_and(|s| s.trim().is_empty()) {
                    return Err("Enter a group name.".into());
                }
                self.manage(uid) && (name.is_some() || topic.is_some() || avatar.is_some())
            }
            Personal { nickname, avatar } => {
                if nickname
                    .as_ref()
                    .is_some_and(|s| s.trim().is_empty() || s.chars().count() > 50)
                {
                    return Err("Use 1–50 characters for your nickname.".into());
                }
                nickname.is_some() || avatar.is_some()
            }
            Add(users) => {
                let mut unique = std::collections::HashSet::new();
                if users.is_empty()
                    || users.iter().any(|u| {
                        u.id.is_empty()
                            || u.name.trim().is_empty()
                            || self.find(&u.id).is_some()
                            || !unique.insert(&u.id)
                    })
                {
                    return Err("Choose distinct contacts who aren’t already members.".into());
                }
                self.manage(uid)
            }
            Member(action, m) => self.allows(uid, *action, m),
            Leave => me.role != Role::Owner && !me.id.is_empty(),
            Delete => me.role == Role::Owner,
        };
        allowed
            .then_some(())
            .ok_or_else(|| "Permissions or membership changed. Reopen group settings.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MemberAction::*;
    fn member(id: &str, role: Role) -> Member {
        Member {
            id: format!("membership-{id}"),
            user: User {
                id: id.into(),
                name: id.into(),
                photo: None,
            },
            role,
            status: Status::Active,
        }
    }
    #[test]
    fn admission_rejects_unknown_campus_and_stale_changes() {
        let mut g = GroupInfo {
            members: vec![member("o", Role::Owner), member("m", Role::Member)],
            open: true,
            ..Default::default()
        };
        let change = |g: &GroupInfo| GroupChange::Admission {
            before: g.admission.clone(),
            after: Admission {
                searchable: Some(true),
                ..g.admission.clone()
            },
        };
        assert!(g.validate("o", &change(&g)).is_err());
        g.admission.searchable = Some(false);
        let candidate = change(&g);
        assert!(g.validate("m", &candidate).is_err());
        assert!(g.validate("o", &candidate).is_ok());
        g.admission.campus = true;
        assert!(g.validate("o", &candidate).is_err());
        assert!(g.validate("o", &change(&g)).is_err());
    }
    #[test]
    fn permissions_are_target_specific() {
        let mut g = GroupInfo {
            members: vec![
                member("o", Role::Owner),
                member("a", Role::Admin),
                member("b", Role::Admin),
                member("m", Role::Member),
                member("n", Role::Member),
            ],
            ..Default::default()
        };
        let other = g.members[4].clone();
        assert!(g.allows("o", Promote, &other));
        assert!(g.allows("o", Demote, &g.members[1]));
        assert!(g.allows("o", Transfer, &other));
        assert!(!g.allows("a", Promote, &other));
        assert!(!g.allows("a", Remove, &g.members[2]));
        assert!(!g.allows("a", Demote, &g.members[2]));
        assert!(g.allows("a", Remove, &other));
        assert!(!g.allows("m", Remove, &other));
        assert!(g.validate("o", &GroupChange::Leave).is_err());
        assert!(g.validate("o", &GroupChange::Delete).is_ok());
        assert!(g.validate("a", &GroupChange::Delete).is_err());
        g.open = true;
        assert!(g.allows("m", Remove, &other));
        assert!(!g.allows("m", Remove, &g.members[1]));
        assert!(!g.allows("m", Remove, &g.members[0]));
        assert!(!g.allows("m", Remove, &g.members[3]));
        g.members[4].id = "replacement".into();
        assert!(!g.allows("o", Remove, &other));
        let mut former = member("f", Role::Member);
        former.status = Status::Left;
        assert!(g.allows("a", Ban, &former));
        assert!(!g.allows("m", Ban, &former));
        former.status = Status::Banned;
        assert!(!g.allows("o", Ban, &former));
    }
}

pub const GROUP_NAME_LIMIT: usize = 140;
pub fn group_name(input: &str) -> Result<&str> {
    let name = input.trim();
    if name.is_empty() {
        return Err("Enter a group name.".into());
    }
    if name.chars().any(char::is_control) || name.chars().count() > GROUP_NAME_LIMIT {
        return Err(format!(
            "Use one line of up to {GROUP_NAME_LIMIT} characters."
        ));
    }
    Ok(name)
}

/// Omit access to keep the service's defaults.
#[derive(Clone, Default)]
pub struct NewGroup {
    pub name: String,
    pub topic: String,
    pub avatar: Option<Bytes>,
    pub access: Option<GroupAccess>,
}

#[derive(Clone, Default)]
pub struct GroupAccess {
    pub open: bool,
    pub searchable: bool,
    pub approval: bool,
    pub question: String,
}

impl NewGroup {
    pub fn validate(&self) -> Result<&str> {
        let name = group_name(&self.name)?;
        if self.topic.trim().chars().count() > 255 {
            return Err("Use up to 255 characters for the group topic.".into());
        }
        if self
            .access
            .as_ref()
            .is_some_and(|a| !a.approval && !a.question.is_empty())
        {
            return Err("A join question requires approval.".into());
        }
        Ok(name)
    }
}

/// Creation returns an owner-verified roster, without inviting anyone.
#[derive(Clone)]
pub struct CreatedGroup {
    pub id: String,
    pub info: GroupInfo,
    /// Creation succeeded, but optional settings could not be verified.
    pub warning: Option<String>,
}
impl CreatedGroup {
    pub fn conversation(&self) -> super::Conversation {
        super::Conversation {
            id: self.id.clone(),
            name: self.info.name.clone(),
            kind: super::Kind::Group {
                members: Some(self.info.members.len()),
            },
            peer: None,
            avatar: None,
            photo: self.info.photo.clone(),
            default_reaction: Default::default(),
            unread: 0,
            latest: None,
        }
    }
}
