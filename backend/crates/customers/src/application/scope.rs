use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::ports::Member;
use crate::enterprise::entities::AgencyMember;
use crate::enterprise::value_objects::{Origin, Ownership};

pub const READ_ALL_PERMISSION: &str = "customer:read_all";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    workspace_id: Uuid,
    agency_member_id: Option<Uuid>,
    author_id: Option<Uuid>,
    sees: Sees,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sees {
    Everything,
    Only { member_id: Uuid, user_id: Uuid },
}

impl From<&Actor> for Scope {
    fn from(actor: &Actor) -> Self {
        let sees = if actor.require(READ_ALL_PERMISSION).is_ok() {
            Sees::Everything
        } else {
            let known = actor.agency_member_id().map(|id| (id, actor.user_id()));
            let (member_id, user_id) = known.unwrap_or_default();
            Sees::Only { member_id, user_id }
        };
        Self {
            workspace_id: actor.workspace_id(),
            agency_member_id: actor.agency_member_id(),
            author_id: Some(actor.user_id()),
            sees,
        }
    }
}

impl Scope {
    pub fn everything_in(workspace_id: Uuid) -> Self {
        Self {
            workspace_id,
            agency_member_id: None,
            author_id: None,
            sees: Sees::Everything,
        }
    }

    pub fn of_member(workspace_id: Uuid, member: &Member) -> Self {
        let sees = if member.sees_all_customers {
            Sees::Everything
        } else {
            Sees::Only {
                member_id: member.id,
                user_id: member.user_id,
            }
        };
        Self {
            workspace_id,
            agency_member_id: member.is_in_agency.then_some(member.id),
            author_id: Some(member.user_id),
            sees,
        }
    }

    pub fn origin(&self, chosen: Option<Ownership>) -> Result<Option<Origin>, UseCaseError> {
        let refuse = |message| Err(UseCaseError::validation("ownership", message));
        match (self.agency_member_id, chosen) {
            (None, None) => Ok(None),
            (None, Some(_)) => refuse("Esta conta não separa quem trouxe o cliente."),
            (Some(_), None) => refuse("Diga quem trouxe este cliente."),
            (Some(member_id), Some(ownership)) => Ok(Some(Origin::Registered {
                ownership,
                member_id,
            })),
        }
    }

    pub fn agency_member_id(&self) -> Option<Uuid> {
        self.agency_member_id
    }

    pub fn author_id(&self) -> Option<Uuid> {
        self.author_id
    }

    pub fn agency_member(&self) -> Option<AgencyMember> {
        self.agency_member_id.map(|id| AgencyMember {
            id,
            is_manager: self.sees == Sees::Everything,
        })
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn only_member(&self) -> Option<Uuid> {
        match self.sees {
            Sees::Everything => None,
            Sees::Only { member_id, .. } => Some(member_id),
        }
    }

    pub fn only_user(&self) -> Option<Uuid> {
        match self.sees {
            Sees::Everything => None,
            Sees::Only { user_id, .. } => Some(user_id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared_kernel::Channel;

    use crate::test_support::{actor, broker};

    #[test]
    fn only_the_permission_opens_everything_and_an_unknown_membership_opens_nothing() {
        let workspace_id = Uuid::now_v7();
        let all = Scope::from(&actor(workspace_id, &[]));
        assert_eq!((all.only_member(), all.only_user()), (None, None));

        let known = broker(workspace_id);
        let scope = Scope::from(&known);
        assert_eq!(scope.only_member(), known.agency_member_id());
        assert_eq!(scope.only_user(), Some(known.user_id()));

        let permissions = vec!["customer:read".into()];
        let unknown = Actor::new(known.user_id(), workspace_id, permissions, Channel::Web);
        let unknown = Scope::from(&unknown);
        assert_eq!(unknown.only_member(), Some(Uuid::nil()));
        assert_eq!(unknown.only_user(), Some(Uuid::nil()));
    }

    #[test]
    fn who_brought_the_customer_is_said_only_and_always_in_an_agency() {
        let workspace_id = Uuid::now_v7();
        let individual = Scope::from(&actor(workspace_id, &[]));
        assert!(individual.origin(None).unwrap().is_none());
        let agency = Scope::from(&broker(workspace_id));
        for refused in [
            individual.origin(Some(Ownership::Broker)),
            agency.origin(None),
        ] {
            assert!(
                matches!(refused, Err(UseCaseError::Validation { field, .. }) if field.as_deref() == Some("ownership"))
            );
        }
        let mine = agency.origin(Some(Ownership::Broker)).unwrap().unwrap();
        assert_eq!(mine.owner_member_id(), agency.agency_member_id());
        let given = agency.origin(Some(Ownership::Agency)).unwrap().unwrap();
        assert_eq!(given.owner_member_id(), None);
        assert_eq!(given.registered_by(), agency.agency_member_id());
    }
}
