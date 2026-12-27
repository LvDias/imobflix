use std::sync::Arc;

use shared_kernel::{Actor, Channel, SignedInUser, UseCaseError, clock};

use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::ProfileRepository;
use crate::application::repositories::traits::creci_check_repository::{
    AskedFrom, CreciCheckRepository,
};
use crate::enterprise::entities::creci_check::{CreciCheck, CreciCheckEvent};
use crate::enterprise::value_objects::{ProfileStep, RateLimit};

pub struct AskCreciCheckRequest {
    /// What the screen shows: with another version, what would be compared is not what the person saw.
    pub from: AskedFrom,
}

pub struct AskCreciCheckUseCase {
    pub creci_check_repository: Arc<dyn CreciCheckRepository>,
    pub profile_repository: Arc<dyn ProfileRepository>,
    pub rate_limiter: Arc<RateLimiter>,
    pub requests_per_user: RateLimit,
}

impl AskCreciCheckUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        signed_in: &SignedInUser,
        request: AskCreciCheckRequest,
    ) -> Result<(), UseCaseError> {
        if actor.channel() != Channel::Web {
            return Err(UseCaseError::Forbidden);
        }
        let user_id = actor.user_id();
        let profile = self.profile_repository.find_by_user_id(user_id).await?;
        let profile = profile.ok_or(UseCaseError::NotFound("profile"))?;
        let now_saved = AskedFrom {
            identification: profile.version(ProfileStep::Identification),
            creci: profile.version(ProfileStep::Creci),
        };
        if request.from != now_saved {
            return Err(UseCaseError::Conflict("profile".into()));
        }
        let now = clock::now();
        let previous = self.creci_check_repository.find(user_id).await?;
        let previous = previous.map(|record| record.check);
        let check = CreciCheck::ask(previous, user_id, &profile, now)?;
        // Only the ones that would reach our team count.
        let reservation = self
            .rate_limiter
            .reserve(&[(self.requests_per_user, &user_id.to_string())], now)
            .await?;
        let event = CreciCheckEvent::asked(&check, signed_in.session_id, now);
        let asked = self
            .creci_check_repository
            .ask(&check, &event, request.from)
            .await;
        if asked.is_err() {
            self.rate_limiter.release(reservation).await?;
        }
        asked
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::in_memory_creci_check_repository::InMemoryCreciCheckRepository;
    use crate::application::repositories::fakes::{
        InMemoryProfileRepository, InMemoryRateLimitRepository,
    };
    use crate::enterprise::entities::Registration;
    use crate::test_support::secrets;

    #[tokio::test]
    async fn only_the_person_asks_from_what_is_saved_and_with_nothing_missing() {
        let signed_in = SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        };
        let registration = Registration {
            name: "Ana Inventada".into(),
            holder_document: None,
        };
        let checks = Arc::new(InMemoryCreciCheckRepository::default());
        let profiles = InMemoryProfileRepository::with_user(signed_in.user_id, registration);
        let use_case = AskCreciCheckUseCase {
            creci_check_repository: checks.clone(),
            profile_repository: Arc::new(profiles),
            rate_limiter: Arc::new(RateLimiter::new(
                Arc::new(InMemoryRateLimitRepository::default()),
                secrets(),
            )),
            requests_per_user: RateLimit::daily("creci_check_requests_per_user", 1),
        };
        // More than the limit: none of them reaches our team.
        for (channel, creci, status) in [
            (Channel::Assistant, 0, 403),
            (Channel::Web, 1, 409),
            (Channel::Web, 0, 422),
            (Channel::Web, 0, 422),
        ] {
            let actor = Actor::new(signed_in.user_id, Uuid::now_v7(), vec![], channel);
            let from = AskedFrom {
                identification: 0,
                creci,
            };
            let refused = use_case
                .handle(&actor, &signed_in, AskCreciCheckRequest { from })
                .await;
            assert_eq!(refused.unwrap_err().status().as_u16(), status);
        }
        assert!(checks.check.lock().unwrap().is_none());
    }
}
