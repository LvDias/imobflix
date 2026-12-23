use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::RuleAcceptance;
use crate::enterprise::value_objects::HoldDays;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleRecording {
    Recorded,
    RuleChanged,
    AcceptedMeanwhile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedRule {
    pub workspace_name: String,
    pub acceptance: RuleAcceptance,
}

#[async_trait]
pub trait AgencyRuleRepository: Send + Sync {
    async fn update_hold_days(
        &self,
        workspace_id: Uuid,
        before: Option<HoldDays>,
        after: HoldDays,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError>;

    async fn find_latest(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
    ) -> Result<Option<RuleAcceptance>, UseCaseError>;

    async fn record(
        &self,
        acceptance: &RuleAcceptance,
        previous: Option<Uuid>,
        event: &OutboxEvent,
    ) -> Result<RuleRecording, UseCaseError>;

    async fn list_of_person(
        &self,
        user_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<AcceptedRule>, u64), UseCaseError>;
}
