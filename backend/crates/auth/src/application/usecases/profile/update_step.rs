use std::sync::Arc;

use shared_kernel::{Actor, SignedInUser, Storage, UseCaseError, clock};

use super::{ProfileView, find, view};
use crate::application::repositories::traits::ProfileRepository;
use crate::enterprise::entities::{
    BankDetails, Contact, Creci, Identification, PersonEvent, PersonEventKind, Presentation,
    Profile, ServiceArea, StepData,
};
use crate::enterprise::value_objects::{AccountType, Document, PixKey};

pub type SensitiveChange<T> = Option<Option<T>>;

pub enum StepChange {
    Identification {
        full_name: Option<String>,
        professional_name: Option<String>,
        document: SensitiveChange<Document>,
    },
    Creci(Creci),
    Contact(Contact),
    ServiceArea(ServiceArea),
    Presentation(Presentation),
    BankDetails {
        bank_name: SensitiveChange<String>,
        branch: SensitiveChange<String>,
        account: SensitiveChange<String>,
        account_type: SensitiveChange<AccountType>,
        pix_key: SensitiveChange<PixKey>,
    },
}

impl StepChange {
    fn apply_to(self, profile: &Profile) -> Result<StepData, UseCaseError> {
        match self {
            StepChange::Identification {
                full_name,
                professional_name,
                document,
            } => StepData::Identification(Identification {
                full_name,
                professional_name,
                document: document.unwrap_or_else(|| profile.identification().document.clone()),
            }),
            StepChange::Creci(data) => StepData::Creci(data),
            StepChange::Contact(data) => StepData::Contact(data),
            StepChange::ServiceArea(data) => StepData::ServiceArea(data),
            StepChange::Presentation(data) => StepData::Presentation(data),
            StepChange::BankDetails {
                bank_name,
                branch,
                account,
                account_type,
                pix_key,
            } => {
                let current = profile.bank_details().clone();
                StepData::BankDetails(BankDetails {
                    bank_name: bank_name.unwrap_or(current.bank_name),
                    branch: branch.unwrap_or(current.branch),
                    account: account.unwrap_or(current.account),
                    account_type: account_type.unwrap_or(current.account_type),
                    pix_key: pix_key.unwrap_or(current.pix_key),
                })
            }
        }
        .validated()
    }
}

pub struct UpdateProfileStepRequest {
    pub version: i32,
    pub change: StepChange,
}

pub struct UpdateProfileStepResponse {
    pub data: ProfileView,
}

pub struct UpdateProfileStepUseCase {
    profile_repository: Arc<dyn ProfileRepository>,
    storage: Arc<dyn Storage>,
}

impl UpdateProfileStepUseCase {
    pub fn new(profile_repository: Arc<dyn ProfileRepository>, storage: Arc<dyn Storage>) -> Self {
        Self {
            profile_repository,
            storage,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        signed_in: &SignedInUser,
        request: UpdateProfileStepRequest,
    ) -> Result<UpdateProfileStepResponse, UseCaseError> {
        actor.require_change()?;
        let profile = find(&self.profile_repository, actor).await?;
        let data = request.change.apply_to(&profile)?;
        let step = data.step();
        if profile.version(step) != request.version {
            return Err(UseCaseError::Conflict("profile".into()));
        }

        let kind = match data {
            StepData::BankDetails(_) => PersonEventKind::BankDetailsChanged,
            _ => PersonEventKind::ProfileChanged,
        };
        let event = (profile.step_data(step) != data)
            .then(|| PersonEvent::by(signed_in, kind, clock::now()));
        self.profile_repository
            .save_step(actor.user_id(), &data, request.version, event.as_ref())
            .await?;

        let data = view(&self.profile_repository, &self.storage, actor).await?;
        Ok(UpdateProfileStepResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{Fixture, fixture, stranger};
    use super::*;
    use crate::enterprise::value_objects::ProfileStep;

    fn text(value: &str) -> Option<String> {
        Some(value.into())
    }

    async fn save(
        fixture: &Fixture,
        version: i32,
        change: StepChange,
    ) -> Result<Profile, UseCaseError> {
        UpdateProfileStepUseCase::new(fixture.repository.clone(), fixture.storage.clone())
            .handle(
                &fixture.actor,
                &fixture.signed_in,
                UpdateProfileStepRequest { version, change },
            )
            .await
            .map(|response| response.data.profile)
    }

    fn identification(document: SensitiveChange<Document>) -> StepChange {
        StepChange::Identification {
            full_name: text("Ana Inventada"),
            professional_name: text(" Ana "),
            document,
        }
    }

    fn bank(account: SensitiveChange<String>, pix_key: SensitiveChange<PixKey>) -> StepChange {
        StepChange::BankDetails {
            bank_name: None,
            branch: None,
            account,
            account_type: None,
            pix_key,
        }
    }

    #[tokio::test]
    async fn an_untouched_document_is_kept_and_null_clears_it() {
        let fixture = fixture();

        let saved = save(&fixture, 0, identification(None)).await.unwrap();
        assert_eq!(saved.identification().professional_name, text("Ana"));
        assert!(saved.identification().document.is_some());
        assert_eq!(saved.version(ProfileStep::Identification), 1);

        let saved = save(&fixture, 1, identification(Some(None))).await.unwrap();
        assert!(saved.identification().document.is_none());
        assert_eq!(fixture.events(), [PersonEventKind::ProfileChanged; 2]);
    }

    #[tokio::test]
    async fn bank_data_is_kept_and_cleared_and_saving_the_same_leaves_no_event() {
        let fixture = fixture();
        let pix = PixKey::parse("email", "ana@example.com").unwrap();
        save(&fixture, 0, bank(Some(text("12345678-9")), Some(Some(pix))))
            .await
            .unwrap();

        let kept = save(&fixture, 1, bank(None, None)).await.unwrap();
        assert_eq!(kept.bank_details().account, text("12345678-9"));
        assert!(kept.bank_details().pix_key.is_some());
        assert_eq!(fixture.events(), [PersonEventKind::BankDetailsChanged]);

        let cleared = save(&fixture, 2, bank(Some(text("")), Some(None)))
            .await
            .unwrap();
        assert!(cleared.bank_details().account.is_none());
        assert!(cleared.bank_details().pix_key.is_none());
    }

    #[tokio::test]
    async fn a_stale_version_returns_409_and_overwrites_nothing() {
        let fixture = fixture();
        let area = |city: &str| {
            StepChange::ServiceArea(ServiceArea {
                cities: vec![city.into()],
                ..ServiceArea::default()
            })
        };
        save(&fixture, 0, area("Goiânia")).await.unwrap();

        let error = save(&fixture, 0, area("Trindade")).await.err().unwrap();

        assert_eq!(error.status().as_u16(), 409);
        assert_eq!(fixture.profile().await.service_area().cities, ["Goiânia"]);
        assert_eq!(fixture.events(), [PersonEventKind::ProfileChanged]);
        assert!(save(&fixture, 0, identification(None)).await.is_ok());
    }

    #[tokio::test]
    async fn an_invalid_field_returns_422_and_saves_nothing() {
        let fixture = fixture();
        let creci = StepChange::Creci(Creci {
            state: text("XX"),
            ..Creci::default()
        });

        let error = save(&fixture, 0, creci).await.err().unwrap();

        assert_eq!(error.status().as_u16(), 422);
        assert_eq!(error.body().error.field.as_deref(), Some("state"));
        assert_eq!(fixture.profile().await.version(ProfileStep::Creci), 0);
    }

    #[tokio::test]
    async fn another_person_cannot_change_the_profile() {
        let fixture = fixture();
        let error =
            UpdateProfileStepUseCase::new(fixture.repository.clone(), fixture.storage.clone())
                .handle(
                    &stranger(),
                    &fixture.signed_in,
                    UpdateProfileStepRequest {
                        version: 0,
                        change: identification(None),
                    },
                )
                .await
                .err()
                .unwrap();
        assert_eq!(error.status().as_u16(), 404);
    }
}
