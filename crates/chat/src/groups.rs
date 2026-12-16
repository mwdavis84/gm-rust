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
#[derive(Clone, Default)]
pub struct GroupInfo {
    pub name: String,
    pub topic: String,
    pub photo: Option<String>,
    pub members: Vec<Member>,
    pub open: bool,
    pub announcement: bool,
    pub self_delete: Option<bool>,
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
        use GroupChange::*;
        let Some(me) = self.find(uid) else {
            return Err("You’re no longer an active member.".into());
        };
        let allowed = match change {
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
