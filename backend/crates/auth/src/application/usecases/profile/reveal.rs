use std::sync::Arc;
use std::time::Duration;

use shared_kernel::{Actor, Channel, SignedInUser, Storage, UseCaseError, clock};

use super::{find, signed_url};
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::ProfileRepository;
use crate::enterprise::entities::{PersonEvent, PersonEventKind};
use crate::enterprise::value_objects::{ProfileFile, RateLimit, SensitiveField};

const CARD_URL_LIFETIME: Duration = Duration::from_secs(2 * 60);

pub struct RevealProfileFieldRequest {
    pub field: SensitiveField,
}

pub struct RevealProfileFieldResponse {
    pub data: String,
}

pub struct RevealProfileFieldUseCase {
    profile_repository: Arc<dyn ProfileRepository>,
    storage: Arc<dyn Storage>,
    rate_limiter: Arc<RateLimiter>,
    reveals_per_user: RateLimit,
}

impl RevealProfileFieldUseCase {
    pub fn new(
        profile_repository: Arc<dyn ProfileRepository>,
        storage: Arc<dyn Storage>,
        rate_limiter: Arc<RateLimiter>,
        reveals_per_user: RateLimit,
    ) -> Self {
        Self {
            profile_repository,
            storage,
            rate_limiter,
            reveals_per_user,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        signed_in: &SignedInUser,
        request: RevealProfileFieldRequest,
    ) -> Result<RevealProfileFieldResponse, UseCaseError> {
        if actor.channel() != Channel::Web {
            return Err(UseCaseError::Forbidden);
        }
        let _ = self
            .rate_limiter
            .reserve(
                &[(self.reveals_per_user, &actor.user_id().to_string())],
                clock::now(),
            )
            .await?;
        let profile = find(&self.profile_repository, actor).await?;
        let bank = profile.bank_details();
        let value = match request.field {
            SensitiveField::Document => profile
                .identification()
                .document
                .as_ref()
                .map(|document| document.number().to_string()),
            SensitiveField::BankName => bank.bank_name.clone(),
            SensitiveField::BankBranch => bank.branch.clone(),
            SensitiveField::BankAccount => bank.account.clone(),
            SensitiveField::BankAccountType => bank
                .account_type
                .map(|account_type| account_type.as_str().to_string()),
            SensitiveField::PixKey => bank.pix_key.as_ref().map(|key| key.value().to_string()),
            SensitiveField::CreciCard => match profile.file(ProfileFile::CreciCard) {
                Some(card) => Some(signed_url(&self.storage, card, CARD_URL_LIFETIME).await?),
                None => None,
            },
        }
        .ok_or(UseCaseError::NotFound("profile field"))?;

        let event = PersonEvent::by(signed_in, PersonEventKind::ProfileRevealed, clock::now());
        self.profile_repository.record_reveal(&event).await?;

        Ok(RevealProfileFieldResponse { data: value })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{Fixture, fixture, stranger};
    use super::*;
    use crate::application::limits::AuthLimits;
    use crate::application::repositories::fakes::InMemoryRateLimitRepository;
    use crate::test_support::secrets;

    fn use_case(fixture: &Fixture) -> RevealProfileFieldUseCase {
        RevealProfileFieldUseCase::new(
            fixture.repository.clone(),
            fixture.storage.clone(),
            Arc::new(RateLimiter::new(
                Arc::new(InMemoryRateLimitRepository::default()),
                secrets(),
            )),
            AuthLimits::default().reveals_per_user,
        )
    }

    #[tokio::test]
    async fn a_person_reveals_at_most_thirty_values_per_hour() {
        let fixture = fixture();
        let use_case = use_case(&fixture);
        let reveal = async |actor: &Actor| {
            let field = SensitiveField::Document;
            use_case
                .handle(
                    actor,
                    &fixture.signed_in,
                    RevealProfileFieldRequest { field },
                )
                .await
                .map(|_| ())
                .map_err(|error| error.status().as_u16())
        };

        for _ in 0..30 {
            assert_eq!(reveal(&fixture.actor).await, Ok(()));
        }
        assert_eq!(reveal(&fixture.actor).await, Err(429));
        assert_eq!(fixture.events(), [PersonEventKind::ProfileRevealed; 30]);
        assert_eq!(reveal(&stranger()).await, Err(404));
    }

    #[tokio::test]
    async fn returns_the_value_and_records_that_it_was_revealed() {
        let fixture = fixture();
        let use_case = use_case(&fixture);

        let revealed = use_case
            .handle(
                &fixture.actor,
                &fixture.signed_in,
                RevealProfileFieldRequest {
                    field: SensitiveField::Document,
                },
            )
            .await
            .unwrap();

        assert_eq!(revealed.data, "52998224725");
        assert_eq!(fixture.events(), [PersonEventKind::ProfileRevealed]);
    }

    #[tokio::test]
    async fn nothing_is_revealed_when_the_event_cannot_be_written() {
        let mut fixture = fixture();
        Arc::get_mut(&mut fixture.repository)
            .unwrap()
            .fails_to_write = true;

        let error = use_case(&fixture)
            .handle(
                &fixture.actor,
                &fixture.signed_in,
                RevealProfileFieldRequest {
                    field: SensitiveField::Document,
                },
            )
            .await
            .err()
            .unwrap();

        assert_eq!(error.status().as_u16(), 500);
    }

    #[tokio::test]
    async fn only_the_web_channel_reveals_values() {
        let fixture = fixture();
        let actor = Actor::new(
            fixture.actor.user_id(),
            fixture.actor.workspace_id(),
            vec![],
            Channel::Mcp,
        );

        let error = use_case(&fixture)
            .handle(
                &actor,
                &fixture.signed_in,
                RevealProfileFieldRequest {
                    field: SensitiveField::Document,
                },
            )
            .await
            .err()
            .unwrap();

        assert_eq!(error.status().as_u16(), 403);
        assert!(fixture.events().is_empty());
    }

    #[tokio::test]
    async fn an_empty_field_or_another_person_is_404_without_an_event() {
        let fixture = fixture();
        let use_case = use_case(&fixture);
        for (actor, field) in [
            (fixture.actor.clone(), SensitiveField::PixKey),
            (fixture.actor.clone(), SensitiveField::CreciCard),
            (stranger(), SensitiveField::Document),
        ] {
            let error = use_case
                .handle(
                    &actor,
                    &fixture.signed_in,
                    RevealProfileFieldRequest { field },
                )
                .await
                .err()
                .unwrap();
            assert_eq!(error.status().as_u16(), 404);
        }
        assert!(fixture.events().is_empty());
    }
}
