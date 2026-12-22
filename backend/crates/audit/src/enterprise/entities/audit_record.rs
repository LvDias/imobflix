use serde_json::Value;
use shared_kernel::{Channel, FINANCE_ENTITY_PREFIX, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub struct AuditRecordData {
    pub event_id: Uuid,
    pub workspace_id: Uuid,
    pub actor_id: Uuid,
    pub channel: Channel,
    pub action: String,
    pub entity: String,
    pub entity_id: Uuid,
    pub changes: Value,
    pub occurred_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuditRecord {
    id: Uuid,
    data: AuditRecordData,
}

impl AuditRecord {
    pub fn new(data: AuditRecordData) -> Result<Self, UseCaseError> {
        if data.action.trim().is_empty() {
            return Err(UseCaseError::validation("action", "Informe a ação."));
        }
        if data.entity.trim().is_empty() {
            return Err(UseCaseError::validation("entity", "Informe a entidade."));
        }
        Ok(Self {
            id: Uuid::now_v7(),
            data: AuditRecordData {
                occurred_at: data.occurred_at.truncate_to_microsecond(),
                ..data
            },
        })
    }

    pub fn restore(id: Uuid, data: AuditRecordData) -> Self {
        Self { id, data }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn event_id(&self) -> Uuid {
        self.data.event_id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.data.workspace_id
    }

    pub fn actor_id(&self) -> Uuid {
        self.data.actor_id
    }

    pub fn channel(&self) -> Channel {
        self.data.channel
    }

    pub fn action(&self) -> &str {
        &self.data.action
    }

    pub fn entity(&self) -> &str {
        &self.data.entity
    }

    pub fn is_finance(&self) -> bool {
        self.data.entity.starts_with(FINANCE_ENTITY_PREFIX)
    }

    pub fn entity_id(&self) -> Uuid {
        self.data.entity_id
    }

    pub fn changes(&self) -> &Value {
        &self.data.changes
    }

    pub fn occurred_at(&self) -> OffsetDateTime {
        self.data.occurred_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared_kernel::clock;

    fn data(action: &str, entity: &str) -> AuditRecordData {
        AuditRecordData {
            event_id: Uuid::now_v7(),
            workspace_id: Uuid::now_v7(),
            actor_id: Uuid::now_v7(),
            channel: Channel::Web,
            action: action.into(),
            entity: entity.into(),
            entity_id: Uuid::now_v7(),
            changes: Value::Null,
            occurred_at: clock::now(),
        }
    }

    #[test]
    fn new_requires_action_and_entity() {
        assert!(AuditRecord::new(data("created", "property")).is_ok());
        let error = AuditRecord::new(data(" ", "property")).unwrap_err();
        assert_eq!(error.body().error.field.as_deref(), Some("action"));
        let error = AuditRecord::new(data("created", "")).unwrap_err();
        assert_eq!(error.body().error.field.as_deref(), Some("entity"));
    }

    #[test]
    fn new_drops_sub_microsecond_digits_of_occurred_at() {
        let at = |nanos| OffsetDateTime::from_unix_timestamp_nanos(nanos).unwrap();
        let record = AuditRecord::new(AuditRecordData {
            occurred_at: at(1_798_000_000_844_756_354),
            ..data("created", "property")
        })
        .unwrap();
        assert_eq!(record.occurred_at(), at(1_798_000_000_844_756_000));
    }

    #[test]
    fn restore_keeps_the_stored_id() {
        let id = Uuid::now_v7();
        assert_eq!(
            AuditRecord::restore(id, data("created", "property")).id(),
            id
        );
    }
}
