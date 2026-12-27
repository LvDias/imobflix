use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};
use uuid::Uuid;

use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::platform_case_repository::{
    CaseFile, PlatformCaseRepository,
};
use crate::enterprise::value_objects::RateLimit;

pub struct GetCreciCheckUseCase {
    pub repository: Arc<dyn PlatformCaseRepository>,
    pub rate_limiter: Arc<RateLimiter>,
    pub cases_per_team_user: RateLimit,
}

impl GetCreciCheckUseCase {
    /// Also a person who is not there counts: the limit is what stops somebody from trying ids.
    pub async fn handle(
        &self,
        team: &SignedInUser,
        user_id: Uuid,
    ) -> Result<CaseFile, UseCaseError> {
        let _ = self
            .rate_limiter
            .reserve(
                &[(self.cases_per_team_user, &team.user_id.to_string())],
                clock::now(),
            )
            .await?;
        self.repository.find(user_id, team.user_id).await
    }
}
