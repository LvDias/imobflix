use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::SubscriptionStatus;

#[derive(Debug, Clone, PartialEq)]
pub struct Subscription {
    id: Uuid,
    workspace_id: Uuid,
    plan_id: Uuid,
    status: SubscriptionStatus,
    started_at: OffsetDateTime,
}

impl Subscription {
    pub fn new(workspace_id: Uuid, plan_id: Uuid, started_at: OffsetDateTime) -> Self {
        Self {
            id: Uuid::now_v7(),
            workspace_id,
            plan_id,
            status: SubscriptionStatus::Active,
            started_at: started_at.truncate_to_microsecond(),
        }
    }

    pub fn restore(
        id: Uuid,
        workspace_id: Uuid,
        plan_id: Uuid,
        status: SubscriptionStatus,
        started_at: OffsetDateTime,
    ) -> Self {
        Self {
            id,
            workspace_id,
            plan_id,
            status,
            started_at,
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn plan_id(&self) -> Uuid {
        self.plan_id
    }

    pub fn status(&self) -> SubscriptionStatus {
        self.status
    }

    pub fn started_at(&self) -> OffsetDateTime {
        self.started_at
    }
}
