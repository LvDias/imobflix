//! What every change of a rental does in the same way.

use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::{RentalDesk, RentalView, distinct, property_move};
use crate::application::audit::rental_event;
use crate::application::people::{Entering, PropertyPeople};
use crate::application::repositories::traits::{AdjustmentChange, RentalEvent, RentalUpdate};
use crate::application::scope::Writer;
use crate::application::usecases::property::{WRITE, require_documents};
use crate::enterprise::entities::{MonthControl, Property, Rental};
use crate::enterprise::value_objects::{RentalEventKind, RentalField, RentalRole, Status};

pub(super) struct Found<'a> {
    pub writer: Writer<'a>,
    pub property: Property,
    pub rental: Rental,
    pub today: Date,
}

pub(super) struct Change {
    pub after: Rental,
    /// None when somebody dismissed the notice of the renewal: the history says nothing, only the audit.
    pub kind: Option<RentalEventKind>,
    pub fields: Vec<RentalField>,
    pub adjustment: Option<AdjustmentChange>,
    /// Of the months, before and after.
    pub control: Option<[MonthControl; 2]>,
    /// Of the property.
    pub status: Option<Status>,
    /// Whether everybody in it has to be a customer still, and every landlord an owner, and not only who
    /// enters now.
    pub holds_everybody: bool,
    /// Who the actor does not see of who may enter.
    pub people: PropertyPeople,
}

impl Change {
    pub fn new(after: Rental, kind: RentalEventKind) -> Self {
        Self {
            after,
            kind: Some(kind),
            fields: Vec::new(),
            adjustment: None,
            control: None,
            status: None,
            holds_everybody: false,
            people: PropertyPeople::default(),
        }
    }
}

pub(super) fn of_role(rental: &Rental, role: RentalRole) -> Vec<Uuid> {
    let parties = rental.record().terms.parties();
    let ours = parties.filter(|(theirs, _)| *theirs == role);
    ours.map(|(_, id)| id).collect()
}

fn without(ids: Vec<Uuid>, others: &[Uuid]) -> Vec<Uuid> {
    ids.into_iter().filter(|id| !others.contains(id)).collect()
}

/// Of who was replaced, both ids and no name.
fn audited(before: &Rental, change: &Change) -> AuditChanges {
    let mut changes = AuditChanges::new();
    let kind = change.kind.map(RentalEventKind::as_str);
    changes = changes.value("event", kind.unwrap_or("renewal_dismissed"));
    for field in &change.fields {
        changes = changes.changed(field.as_str());
    }
    if let Some([before, after]) = &change.control {
        for field in before.changed_fields(after) {
            changes = changes.changed(&format!("{field}_payer"));
        }
    }
    // The 5 years of everybody in it are counted from this date.
    if change.fields.contains(&RentalField::EndedOn) {
        let dates = [before, &change.after].map(|rental| {
            let ending = rental.record().ending.as_ref();
            ending.map(|ending| ending.ended_on.to_string())
        });
        changes = changes.value(RentalField::EndedOn.as_str(), dates.to_vec());
    }
    for role in RentalRole::ALL {
        let [old, new] = [before, &change.after].map(|rental| of_role(rental, *role));
        for (what, ids) in [
            ("removed", without(old.clone(), &new)),
            ("added", without(new, &old)),
        ] {
            if !ids.is_empty() {
                let ids: Vec<_> = ids.iter().map(Uuid::to_string).collect();
                changes = changes.value(&format!("{what}_{}_ids", role.as_str()), ids);
            }
        }
    }
    changes
}

impl RentalDesk {
    pub(super) async fn found<'a>(
        &self,
        actor: &'a Actor,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<Found<'a>, UseCaseError> {
        require_documents(actor)?;
        actor.require(WRITE)?;

        let property = self.property_desk.find_to_write(actor, property_id);
        let property = property.await?.property;
        let rental = self
            .rental_repository
            .find(actor.workspace_id(), property_id, id)
            .await?
            .ok_or(UseCaseError::NotFound("property rental"))?;
        Ok(Found {
            writer: Writer::of(actor, property.record()),
            property,
            rental,
            today: clock::business_date(clock::now()),
        })
    }

    pub(super) async fn save(
        &self,
        actor: &Actor,
        found: Found<'_>,
        change: Change,
    ) -> Result<RentalView, UseCaseError> {
        let (before, after) = (&found.rental, &change.after);
        let everybody = |rental: &Rental| {
            let parties = rental.record().terms.parties();
            distinct(parties.map(|(_, id)| id).collect())
        };
        let added = match change.holds_everybody {
            true => everybody(after),
            false => without(everybody(after), &everybody(before)),
        };
        // In an agency nobody who comes back with the ending has to be seen by who undoes it.
        let entering = match change.holds_everybody && actor.agency_member_id().is_some() {
            true => Entering {
                seen: Vec::new(),
                referred: added,
            },
            false => change.people.entering(added),
        };
        if !change.holds_everybody {
            self.check_customers(actor, &after.record().terms, &entering.seen)
                .await?;
        }
        let landlords = of_role(before, RentalRole::Landlord);
        let added_landlords = match change.holds_everybody {
            true => landlords,
            false => without(of_role(after, RentalRole::Landlord), &landlords),
        };

        // The version of the page is the one of the rental, and the one of the property is of now.
        let property_version = found.property.record().version;
        let property = match change.status {
            Some(status) => found.property.with_rental(property_version, status)?,
            None => found.property.touched(property_version)?,
        };
        let changes = audited(before, &change);
        let update = RentalUpdate {
            writer: &found.writer,
            rental: after,
            entering: &entering,
            added_landlords: &added_landlords,
            property: property_move(actor, found.property, property)?,
            control: change.control.map(|[_, after]| after),
            event: change.kind.map(|kind| RentalEvent {
                kind,
                fields: change.fields,
            }),
            member_id: self.property_desk.member_id(actor).await?,
            audit: rental_event(actor, AuditAction::Updated, after, changes)?,
        };
        let before_version = before.record().version;
        self.rental_repository
            .save(update, before_version, change.adjustment)
            .await?;
        let record = after.record();
        self.view(actor, record.property_id, record.id).await
    }
}
