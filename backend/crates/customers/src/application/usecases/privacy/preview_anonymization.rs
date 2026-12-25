use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::authorize;
use crate::application::repositories::traits::{
    ArrivedFrom, OwnedProperty, PersonRental, PrivacyRepository, PropertiesPreview, SamePerson,
    SharedDeal,
};
use crate::enterprise::entities::ErasureTerms;
use crate::enterprise::value_objects::retention;

pub struct PreviewAnonymizationRequest {
    pub id: Uuid,
}

pub struct PreviewAnonymizationResponse {
    pub today: Date,
    /// The ones that keep the data today.
    pub rentals: Vec<PersonRental>,
    pub deals: Vec<SharedDeal>,
    pub properties: Vec<OwnedProperty>,
    pub same_person: Vec<SamePerson>,
    pub in_properties: PropertiesPreview,
    /// The money of the rentals is only for who reads the contract.
    pub reads_documents: bool,
    /// The last day to contest a request made today; None when erasing needs no request.
    pub contest_until: Option<Date>,
    /// Where this person may tell the agency that the customer asked it too.
    pub arrived_from: Vec<ArrivedFrom>,
}

pub struct PreviewAnonymizationUseCase {
    privacy_repository: Arc<dyn PrivacyRepository>,
}

impl PreviewAnonymizationUseCase {
    pub fn new(privacy_repository: Arc<dyn PrivacyRepository>) -> Self {
        Self { privacy_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewAnonymizationRequest,
    ) -> Result<PreviewAnonymizationResponse, UseCaseError> {
        authorize(actor)?;

        let deals = self
            .privacy_repository
            .list_shared_deals(actor.into(), request.id)
            .await?;

        let properties = self
            .privacy_repository
            .list_owned_properties(actor.into(), request.id)
            .await?;

        let same_person = self
            .privacy_repository
            .list_same_person(actor.into(), request.id)
            .await?;

        let mut in_properties = self
            .privacy_repository
            .preview_in_properties(actor.into(), request.id)
            .await?;

        let mut rentals = self
            .privacy_repository
            .list_rentals(actor.into(), request.id)
            .await?;
        let now = clock::now();
        let today = clock::business_date(now);
        rentals.retain(|one| one.keeps_data(today));
        in_properties.rental_files.retain(|file| {
            let allowed_on = file.ended_on.map(retention::may_erase_from);
            allowed_on.is_some_and(|from| from <= today)
        });

        let takes_a_request = self
            .privacy_repository
            .takes_a_request(actor.into(), request.id)
            .await?;
        let arrived_from = match actor.agency_member_id() {
            Some(_) => Vec::new(),
            None => {
                self.privacy_repository
                    .list_arrived_from(actor.into(), actor.user_id(), request.id, now)
                    .await?
            }
        };
        let terms = ErasureTerms::starting(now, false);

        Ok(PreviewAnonymizationResponse {
            today,
            rentals,
            deals,
            properties,
            same_person,
            in_properties,
            reads_documents: actor.require("customer:document").is_ok(),
            contest_until: takes_a_request.then_some(terms.contest_until),
            arrived_from,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemoryPrivacyRepository;
    use crate::enterprise::entities::Contact;
    use crate::test_support::{actor, full_contact_data};

    #[tokio::test]
    async fn only_who_can_anonymize_sees_the_deals_with_other_people() {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let repository = Arc::new(InMemoryPrivacyRepository::default().with(&contact));
        let use_case = PreviewAnonymizationUseCase::new(repository);
        let preview = async |actor: Actor| {
            let request = PreviewAnonymizationRequest { id: contact.id() };
            let result = use_case.handle(&actor, request).await;
            result.map_err(|error| error.status().as_u16())
        };

        let writer = actor(workspace_id, &["customer:write"]);
        assert_eq!(preview(writer).await.err(), Some(403));
        let stranger = actor(Uuid::now_v7(), &["customer:manage"]);
        assert_eq!(preview(stranger).await.err(), Some(404));
        let manager = actor(workspace_id, &["customer:manage"]);
        let shown = preview(manager).await.unwrap();
        assert_eq!((shown.deals.len(), shown.contest_until), (1, None));
    }
}
