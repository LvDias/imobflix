use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::platform_case_repository::{
    PersonCheck, PlatformCaseRepository,
};
use crate::enterprise::entities::creci_check::comparable_number;
use crate::enterprise::value_objects::{RateLimit, profile_text};

const MAX_NUMBER: usize = 20;
const INVALID_NUMBER: &str = "Número do CRECI inválido. Digite o número inteiro.";

pub struct SearchCreciChecksRequest {
    pub state: String,
    pub number: String,
}

pub struct SearchCreciChecksUseCase {
    pub repository: Arc<dyn PlatformCaseRepository>,
    pub rate_limiter: Arc<RateLimiter>,
    pub searches_per_team_user: RateLimit,
}

impl SearchCreciChecksUseCase {
    pub async fn handle(
        &self,
        team: &SignedInUser,
        request: SearchCreciChecksRequest,
    ) -> Result<Vec<PersonCheck>, UseCaseError> {
        let state = profile_text::state(Some(request.state))?
            .ok_or_else(|| UseCaseError::validation("state", "Escolha um estado da lista."))?;
        let number =
            profile_text::code("number", Some(request.number), MAX_NUMBER, INVALID_NUMBER)?
                .ok_or_else(|| UseCaseError::validation("number", INVALID_NUMBER))?;
        // Only zeros is no number, and would find everybody who wrote one like it.
        let number = comparable_number(&number);
        if number.is_empty() {
            return Err(UseCaseError::validation("number", INVALID_NUMBER));
        }
        let _ = self
            .rate_limiter
            .reserve(
                &[(self.searches_per_team_user, &team.user_id.to_string())],
                clock::now(),
            )
            .await?;
        self.repository.search(&state, &number, team).await
    }
}
