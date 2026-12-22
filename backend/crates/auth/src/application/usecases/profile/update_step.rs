use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, Storage, UseCaseError};

use super::{ProfileView, audit, find, view};
use crate::application::repositories::traits::ProfileRepository;
use crate::enterprise::entities::{
    BankDetails, Contact, Creci, Identification, Presentation, Profile, ServiceArea, StepData,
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
        request: UpdateProfileStepRequest,
    ) -> Result<UpdateProfileStepResponse, UseCaseError> {
        let profile = find(&self.profile_repository, actor).await?;
        let data = request.change.apply_to(&profile)?;
        let step = data.step();
        if profile.version(step) != request.version {
            return Err(UseCaseError::Conflict("profile".into()));
        }

        let changes = changes(&profile.step_data(step), &data);
        let event = if changes == AuditChanges::new() {
            None
        } else {
            Some(audit(actor, AuditAction::Updated, changes)?)
        };
        self.profile_repository
            .save_step(actor.user_id(), &data, request.version, event)
            .await?;

        let data = view(&self.profile_repository, &self.storage, actor).await?;
        Ok(UpdateProfileStepResponse { data })
    }
}

struct Diff(AuditChanges);

impl Diff {
    fn public<T: PartialEq + Clone + Into<serde_json::Value>>(
        self,
        field: &str,
        old: &T,
        new: &T,
    ) -> Self {
        if old == new {
            return self;
        }
        let values: Vec<serde_json::Value> = vec![old.clone().into(), new.clone().into()];
        Self(self.0.value(field, values))
    }

    fn masked(self, field: &str, old: Option<&str>, new: Option<&str>) -> Self {
        match new {
            _ if old == new => self,
            Some(new) => Self(self.0.masked(field, new)),
            None => Self(self.0.value(field, None::<String>)),
        }
    }

    fn private<T: PartialEq>(self, field: &str, old: &T, new: &T) -> Self {
        if old == new {
            return self;
        }
        Self(self.0.changed(field))
    }
}

fn changes(old: &StepData, new: &StepData) -> AuditChanges {
    let diff = Diff(AuditChanges::new());
    match (old, new) {
        (StepData::Identification(old), StepData::Identification(new)) => diff
            .private("full_name", &old.full_name, &new.full_name)
            .public(
                "professional_name",
                &old.professional_name,
                &new.professional_name,
            )
            .masked(
                "document",
                old.document.as_ref().map(Document::number),
                new.document.as_ref().map(Document::number),
            ),
        (StepData::Creci(old), StepData::Creci(new)) => {
            let creci_type = |creci: &Creci| creci.creci_type.map(|value| value.as_str());
            let status = |creci: &Creci| creci.status.map(|value| value.as_str());
            diff.public("creci_number", &old.number, &new.number)
                .public("creci_state", &old.state, &new.state)
                .public("creci_type", &creci_type(old), &creci_type(new))
                .public("creci_status", &status(old), &status(new))
                .private("agency", &old.agency, &new.agency)
                .private("position", &old.position, &new.position)
        }
        (StepData::Contact(old), StepData::Contact(new)) => diff
            .private("zip_code", &old.zip_code, &new.zip_code)
            .private("street", &old.street, &new.street)
            .private("number", &old.number, &new.number)
            .private("complement", &old.complement, &new.complement)
            .private("district", &old.district, &new.district)
            .private("city", &old.city, &new.city)
            .private("state", &old.state, &new.state)
            .private("phones", &old.phones, &new.phones)
            .private("website", &old.website, &new.website)
            .private("social_links", &old.social_links, &new.social_links),
        (StepData::ServiceArea(old), StepData::ServiceArea(new)) => diff
            .public("cities", &old.cities, &new.cities)
            .public("neighborhoods", &old.neighborhoods, &new.neighborhoods)
            .public("specialties", &old.specialties, &new.specialties),
        (StepData::Presentation(old), StepData::Presentation(new)) => diff
            .public("presentation", &old.presentation, &new.presentation)
            .public("languages", &old.languages, &new.languages)
            .private("experience", &old.experience, &new.experience),
        (StepData::BankDetails(old), StepData::BankDetails(new)) => {
            let account_type = |bank: &BankDetails| bank.account_type.map(AccountType::as_str);
            let pix_key =
                |bank: &BankDetails| bank.pix_key.as_ref().map(|key| key.value().to_string());
            diff.masked(
                "bank_name",
                old.bank_name.as_deref(),
                new.bank_name.as_deref(),
            )
            .masked("bank_branch", old.branch.as_deref(), new.branch.as_deref())
            .masked(
                "bank_account",
                old.account.as_deref(),
                new.account.as_deref(),
            )
            .private("bank_account_type", &account_type(old), &account_type(new))
            .masked("pix_key", pix_key(old).as_deref(), pix_key(new).as_deref())
        }
        _ => diff,
    }
    .0
}

#[cfg(test)]
mod tests {
    use serde_json::json;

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
            .handle(&fixture.actor, UpdateProfileStepRequest { version, change })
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
        assert_eq!(
            fixture.last_audit()["changes"],
            json!({ "professional_name": [null, "Ana"] })
        );

        let saved = save(&fixture, 1, identification(Some(None))).await.unwrap();
        assert!(saved.identification().document.is_none());
        assert_eq!(fixture.last_audit()["changes"], json!({ "document": null }));
    }

    #[tokio::test]
    async fn bank_data_and_the_pix_key_are_kept_masked_in_the_audit_and_cleared() {
        let fixture = fixture();
        let pix = PixKey::parse("email", "ana@example.com").unwrap();
        save(&fixture, 0, bank(Some(text("12345678-9")), Some(Some(pix))))
            .await
            .unwrap();
        assert_eq!(
            fixture.last_audit()["changes"],
            json!({ "bank_account": "•••••••8-9", "pix_key": "•••@•••••••.•om" })
        );

        let kept = save(&fixture, 1, bank(None, None)).await.unwrap();
        assert_eq!(kept.bank_details().account, text("12345678-9"));
        assert!(kept.bank_details().pix_key.is_some());
        assert_eq!(fixture.audit_count(), 1);

        let cleared = save(&fixture, 2, bank(Some(text("")), Some(None)))
            .await
            .unwrap();
        assert!(cleared.bank_details().account.is_none());
        assert!(cleared.bank_details().pix_key.is_none());
    }

    #[tokio::test]
    async fn private_fields_record_only_that_they_changed() {
        let fixture = fixture();
        let contact = Contact {
            street: text("Rua Inventada"),
            phones: vec!["62 3200-0000".into()],
            ..Contact::default()
        };

        save(&fixture, 0, StepChange::Contact(contact))
            .await
            .unwrap();

        assert_eq!(
            fixture.last_audit()["changes"],
            json!({ "street": { "changed": true }, "phones": { "changed": true } })
        );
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
        assert_eq!(fixture.audit_count(), 1);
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
