pub mod get;
pub mod list;
pub mod register;

#[cfg(test)]
pub(crate) mod test_support {
    use shared_kernel::{Actor, Channel};
    use time::OffsetDateTime;
    use uuid::Uuid;

    use crate::enterprise::entities::AuditRecordData;

    pub fn reader(workspace_id: Uuid) -> Actor {
        Actor::new(
            Uuid::now_v7(),
            workspace_id,
            vec!["audit:read".into()],
            Channel::Web,
        )
    }

    pub fn finance_reader(workspace_id: Uuid) -> Actor {
        Actor::new(
            Uuid::now_v7(),
            workspace_id,
            vec!["audit:read".into(), "finance:manage".into()],
            Channel::Web,
        )
    }

    pub fn nobody(workspace_id: Uuid) -> Actor {
        Actor::new(Uuid::now_v7(), workspace_id, vec![], Channel::Web)
    }

    pub fn data(workspace_id: Uuid, entity: &str, occurred_at: OffsetDateTime) -> AuditRecordData {
        AuditRecordData {
            event_id: Uuid::now_v7(),
            workspace_id,
            actor_id: Uuid::now_v7(),
            channel: Channel::Web,
            action: "updated".into(),
            entity: entity.into(),
            entity_id: Uuid::now_v7(),
            changes: serde_json::json!({ "title": ["Casa", "Casa térrea"] }),
            occurred_at,
        }
    }
}
