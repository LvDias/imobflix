use shared_kernel::{Actor, Channel, UseCaseError};
use uuid::Uuid;

use crate::enterprise::value_objects::Role;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberData {
    pub workspace_id: Uuid,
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

    pub fn permissions(&self) -> Vec<String> {
        let granted = self.data.finance_granted.then_some("finance:access");
        self.data
            .role
            .permissions()
            .iter()
            .copied()
            .chain(granted)
            .map(str::to_string)
            .collect()
    }

    pub fn actor(&self, channel: Channel) -> Actor {
        Actor::new(
            self.data.user_id,
            self.data.workspace_id,
            self.permissions(),
            channel,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(role: Role, finance_granted: bool) -> MemberData {
        MemberData {
            workspace_id: Uuid::now_v7(),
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
            ("finance:access", [true, false, false, true, false]),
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
            assert_eq!(role.permissions().len(), expected_count, "{role:?}");
            assert_eq!(actor.user_id(), member.user_id());
            assert_eq!(actor.workspace_id(), member.workspace_id());
        }
    }

    #[test]
    fn finance_access_can_be_granted_only_to_admin_and_broker() {
        for role in Role::ALL {
            let member = Member::new(data(role, true));
            if matches!(role, Role::Admin | Role::Broker) {
                let actor = member.unwrap().actor(Channel::Web);
                assert!(actor.require("finance:access").is_ok());
            } else {
                let error = member.unwrap_err().body().error;
                assert_eq!(error.field.as_deref(), Some("finance_granted"), "{role:?}");
            }
        }
    }
}
