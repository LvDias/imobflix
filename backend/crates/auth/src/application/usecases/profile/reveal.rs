use std::sync::Arc;
use std::time::Duration;

use shared_kernel::{Actor, AuditChanges, Channel, Storage, UseCaseError};

use super::{audit, find, signed_url};
use crate::application::repositories::traits::ProfileRepository;
use crate::enterprise::value_objects::{ProfileFile, SensitiveField};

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
}

impl RevealProfileFieldUseCase {
    pub fn new(profile_repository: Arc<dyn ProfileRepository>, storage: Arc<dyn Storage>) -> Self {
        Self {
            profile_repository,
            storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RevealProfileFieldRequest,
    ) -> Result<RevealProfileFieldResponse, UseCaseError> {
        if actor.channel() != Channel::Web {
            return Err(UseCaseError::Forbidden);
        }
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

        let changes = AuditChanges::new().value("field", request.field.as_str());
        self.profile_repository
            .record_reveal(audit(actor, "reveal", changes)?)
            .await?;

        Ok(RevealProfileFieldResponse { data: value })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{fixture, stranger};
    use super::*;

    #[tokio::test]
    async fn returns_the_value_and_audits_only_the_name_of_the_field() {
        let fixture = fixture();
        let use_case =
            RevealProfileFieldUseCase::new(fixture.repository.clone(), fixture.storage.clone());

        let revealed = use_case
            .handle(
                &fixture.actor,
                RevealProfileFieldRequest {
                    field: SensitiveField::Document,
                },
            )
            .await
            .unwrap();

        assert_eq!(revealed.data, "52998224725");
        let audit = fixture.last_audit();
        assert_eq!(audit["action"], "reveal");
        assert_eq!(audit["changes"], serde_json::json!({ "field": "document" }));
    }

    #[tokio::test]
    async fn nothing_is_revealed_when_the_audit_cannot_be_written() {
        let mut fixture = fixture();
        Arc::get_mut(&mut fixture.repository)
            .unwrap()
            .fails_to_write = true;

        let error =
            RevealProfileFieldUseCase::new(fixture.repository.clone(), fixture.storage.clone())
                .handle(
                    &fixture.actor,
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

        let error =
            RevealProfileFieldUseCase::new(fixture.repository.clone(), fixture.storage.clone())
                .handle(
                    &actor,
                    RevealProfileFieldRequest {
                        field: SensitiveField::Document,
                    },
                )
                .await
                .err()
                .unwrap();

        assert_eq!(error.status().as_u16(), 403);
        assert_eq!(fixture.audit_count(), 0);
    }

    #[tokio::test]
    async fn an_empty_field_or_another_person_is_404_without_audit() {
        let fixture = fixture();
        let use_case =
            RevealProfileFieldUseCase::new(fixture.repository.clone(), fixture.storage.clone());
        for (actor, field) in [
            (fixture.actor.clone(), SensitiveField::PixKey),
            (fixture.actor.clone(), SensitiveField::CreciCard),
            (stranger(), SensitiveField::Document),
        ] {
            let error = use_case
                .handle(&actor, RevealProfileFieldRequest { field })
                .await
                .err()
                .unwrap();
            assert_eq!(error.status().as_u16(), 404);
        }
        assert_eq!(fixture.audit_count(), 0);
    }
}
