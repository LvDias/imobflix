use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

use super::Verification;
use super::code_delivery::CodeDelivery;
use super::verification::{load_verification, pending_user};

pub struct GetSignUpRequest {
    pub user_id: Uuid,
}

pub struct GetSignUpResponse {
    pub data: Verification,
}

pub struct GetSignUpUseCase {
    delivery: Arc<CodeDelivery>,
}

impl GetSignUpUseCase {
    pub fn new(delivery: Arc<CodeDelivery>) -> Self {
        Self { delivery }
    }

    pub async fn handle(
        &self,
        request: GetSignUpRequest,
    ) -> Result<GetSignUpResponse, UseCaseError> {
        let users = self.delivery.user_repository.as_ref();
        pending_user(users, request.user_id).await?;
        Ok(GetSignUpResponse {
            data: load_verification(
                users,
                self.delivery.sign_up_repository.as_ref(),
                request.user_id,
                clock::now(),
                self.delivery.max_attempts(),
            )
            .await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::sign_up::scenario::{Scenario, request};

    #[tokio::test]
    async fn an_unknown_or_finished_sign_up_is_not_in_progress() {
        let scenario = Scenario::new();
        let user_id = scenario.register(request()).await.unwrap().user_id;
        let use_case = GetSignUpUseCase::new(scenario.delivery.clone());
        let get = async |user_id| use_case.handle(GetSignUpRequest { user_id }).await;

        assert!(!get(user_id).await.unwrap().data.is_completed);
        assert!(matches!(
            get(Uuid::now_v7()).await.err(),
            Some(UseCaseError::Unauthorized)
        ));

        for channel in ["email", "phone"] {
            let code = scenario.last_code(channel);
            scenario.confirm(user_id, channel, &code).await.unwrap();
        }
        assert!(matches!(
            get(user_id).await.err(),
            Some(UseCaseError::Unauthorized)
        ));
    }
}
