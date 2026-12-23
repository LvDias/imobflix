use std::sync::Arc;

use shared_kernel::{SignedInUser, UseCaseError, clock};

use crate::application::repositories::traits::SignUpRepository;
use crate::enterprise::entities::{MarketingConsent, PersonEvent, PersonEventKind};

pub struct UpdateMarketingConsentRequest {
    pub granted: bool,
    pub version: String,
}

pub struct UpdateMarketingConsentResponse {
    pub data: Option<MarketingConsent>,
}

pub struct UpdateMarketingConsentUseCase {
    sign_up_repository: Arc<dyn SignUpRepository>,
}

impl UpdateMarketingConsentUseCase {
    pub fn new(sign_up_repository: Arc<dyn SignUpRepository>) -> Self {
        Self { sign_up_repository }
    }

    pub async fn handle(
        &self,
        user: &SignedInUser,
        request: UpdateMarketingConsentRequest,
    ) -> Result<UpdateMarketingConsentResponse, UseCaseError> {
        if request.granted {
            MarketingConsent::check_version(&request.version)?;
        }
        let kind = match request.granted {
            true => PersonEventKind::MarketingConsentGranted,
            false => PersonEventKind::MarketingConsentWithdrawn,
        };
        let now = clock::now();
        let event = PersonEvent::by(user, kind, now);
        self.sign_up_repository
            .save_marketing_consent(user.user_id, request.granted, now, &event)
            .await?;
        Ok(UpdateMarketingConsentResponse {
            data: self
                .sign_up_repository
                .find_marketing_consent(user.user_id)
                .await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemorySignUpRepository;

    #[tokio::test]
    async fn consent_is_granted_and_revoked_and_only_real_changes_enter_the_record() {
        let repository = Arc::new(InMemorySignUpRepository::default());
        let use_case = UpdateMarketingConsentUseCase::new(repository.clone());
        let user = SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        };
        let update = async |granted| {
            use_case
                .handle(
                    &user,
                    UpdateMarketingConsentRequest {
                        granted,
                        version: if granted { "0.1" } else { "" }.into(),
                    },
                )
                .await
                .unwrap()
                .data
        };

        assert_eq!(update(true).await.unwrap().version, "0.1");
        assert!(update(false).await.is_none());
        assert!(update(false).await.is_none());

        for version in ["", "0.0"] {
            let request = UpdateMarketingConsentRequest {
                granted: true,
                version: version.into(),
            };
            let refused = use_case.handle(&user, request).await;
            let error = refused.err().unwrap();
            assert_eq!(
                error.body().error.field.as_deref(),
                Some("marketing_consent")
            );
        }
        let kinds: Vec<PersonEventKind> =
            repository.events().iter().map(|event| event.kind).collect();
        assert_eq!(
            kinds,
            [
                PersonEventKind::MarketingConsentGranted,
                PersonEventKind::MarketingConsentWithdrawn
            ]
        );
    }
}
