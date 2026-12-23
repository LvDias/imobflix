use std::sync::Arc;

use shared_kernel::{PageMeta, PageRequest, SignedInUser, UseCaseError};

use crate::application::repositories::traits::{AcceptedRule, AgencyRuleRepository};

pub struct ListAcceptedRulesRequest {
    pub page: PageRequest,
}

pub struct ListAcceptedRulesResponse {
    pub data: Vec<AcceptedRule>,
    pub meta: PageMeta,
}

pub struct ListAcceptedRulesUseCase {
    pub rule_repository: Arc<dyn AgencyRuleRepository>,
}

impl ListAcceptedRulesUseCase {
    pub async fn handle(
        &self,
        user: SignedInUser,
        request: ListAcceptedRulesRequest,
    ) -> Result<ListAcceptedRulesResponse, UseCaseError> {
        let (data, total) = self
            .rule_repository
            .list_of_person(user.user_id, request.page)
            .await?;
        Ok(ListAcceptedRulesResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}
