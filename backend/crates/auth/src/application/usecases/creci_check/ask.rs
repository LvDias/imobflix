use std::sync::Arc;

use shared_kernel::{Actor, Channel, SignedInUser, UseCaseError, clock};

use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::creci_check_repository::{
    AskedFrom, CreciCheckRecord, CreciCheckRepository, LAST_EVENTS,
};
use crate::application::usecases::creci_check::get::CreciCheckView;
use crate::enterprise::entities::Profile;
use crate::enterprise::entities::creci_check::{CONSENT_VERSION, CreciCheck, CreciCheckEvent};
use crate::enterprise::value_objects::{ProfileStep, RateLimit};

pub struct AskCreciCheckRequest<'a> {
    /// The one that goes in the same answer.
    pub profile: &'a Profile,
    /// What the screen shows: with another version, what would be compared is not what the person saw.
    pub from: AskedFrom,
    /// Of the text that the person read: a page open since before a deploy may show an old one.
    pub consent_version: i32,
}

pub struct AskCreciCheckUseCase {
    pub creci_check_repository: Arc<dyn CreciCheckRepository>,
    pub rate_limiter: Arc<RateLimiter>,
    pub requests_per_user: RateLimit,
}

impl AskCreciCheckUseCase {
    /// Nothing is read after the request is stored: an error there would make the person ask again.
    pub async fn handle(
        &self,
        actor: &Actor,
        signed_in: &SignedInUser,
        request: AskCreciCheckRequest<'_>,
    ) -> Result<CreciCheckView, UseCaseError> {
        if actor.channel() != Channel::Web {
            return Err(UseCaseError::Forbidden);
        }
        if request.consent_version != CONSENT_VERSION {
            return Err(UseCaseError::Refused(
                "O texto deste pedido mudou. Atualize a página e leia de novo antes de pedir."
                    .into(),
            ));
        }
        let user_id = actor.user_id();
        let profile = request.profile;
        let now_saved = AskedFrom {
            identification: profile.version(ProfileStep::Identification),
            creci: profile.version(ProfileStep::Creci),
        };
        if request.from != now_saved {
            return Err(UseCaseError::Conflict("profile".into()));
        }
        let now = clock::now();
        let previous = self.creci_check_repository.find(user_id).await?;
        let (previous, mut events) = previous
            .map_or((None, Vec::new()), |CreciCheckRecord { check, events }| {
                (Some(check), events)
            });
        let check = CreciCheck::ask(previous, user_id, profile, now)?;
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
        if let Err(refused) = asked {
            if let Err(error) = self.rate_limiter.release(reservation).await {
                tracing::error!(%error, "a request that was not stored still counts today");
            }
            return Err(refused);
        }
        events.insert(0, event);
        events.truncate(LAST_EVENTS.into());
        let record = CreciCheckRecord { check, events };
        Ok(CreciCheckView::new(profile, Some(record)))
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryRateLimitRepository;
    use crate::application::repositories::fakes::in_memory_creci_check_repository::InMemoryCreciCheckRepository;
    use crate::enterprise::entities::{ProfileData, Registration};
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
        let profile = Profile::restore(registration, ProfileData::default());
        let use_case = AskCreciCheckUseCase {
            creci_check_repository: checks.clone(),
            rate_limiter: Arc::new(RateLimiter::new(
                Arc::new(InMemoryRateLimitRepository::default()),
                secrets(),
            )),
            requests_per_user: RateLimit::daily("creci_check_requests_per_user", 1),
        };
        // More than the limit: none of them reaches our team.
        for (channel, consent_version, creci, status) in [
            (Channel::Assistant, 1, 0, 403),
            (Channel::Web, 0, 0, 409),
            (Channel::Web, 2, 0, 409),
            (Channel::Web, 1, 1, 409),
            (Channel::Web, 1, 0, 422),
            (Channel::Web, 1, 0, 422),
        ] {
            let actor = Actor::new(signed_in.user_id, Uuid::now_v7(), vec![], channel);
            let from = AskedFrom {
                identification: 0,
                creci,
            };
            let request = AskCreciCheckRequest {
                profile: &profile,
                from,
                consent_version,
            };
            let refused = use_case.handle(&actor, &signed_in, request).await;
            assert_eq!(refused.err().unwrap().status().as_u16(), status);
        }
        assert!(checks.check.lock().unwrap().is_none());
    }
}
