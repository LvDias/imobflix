use shared_kernel::UseCaseError;

use super::WorkspaceKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Owner,
    Admin,
    Broker,
    Finance,
    Assistant,
}

impl Role {
    pub const ALL: [Role; 5] = [
        Role::Owner,
        Role::Admin,
        Role::Broker,
        Role::Finance,
        Role::Assistant,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Admin => "admin",
            Role::Broker => "broker",
            Role::Finance => "finance",
            Role::Assistant => "assistant",
        }
    }

    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        Self::ALL
            .into_iter()
            .find(|role| role.as_str() == value)
            .ok_or_else(|| UseCaseError::validation("role", "Escolha um papel."))
    }

    pub fn accepts_finance_grant(self) -> bool {
        matches!(self, Role::Admin | Role::Broker)
    }

    pub fn can_invite(self) -> bool {
        self.permissions().contains(&"member:write")
    }

    pub fn sees_all_customers(self, kind: WorkspaceKind) -> bool {
        match kind {
            WorkspaceKind::Individual => self != Role::Finance,
            WorkspaceKind::Agency => matches!(self, Role::Owner | Role::Admin),
        }
    }

    pub fn permissions(self) -> &'static [&'static str] {
        match self {
            Role::Owner => &[
                "workspace:write",
                "member:write",
                "member:read",
                "audit:read",
                "billing:read",
                "customer:read",
                "customer:write",
                "customer:document",
                "customer:manage",
                "deal:close",
                "property:read",
                "property:write",
                "property:manage",
                "finance:access",
                "finance:manage",
            ],
            Role::Admin => &[
                "workspace:write",
                "member:write",
                "member:read",
                "audit:read",
                "billing:read",
                "customer:read",
                "customer:write",
                "customer:document",
                "customer:manage",
                "deal:close",
                "property:read",
                "property:write",
                "property:manage",
            ],
            Role::Broker => &[
                "member:read",
                "customer:read",
                "customer:write",
                "customer:document",
                "deal:close",
                "property:read",
                "property:write",
            ],
            Role::Assistant => &[
                "member:read",
                "customer:read",
                "customer:write",
                "property:read",
                "property:write",
            ],
            Role::Finance => &["member:read", "finance:access"],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_role_and_refuses_others_on_role() {
        for role in Role::ALL {
            assert_eq!(Role::parse(role.as_str()).unwrap(), role);
        }
        let error = Role::parse("root").unwrap_err().body().error;
        assert_eq!(error.field.as_deref(), Some("role"));
    }
}
