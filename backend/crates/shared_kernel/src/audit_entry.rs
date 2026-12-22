use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::outbox::AUDIT_RECORDED;
use crate::{Actor, AuditChanges, Channel, OutboxEvent, UseCaseError};

pub const FINANCE_ENTITY_PREFIX: &str = "finance.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditAction {
    Created,
    Updated,
    Deleted,
    Revealed,
}

impl AuditAction {
    pub const ALL: [Self; 4] = [Self::Created, Self::Updated, Self::Deleted, Self::Revealed];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Deleted => "deleted",
            Self::Revealed => "revealed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuditEntry {
    pub actor_id: Uuid,
    pub channel: Channel,
    pub action: String,
    pub entity: String,
    pub entity_id: Uuid,
    changes: Value,
}

impl AuditEntry {
    pub fn new(
        actor: &Actor,
        action: AuditAction,
        entity: &str,
        entity_id: Uuid,
        changes: AuditChanges,
    ) -> Self {
        Self {
            actor_id: actor.user_id(),
            channel: actor.channel(),
            action: action.as_str().to_string(),
            entity: entity.to_string(),
            entity_id,
            changes: changes.into(),
        }
    }

    pub fn changes(&self) -> &Value {
        &self.changes
    }

    pub fn into_event(self, workspace_id: Uuid) -> Result<OutboxEvent, UseCaseError> {
        let payload = serde_json::to_value(self)
            .map_err(|error| UseCaseError::Internal(error.to_string()))?;
        Ok(OutboxEvent::new(workspace_id, AUDIT_RECORDED, payload))
    }

    pub fn from_event(event: &OutboxEvent) -> Result<Self, UseCaseError> {
        serde_json::from_value(event.payload.clone()).map_err(|error| {
            UseCaseError::Internal(format!(
                "invalid {AUDIT_RECORDED} payload: {:?}",
                error.classify()
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_action_vocabulary_is_the_one_the_audit_screen_translates() {
        assert_eq!(
            AuditAction::ALL.map(AuditAction::as_str),
            ["created", "updated", "deleted", "revealed"]
        );
    }

    #[test]
    fn round_trips_through_an_outbox_event() {
        let workspace_id = Uuid::now_v7();
        let actor = Actor::new(Uuid::now_v7(), workspace_id, vec![], Channel::Mcp);
        let entry = AuditEntry::new(
            &actor,
            AuditAction::Updated,
            "property",
            Uuid::now_v7(),
            AuditChanges::new().value("title", vec!["A", "B"]),
        );
        let event = entry.clone().into_event(workspace_id).unwrap();
        assert_eq!(event.event_type, AUDIT_RECORDED);
        assert_eq!(event.workspace_id, workspace_id);
        assert_eq!(event.payload["channel"], "mcp");
        assert_eq!(AuditEntry::from_event(&event).unwrap(), entry);
    }
}
