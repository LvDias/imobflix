use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::{UsageMetric, UsagePeriod};

#[derive(Debug, Clone, PartialEq)]
pub struct UsageRecordData {
    pub event_id: Uuid,
    pub workspace_id: Uuid,
    pub metric: UsageMetric,
    pub occurred_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UsageRecord {
    id: Uuid,
    data: UsageRecordData,
}

impl UsageRecord {
    pub fn new(data: UsageRecordData) -> Self {
        Self {
            id: Uuid::now_v7(),
            data: UsageRecordData {
                occurred_at: data.occurred_at.truncate_to_microsecond(),
                ..data
            },
        }
    }

    pub fn restore(id: Uuid, data: UsageRecordData) -> Self {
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

    pub fn metric(&self) -> UsageMetric {
        self.data.metric
    }

    pub fn occurred_at(&self) -> OffsetDateTime {
        self.data.occurred_at
    }

    pub fn period(&self) -> UsagePeriod {
        UsagePeriod::containing(self.data.occurred_at)
    }
}
