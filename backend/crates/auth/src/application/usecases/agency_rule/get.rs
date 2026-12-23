use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::{AgencyRule, agency_member};
use crate::application::repositories::traits::{
    AgencyRuleRepository, MembershipRepository, WorkspaceRepository,
};

#[derive(Debug)]
pub struct GetAgencyRuleResponse {
    pub data: AgencyRule,
}

pub struct GetAgencyRuleUseCase {
    pub rule_repository: Arc<dyn AgencyRuleRepository>,
    pub membership_repository: Arc<dyn MembershipRepository>,
    pub workspace_repository: Arc<dyn WorkspaceRepository>,
}

impl GetAgencyRuleUseCase {
    pub async fn handle(&self, actor: &Actor) -> Result<GetAgencyRuleResponse, UseCaseError> {
        let member = agency_member(actor, self.membership_repository.as_ref()).await?;
        let workspace = self
            .workspace_repository
            .find_by_id(member.workspace_id())
            .await?
            .ok_or(UseCaseError::NotFound("workspace"))?;
        let latest = self
            .rule_repository
            .find_latest(member.workspace_id(), member.id())
            .await?;
        Ok(GetAgencyRuleResponse {
            data: AgencyRule {
                hold_days: workspace.hold_days(),
                latest,
            },
        })
    }
}
