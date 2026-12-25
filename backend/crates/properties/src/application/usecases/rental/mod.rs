pub mod adjust;
mod change;
pub mod change_end;
pub mod correct;
pub mod dismiss_renewal;
pub mod end;
pub mod get_situation;
pub mod list;
pub mod list_changes;
pub mod list_notices;
pub mod list_of_contact;
pub mod preview_penalty;
pub mod register;
pub mod remove;
pub mod undo_adjustment;
pub mod undo_ending;

use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::property::{MANAGE, PropertyDesk};
use crate::application::audit::property_event;
use crate::application::ports::{OwnerContact, OwnerDirectory};
use crate::application::repositories::traits::{PropertyMove, RentalRepository};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Property, Rental, RentalSteps, RentalTerms};
use crate::enterprise::value_objects::RentalRole;

pub struct RentalView {
    pub rental: Rental,
    /// Without the ones who were anonymized.
    pub contacts: Vec<OwnerContact>,
    pub today: Date,
    pub steps: RentalSteps,
    pub can_remove: bool,
}

#[derive(Clone)]
pub struct RentalDesk {
    pub property_desk: PropertyDesk,
    pub rental_repository: Arc<dyn RentalRepository>,
    pub owner_directory: Arc<dyn OwnerDirectory>,
}

impl RentalDesk {
    async fn views(
        &self,
        actor: &Actor,
        property: &Property,
        rentals: Vec<Rental>,
    ) -> Result<Vec<RentalView>, UseCaseError> {
        let parties = rentals.iter().flat_map(|one| one.record().terms.parties());
        let ids = distinct(parties.map(|(_, id)| id).collect());
        let property_id = property.record().id;
        let contacts = self
            .owner_directory
            .list_of_property(actor, property_id, &ids)
            .await?;
        let today = clock::business_date(clock::now());
        let has_open_writes = Scope::from(actor).has_open_writes();
        let may_change = has_open_writes
            && Scope::from(actor).can_edit(property.record())
            && property.record().anonymized_at.is_none();
        let steps = |rental: &Rental| {
            let steps = rental.steps(today);
            RentalSteps {
                can_undo_ending: steps.can_undo_ending && property.data().purpose.has_rent(),
                ..steps
            }
        };
        let view = |rental: Rental| RentalView {
            steps: match may_change {
                true => steps(&rental),
                false => RentalSteps::default(),
            },
            contacts: contacts
                .iter()
                .filter(|contact| {
                    let mut parties = rental.record().terms.parties();
                    parties.any(|(_, id)| id == contact.id)
                })
                .cloned()
                .collect(),
            rental,
            today,
            can_remove: has_open_writes
                && actor.require(MANAGE).is_ok()
                && !property.record().is_leaving,
        };
        Ok(rentals.into_iter().map(view).collect())
    }

    async fn view(
        &self,
        actor: &Actor,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<RentalView, UseCaseError> {
        let property = self.property_desk.find(actor, property_id).await?.property;
        let found = self
            .rental_repository
            .find(actor.workspace_id(), property_id, id);
        let found = found.await?.into_iter().collect();
        let mut views = self.views(actor, &property, found).await?;
        views.pop().ok_or(UseCaseError::NotFound("property rental"))
    }

    /// Whoever is not a customer any more is refused in the list where they are.
    async fn check_customers(
        &self,
        actor: &Actor,
        terms: &RentalTerms,
        added: &[Uuid],
    ) -> Result<(), UseCaseError> {
        let contacts = self.owner_directory.list(actor, added).await?;
        let is_here = |id: Uuid| contacts.iter().any(|one| one.id == id && !one.is_removed);
        let mut parties = terms.parties();
        match parties.find(|(_, id)| added.contains(id) && !is_here(*id)) {
            None => Ok(()),
            Some((role, _)) => {
                let field = match role {
                    RentalRole::Landlord => "landlord_ids",
                    RentalRole::Tenant => "tenant_ids",
                    RentalRole::Guarantor => "guarantor_ids",
                };
                let message = "Este cliente não está mais cadastrado.";
                Err(UseCaseError::validation(field, message))
            }
        }
    }
}

fn distinct(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn property_move(
    actor: &Actor,
    before: Property,
    after: Property,
) -> Result<PropertyMove, UseCaseError> {
    let [from, to] = [&before, &after].map(|property| property.record().status);
    let changes = AuditChanges::new().value("status", vec![from.as_str(), to.as_str()]);
    let audit = (from != to)
        .then(|| property_event(actor, AuditAction::Updated, &after, changes))
        .transpose()?;
    Ok(PropertyMove {
        before,
        after,
        audit,
    })
}
