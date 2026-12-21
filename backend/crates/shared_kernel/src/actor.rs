use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use uuid::Uuid;

use crate::{Channel, UseCaseError};

#[derive(Debug, Clone)]
pub struct Actor {
    user_id: Uuid,
    workspace_id: Uuid,
    permissions: Vec<String>,
    channel: Channel,
}

impl Actor {
    pub fn new(
        user_id: Uuid,
        workspace_id: Uuid,
        permissions: Vec<String>,
        channel: Channel,
    ) -> Self {
        Self {
            user_id,
            workspace_id,
            permissions,
            channel,
        }
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn channel(&self) -> Channel {
        self.channel
    }

    pub fn require(&self, permission: &str) -> Result<(), UseCaseError> {
        if self.permissions.iter().any(|granted| granted == permission) {
            Ok(())
        } else {
            Err(UseCaseError::Forbidden)
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Actor {
    type Rejection = UseCaseError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Actor>()
            .cloned()
            .ok_or(UseCaseError::Unauthorized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn require_checks_granted_permissions() {
        let actor = Actor::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            vec!["audit:read".to_string()],
            Channel::Web,
        );
        assert!(actor.require("audit:read").is_ok());
        assert!(matches!(
            actor.require("finance:read"),
            Err(UseCaseError::Forbidden)
        ));
    }
}
