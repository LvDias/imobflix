use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use uuid::Uuid;

use super::ContactChanges;
use crate::application::audit::contact_event;
use crate::application::repositories::traits::{ContactRecord, ContactRepository};

pub struct UpdateContactRequest {
    pub id: Uuid,
    pub version: i64,
    pub changes: ContactChanges,
}

pub struct UpdateContactResponse {
    pub data: ContactRecord,
}

pub struct UpdateContactUseCase {
    contact_repository: Arc<dyn ContactRepository>,
}

impl UpdateContactUseCase {
    pub fn new(contact_repository: Arc<dyn ContactRepository>) -> Self {
        Self { contact_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateContactRequest,
    ) -> Result<UpdateContactResponse, UseCaseError> {
        request.changes.authorize(actor)?;

        let record = self
            .contact_repository
            .find(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        let before = &record.contact;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("contact".into()));
        }
        let data = request.changes.apply(before.data().clone())?;
        let after = before.updated(data, clock::now())?;
        if after.data() == before.data() {
            return Ok(UpdateContactResponse { data: record });
        }
        let audit = contact_event(actor, AuditAction::Updated, Some(before), &after)?;
        self.contact_repository
            .update(actor.into(), before, &after, audit)
            .await?;
        let origin = match record.origin {
            Some(_) => {
                let saved = self.contact_repository.find(actor.into(), after.id());
                saved.await?.and_then(|saved| saved.origin)
            }
            None => None,
        };

        Ok(UpdateContactResponse {
            data: ContactRecord {
                contact: after,
                labels: record.labels,
                anonymized_on: None,
                origin,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryContactRepository;
    use crate::enterprise::entities::{Contact, ContactData};
    use crate::enterprise::value_objects::{ContactType, LeadSource, LegalBasis};
    use crate::test_support::{actor, full_contact_data};

    struct Scenario {
        repository: Arc<InMemoryContactRepository>,
        use_case: UpdateContactUseCase,
        saved: Contact,
        workspace_id: Uuid,
    }

    fn scenario(data: ContactData) -> Scenario {
        let workspace_id = Uuid::now_v7();
        let saved = Contact::new(workspace_id, data, clock::now()).unwrap();
        let repository = Arc::new(InMemoryContactRepository::default().with(&saved));
        Scenario {
            use_case: UpdateContactUseCase::new(repository.clone()),
            repository,
            saved,
            workspace_id,
        }
    }

    impl Scenario {
        fn request(&self, version: i64, changes: ContactChanges) -> UpdateContactRequest {
            UpdateContactRequest {
                id: self.saved.id(),
                version,
                changes,
            }
        }
    }

    #[tokio::test]
    async fn an_omitted_field_stays_and_null_clears_every_optional_one() {
        let scenario = scenario(full_contact_data());
        let broker = actor(
            scenario.workspace_id,
            &["customer:write", "customer:document"],
        );
        let nothing = scenario.request(1, ContactChanges::default());
        let same = scenario
            .use_case
            .handle(&broker, nothing)
            .await
            .unwrap()
            .data;
        assert!(same.contact == scenario.saved);
        assert!(scenario.repository.audits().is_empty());

        let cleared = ContactChanges {
            email: Some(None),
            document: Some(None),
            rg: Some(None),
            rg_issuer: Some(None),
            birth_date: Some(None),
            marital_status: Some(None),
            profession: Some(None),
            zip_code: Some(None),
            street: Some(None),
            number: Some(None),
            complement: Some(None),
            district: Some(None),
            city: Some(None),
            state: Some(None),
            profiles: Some(Vec::new()),
            notes: Some(None),
            source: Some(None),
            ..Default::default()
        };
        let updated = scenario
            .use_case
            .handle(&broker, scenario.request(1, cleared))
            .await
            .unwrap()
            .data
            .contact;

        let full = full_contact_data();
        let expected = ContactData {
            first_contact_on: full.first_contact_on,
            external_reference: full.external_reference,
            ..ContactData::named(full.name, full.whatsapp, clock::now())
        };
        assert!(*updated.data() == expected);
        assert_eq!(updated.version(), 2);
        assert!(scenario.repository.stored() == [updated]);
        assert_eq!(scenario.repository.audits().len(), 1);
    }

    #[tokio::test]
    async fn required_choices_change_and_the_audit_has_only_what_changed() {
        let scenario = scenario(full_contact_data());
        let writer = actor(scenario.workspace_id, &["customer:write"]);
        let changes = ContactChanges {
            contact_type: Some(ContactType::Company),
            legal_basis: Some(LegalBasis::LegitimateInterest),
            ..Default::default()
        };

        let request = scenario.request(1, changes);
        scenario.use_case.handle(&writer, request).await.unwrap();

        let audit = &scenario.repository.audits()[0].payload;
        assert_eq!(audit["action"], "updated");
        assert_eq!(
            audit["changes"],
            json!({ "contact_type": "company", "legal_basis": "legitimate_interest" })
        );
    }

    #[tokio::test]
    async fn a_stale_version_and_another_workspace_change_nothing() {
        let scenario = scenario(full_contact_data());
        let rename = || ContactChanges {
            name: Some("Bia Inventada".into()),
            ..Default::default()
        };
        let writer = actor(scenario.workspace_id, &["customer:write"]);
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        let reader = actor(scenario.workspace_id, &["customer:read"]);

        for (who, version, status) in [(&writer, 2, 409), (&stranger, 1, 404), (&reader, 1, 403)] {
            let request = scenario.request(version, rename());
            let error = scenario.use_case.handle(who, request).await.err().unwrap();
            assert_eq!(error.status().as_u16(), status);
        }
        assert!(scenario.repository.stored() == [scenario.saved]);
    }

    #[tokio::test]
    async fn documents_need_their_permission_even_to_be_cleared() {
        let scenario = scenario(full_contact_data());
        let assistant = actor(scenario.workspace_id, &["customer:write"]);
        for changes in [
            ContactChanges {
                document: Some(None),
                ..Default::default()
            },
            ContactChanges {
                rg: Some(None),
                ..Default::default()
            },
            ContactChanges {
                rg_issuer: Some(None),
                ..Default::default()
            },
        ] {
            let request = scenario.request(1, changes);
            let refused = scenario.use_case.handle(&assistant, request).await;
            assert!(matches!(refused, Err(UseCaseError::Forbidden)));
        }
    }

    #[tokio::test]
    async fn the_source_site_stays_but_cannot_be_chosen() {
        let site = || ContactChanges {
            source: Some(Some(LeadSource::Site)),
            notes: Some(Some("Ligar cedo".into())),
            ..Default::default()
        };
        let organic = scenario(full_contact_data());
        let writer = actor(organic.workspace_id, &["customer:write"]);
        let refused = organic
            .use_case
            .handle(&writer, organic.request(1, site()))
            .await;
        let error = refused.err().unwrap().body().error;
        assert_eq!(error.field.as_deref(), Some("source"));

        let from_site = scenario(ContactData {
            source: Some(LeadSource::Site),
            ..full_contact_data()
        });
        let writer = actor(from_site.workspace_id, &["customer:write"]);
        let request = from_site.request(1, site());
        let kept = from_site.use_case.handle(&writer, request).await.unwrap();
        assert_eq!(kept.data.contact.data().source, Some(LeadSource::Site));
    }
}
