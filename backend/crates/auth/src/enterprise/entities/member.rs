use shared_kernel::{Actor, Channel, UseCaseError};
use uuid::Uuid;

use crate::enterprise::value_objects::{Role, WorkspaceKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberData {
    pub workspace_id: Uuid,
    pub workspace_kind: WorkspaceKind,
    pub user_id: Uuid,
    pub role: Role,
    pub finance_granted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    id: Uuid,
    data: MemberData,
}

impl Member {
    pub fn new(data: MemberData) -> Result<Self, UseCaseError> {
        if data.finance_granted && !data.role.accepts_finance_grant() {
            return Err(UseCaseError::validation(
                "finance_granted",
                "O acesso ao financeiro só pode ser liberado para Administrador ou Corretor.",
            ));
        }
        Ok(Self {
            id: Uuid::now_v7(),
            data,
        })
    }

    pub fn restore(id: Uuid, data: MemberData) -> Self {
        Self { id, data }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.data.workspace_id
    }

    pub fn user_id(&self) -> Uuid {
        self.data.user_id
    }

    pub fn role(&self) -> Role {
        self.data.role
    }

    pub fn finance_granted(&self) -> bool {
        self.data.finance_granted
    }

    pub fn ensure_can_assign(&self, role: Role) -> Result<(), UseCaseError> {
        match role {
            Role::Owner => Err(UseCaseError::validation("role", "Escolha um papel.")),
            Role::Finance if self.data.role != Role::Owner => Err(UseCaseError::Forbidden),
            _ => Ok(()),
        }
    }

    pub fn ensure_managed_by(&self, manager: &Member) -> Result<(), UseCaseError> {
        if self.data.role == Role::Owner || self.id == manager.id {
            return Err(UseCaseError::Forbidden);
        }
        Ok(())
    }

    pub fn reassigned(
        &self,
        manager: &Member,
        role: Role,
        finance_granted: Option<bool>,
    ) -> Result<Self, UseCaseError> {
        self.ensure_managed_by(manager)?;
        if role != self.data.role {
            manager.ensure_can_assign(role)?;
        }
        let kept = self.data.finance_granted && role.accepts_finance_grant();
        let finance_granted = finance_granted.unwrap_or(kept);
        if finance_granted != kept && manager.data.role != Role::Owner {
            return Err(UseCaseError::Forbidden);
        }
        let mut reassigned = Self::new(MemberData {
            role,
            finance_granted,
            ..self.data
        })?;
        reassigned.id = self.id;
        Ok(reassigned)
    }

    pub fn permissions(&self) -> Vec<String> {
        let granted = self.data.finance_granted.then_some("finance:access");
        let sees_all = self
            .data
            .role
            .sees_all_customers(self.data.workspace_kind)
            .then_some("customer:read_all");
        self.data
            .role
            .permissions()
            .iter()
            .copied()
            .chain(granted)
            .chain(sees_all)
            .map(str::to_string)
            .collect()
    }

    pub fn actor(&self, channel: Channel) -> Actor {
        let actor = Actor::new(
            self.data.user_id,
            self.data.workspace_id,
            self.permissions(),
            channel,
        );
        match self.data.workspace_kind {
            WorkspaceKind::Agency => actor.in_agency(self.id),
            WorkspaceKind::Individual => actor,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(role: Role, finance_granted: bool) -> MemberData {
        MemberData {
            workspace_id: Uuid::now_v7(),
            workspace_kind: WorkspaceKind::Individual,
            user_id: Uuid::now_v7(),
            role,
            finance_granted,
        }
    }

    #[test]
    fn each_role_has_exactly_the_permissions_of_the_matrix() {
        let matrix = [
            ("workspace:write", [true, true, false, false, false]),
            ("member:write", [true, true, false, false, false]),
            ("member:read", [true, true, true, true, true]),
            ("audit:read", [true, true, false, false, false]),
            ("billing:read", [true, true, false, false, false]),
            ("customer:read", [true, true, true, false, true]),
            ("customer:write", [true, true, true, false, true]),
            ("customer:document", [true, true, true, false, false]),
            ("customer:manage", [true, true, false, false, false]),
            ("customer:read_all", [true, true, true, false, true]),
            ("deal:close", [true, true, true, false, false]),
            ("property:read", [true, true, true, false, true]),
            ("property:write", [true, true, true, false, true]),
            ("property:manage", [true, true, false, false, false]),
            ("finance:access", [true, false, false, true, false]),
            ("finance:manage", [true, false, false, false, false]),
        ];
        for (index, role) in Role::ALL.into_iter().enumerate() {
            let member = Member::new(data(role, false)).unwrap();
            let actor = member.actor(Channel::Web);
            for (permission, expected) in matrix {
                assert_eq!(
                    actor.require(permission).is_ok(),
                    expected[index],
                    "{role:?} {permission}"
                );
            }
            let expected_count = matrix.iter().filter(|(_, row)| row[index]).count();
            assert_eq!(member.permissions().len(), expected_count, "{role:?}");
            // Who erases a customer reads every property that goes with them.
            let manages = |what: &str| actor.require(what).is_ok();
            assert!(!manages("customer:manage") || manages("property:manage"));
            assert_eq!(actor.agency_member_id(), None);
            assert_eq!(actor.user_id(), member.user_id());
            assert_eq!(actor.workspace_id(), member.workspace_id());
        }
    }

    #[test]
    fn in_an_agency_only_owner_and_admin_see_every_customer() {
        for role in Role::ALL {
            let mut agency = data(role, false);
            agency.workspace_kind = WorkspaceKind::Agency;
            let member = Member::new(agency).unwrap();
            let actor = member.actor(Channel::Web);
            assert_eq!(
                actor.require("customer:read_all").is_ok(),
                matches!(role, Role::Owner | Role::Admin),
                "{role:?}"
            );
            assert_eq!(actor.agency_member_id(), Some(member.id()));
        }
    }

    #[test]
    fn finance_access_can_be_granted_only_to_admin_and_broker() {
        for role in Role::ALL {
            let member = Member::new(data(role, true));
            if matches!(role, Role::Admin | Role::Broker) {
                let actor = member.unwrap().actor(Channel::Web);
                assert!(actor.require("finance:access").is_ok());
                assert!(actor.require("finance:manage").is_err());
            } else {
                let error = member.unwrap_err().body().error;
                assert_eq!(error.field.as_deref(), Some("finance_granted"), "{role:?}");
            }
        }
    }

    #[test]
    fn only_the_owner_hands_out_finance_access_and_nobody_hands_out_ownership() {
        for manager_role in [Role::Owner, Role::Admin] {
            let manager = Member::new(data(manager_role, false)).unwrap();
            let is_owner = manager_role == Role::Owner;
            for role in Role::ALL {
                let target = Member::new(data(Role::Broker, false)).unwrap();
                let expected = role != Role::Owner && (is_owner || role != Role::Finance);
                assert_eq!(manager.ensure_can_assign(role).is_ok(), expected);
                assert_eq!(target.reassigned(&manager, role, None).is_ok(), expected);
            }
            for (granted, wanted) in [(false, true), (true, false)] {
                let target = Member::new(data(Role::Broker, granted)).unwrap();
                let changed = target.reassigned(&manager, Role::Broker, Some(wanted));
                assert_eq!(changed.is_ok(), is_owner);
                let same = target.reassigned(&manager, Role::Admin, Some(granted));
                assert_eq!(same.unwrap().finance_granted(), granted);
            }
        }
    }

    #[test]
    fn a_role_that_does_not_accept_the_grant_drops_it() {
        let admin = Member::new(data(Role::Admin, false)).unwrap();
        let target = Member::new(data(Role::Broker, true)).unwrap();

        let assistant = target.reassigned(&admin, Role::Assistant, None).unwrap();
        let broker = assistant.reassigned(&admin, Role::Broker, None).unwrap();

        assert_eq!(assistant.id(), target.id());
        assert!(!assistant.finance_granted() && !broker.finance_granted());
    }

    #[test]
    fn the_owner_and_the_own_membership_cannot_be_changed() {
        let owner = Member::new(data(Role::Owner, false)).unwrap();
        let admin = Member::new(data(Role::Admin, false)).unwrap();
        for (target, manager) in [(&owner, &admin), (&owner, &owner), (&admin, &admin)] {
            assert!(matches!(
                target.reassigned(manager, Role::Broker, None),
                Err(UseCaseError::Forbidden)
            ));
        }
    }
}
