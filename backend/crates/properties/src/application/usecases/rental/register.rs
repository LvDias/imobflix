use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError, clock};
use uuid::Uuid;

use super::{RentalDesk, RentalView, distinct, property_move, with_ids};
use crate::application::audit::rental_event;
use crate::application::repositories::traits::{RentalEvent, RentalUpdate};
use crate::application::scope::Writer;
use crate::application::usecases::property::{WRITE, require_documents};
use crate::enterprise::entities::{Rental, RentalRecord, RentalTerms};
use crate::enterprise::value_objects::{RentalEventKind, Status};

pub struct RegisterRentalRequest {
    pub property_id: Uuid,
    pub property_version: i64,
    pub action_id: Uuid,
    pub terms: RentalTerms,
}

pub struct RegisterRentalResponse {
    pub data: RentalView,
}

pub struct RegisterRentalUseCase {
    desk: RentalDesk,
}

impl RegisterRentalUseCase {
    pub fn new(desk: RentalDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterRentalRequest,
    ) -> Result<RegisterRentalResponse, UseCaseError> {
        require_documents(actor)?;
        actor.require(WRITE)?;

        let (workspace_id, property_id) = (actor.workspace_id(), request.property_id);
        let property = self.desk.property_desk.find_to_write(actor, property_id);
        let property = property.await?.property;
        let writer = Writer::of(actor, property.record());
        let people = self.desk.people(actor, property_id, &[]).await?;
        let terms = with_ids(&people, request.terms, None)?;
        let terms = self.desk.with_shares(actor, terms, None)?;
        let now = clock::now();
        let rental = Rental::new(RentalRecord {
            id: Uuid::now_v7(),
            workspace_id,
            property_id,
            action_id: request.action_id,
            term_started_on: terms.starts_on,
            shares_set_at: terms.landlord_shares.is_some().then_some(now),
            terms,
            adjustments: Vec::new(),
            ending: None,
            is_renewal_dismissed: false,
            is_last: true,
            is_of_the_owners: true,
            anonymized_parties: 0,
            registered_by_member_id: self.desk.property_desk.member_id(actor).await?,
            version: 1,
            created_at: now,
        })?;
        let repository = &self.desk.rental_repository;
        let kept = match repository.find_repeated(&rental).await? {
            Some(earlier) => earlier,
            None => {
                if !property.data().purpose.has_rent() {
                    return Err(UseCaseError::Refused(
                        "Este imóvel é só para venda. Mude a finalidade antes de registrar a locação."
                            .into(),
                    ));
                }
                let record = rental.record();
                let parties = record.terms.parties().map(|(_, id)| id).collect();
                let entering = people.entering(distinct(parties));
                self.desk
                    .check_customers(actor, &record.terms, &entering.seen)
                    .await?;
                let after = property.with_rental(request.property_version, Status::Rented)?;
                let changes = AuditChanges::new().value("kind", record.terms.kind.as_str());
                let update = RentalUpdate {
                    writer: &writer,
                    rental: &rental,
                    entering: &entering,
                    added_landlords: &record.terms.landlord_ids,
                    property: property_move(actor, property, after)?,
                    control: None,
                    event: Some(RentalEvent {
                        kind: RentalEventKind::Registered,
                        fields: Vec::new(),
                    }),
                    member_id: record.registered_by_member_id,
                    audit: rental_event(actor, AuditAction::Created, &rental, changes)?,
                };
                repository.register(update).await?
            }
        };
        let data = self.desk.view(actor, property_id, kept.record().id).await?;
        Ok(RegisterRentalResponse { data })
    }
}
