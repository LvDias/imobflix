use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use uuid::Uuid;

use crate::{Channel, UseCaseError};

const ASSISTANT_PERMISSIONS: [&str; 3] = ["customer:read", "customer:read_all", "finance:access"];

#[derive(Debug, Clone)]
pub struct Actor {
    user_id: Uuid,
    workspace_id: Uuid,
    permissions: Vec<String>,
    channel: Channel,
    agency_member_id: Option<Uuid>,
}

impl Actor {
    pub fn new(
        user_id: Uuid,
        workspace_id: Uuid,
        mut permissions: Vec<String>,
        channel: Channel,
    ) -> Self {
        if channel == Channel::Assistant {
            permissions.retain(|granted| ASSISTANT_PERMISSIONS.contains(&granted.as_str()));
        }
        Self {
            user_id,
            workspace_id,
            permissions,
            channel,
            agency_member_id: None,
        }
    }

    pub fn in_agency(self, member_id: Uuid) -> Self {
        Self {
            agency_member_id: Some(member_id),
            ..self
        }
    }

    pub fn agency_member_id(&self) -> Option<Uuid> {
        self.agency_member_id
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

    pub fn require_change(&self) -> Result<(), UseCaseError> {
        if self.channel == Channel::Assistant {
            return Err(UseCaseError::Forbidden);
        }
        Ok(())
    }

    /// Whether nothing that this one may do was lost since. A new permission changes nothing.
    pub fn still_holds(&self, now: &Actor) -> bool {
        let is_kept = |permission: &String| now.permissions.contains(permission);
        self.permissions.iter().all(is_kept)
    }

    pub fn require(&self, permission: &str) -> Result<(), UseCaseError> {
        if self.permissions.iter().any(|granted| granted == permission) {
            Ok(())
        } else {
            Err(UseCaseError::Forbidden)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignedInUser {
    pub user_id: Uuid,
    pub session_id: Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorRefusal {
    WorkspaceChoiceRequired,
    AccountSuspended,
    WorkspaceChanged,
    PageOutdated,
}

impl From<ActorRefusal> for UseCaseError {
    fn from(refusal: ActorRefusal) -> Self {
        match refusal {
            ActorRefusal::WorkspaceChoiceRequired => UseCaseError::WorkspaceChoiceRequired,
            ActorRefusal::AccountSuspended => UseCaseError::AccountSuspended,
            ActorRefusal::WorkspaceChanged => UseCaseError::WorkspaceChanged,
            ActorRefusal::PageOutdated => UseCaseError::PageOutdated,
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for SignedInUser {
    type Rejection = UseCaseError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<SignedInUser>()
            .copied()
            .ok_or(UseCaseError::Unauthorized)
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Actor {
    type Rejection = UseCaseError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        if let Some(refusal) = parts.extensions.get::<ActorRefusal>() {
            return Err((*refusal).into());
        }
        match parts.extensions.get::<Actor>() {
            Some(actor) => Ok(actor.clone()),
            None if parts.extensions.get::<SignedInUser>().is_some() => {
                Err(UseCaseError::WorkspaceRequired)
            }
            None => Err(UseCaseError::Unauthorized),
        }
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

    #[test]
    fn only_a_lost_permission_is_told_apart() {
        let with = |permissions: &[&str]| {
            let permissions = permissions.iter().map(|one| one.to_string()).collect();
            Actor::new(Uuid::now_v7(), Uuid::now_v7(), permissions, Channel::Web)
        };
        let before = with(&["property:read", "property:write"]);
        assert!(before.still_holds(&with(&["property:write", "property:read"])));
        assert!(before.still_holds(&with(&["property:read", "property:write", "audit:read"])));
        assert!(!before.still_holds(&with(&["property:read", "audit:read"])));
    }

    #[test]
    fn the_assistant_keeps_only_the_reading_the_person_has() {
        let owner = [
            "workspace:write",
            "member:write",
            "member:read",
            "audit:read",
            "billing:read",
            "customer:read",
            "customer:read_all",
            "customer:write",
            "customer:document",
            "customer:manage",
            "deal:close",
            "finance:access",
            "finance:manage",
        ];
        let actor = |permissions: &[&str], channel| {
            let permissions = permissions.iter().map(|name| name.to_string()).collect();
            Actor::new(Uuid::now_v7(), Uuid::now_v7(), permissions, channel)
        };
        assert_eq!(
            actor(&owner, Channel::Assistant).permissions,
            ASSISTANT_PERMISSIONS
        );
        assert_eq!(
            actor(&["customer:read", "customer:write"], Channel::Assistant).permissions,
            ["customer:read"]
        );
        assert_eq!(actor(&owner, Channel::Web).permissions, owner);
        assert!(actor(&owner, Channel::Assistant).require_change().is_err());
        assert!(actor(&owner, Channel::Web).require_change().is_ok());
    }

    #[tokio::test]
    async fn actor_is_401_when_signed_out_and_403_when_signed_in_without_a_workspace() {
        let (mut parts, ()) = axum::http::Request::new(()).into_parts();
        assert!(matches!(
            Actor::from_request_parts(&mut parts, &()).await,
            Err(UseCaseError::Unauthorized)
        ));
        assert!(matches!(
            SignedInUser::from_request_parts(&mut parts, &()).await,
            Err(UseCaseError::Unauthorized)
        ));

        let user = SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        };
        parts.extensions.insert(user);
        assert_eq!(
            SignedInUser::from_request_parts(&mut parts, &())
                .await
                .unwrap(),
            user
        );
        assert!(matches!(
            Actor::from_request_parts(&mut parts, &()).await,
            Err(UseCaseError::WorkspaceRequired)
        ));
    }

    #[tokio::test]
    async fn a_refusal_wins_over_the_actor() {
        let (mut parts, ()) = axum::http::Request::new(()).into_parts();
        parts.extensions.insert(Actor::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            Vec::new(),
            Channel::Web,
        ));
        for (refusal, code) in [
            (
                ActorRefusal::WorkspaceChoiceRequired,
                "workspace_choice_required",
            ),
            (ActorRefusal::AccountSuspended, "account_suspended"),
            (ActorRefusal::WorkspaceChanged, "workspace_changed"),
            (ActorRefusal::PageOutdated, "page_outdated"),
        ] {
            parts.extensions.insert(refusal);
            let refused = Actor::from_request_parts(&mut parts, &()).await;
            assert_eq!(refused.unwrap_err().body().error.code, code);
        }
    }
}
