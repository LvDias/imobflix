use std::sync::Arc;

use shared_kernel::{
    Actor, AuditAction, AuditChanges, AuditEntry, SignedInUser, UseCaseError, clock,
};

use crate::application::repositories::traits::SignUpRepository;
use crate::enterprise::entities::MarketingConsent;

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
        actor: Option<&Actor>,
        request: UpdateMarketingConsentRequest,
    ) -> Result<UpdateMarketingConsentResponse, UseCaseError> {
        if request.granted {
            MarketingConsent::check_version(&request.version)?;
        }
        let audit = actor
            .map(|actor| {
                AuditEntry::new(
                    actor,
                    AuditAction::Updated,
                    "user",
                    user.user_id,
                    AuditChanges::new().value("marketing_consent", request.granted),
                )
                .into_event(actor.workspace_id())
            })
            .transpose()?;
        self.sign_up_repository
            .save_marketing_consent(user.user_id, request.granted, clock::now(), audit)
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
    use shared_kernel::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemorySignUpRepository;

    #[tokio::test]
    async fn consent_is_granted_and_revoked_and_only_real_changes_are_audited() {
        let repository = Arc::new(InMemorySignUpRepository::default());
        let use_case = UpdateMarketingConsentUseCase::new(repository.clone());
        let user = SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        };
        let actor = Actor::new(user.user_id, Uuid::now_v7(), vec![], Channel::Web);
        let update = async |actor: Option<&Actor>, granted| {
            use_case
                .handle(
                    &user,
                    actor,
                    UpdateMarketingConsentRequest {
                        granted,
                        version: if granted { "0.1" } else { "" }.into(),
                    },
                )
                .await
                .unwrap()
                .data
        };

        assert_eq!(update(None, true).await.unwrap().version, "0.1");
        assert!(repository.audits().is_empty());
        assert!(update(Some(&actor), false).await.is_none());
        assert!(update(Some(&actor), false).await.is_none());

        for version in ["", "0.0"] {
            let request = UpdateMarketingConsentRequest {
                granted: true,
                version: version.into(),
            };
            let refused = use_case.handle(&user, Some(&actor), request).await;
            let error = refused.err().unwrap();
            assert_eq!(
                error.body().error.field.as_deref(),
                Some("marketing_consent")
            );
        }
        let audits = repository.audits();
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].workspace_id, actor.workspace_id());
        assert_eq!(audits[0].payload["changes"]["marketing_consent"], false);
    }
}
