use serde_json::json;
use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{
    Authorization, Developer, Development, DevelopmentFile, Document, FloorPlan, Photo, Property,
    PropertyData, Rental, RentalFile, Unit, UnitAction,
};
use crate::enterprise::value_objects::PhotoOwner;

pub fn property_event(
    actor: &Actor,
    action: AuditAction,
    property: &Property,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    let id = property.record().id;
    AuditEntry::new(actor, action, "property", id, changes).into_event(actor.workspace_id())
}

/// Only ids and names of fields: never the note, a reason or a name.
pub struct ReferralAudit {
    pub step: &'static str,
    pub fields: &'static [&'static str],
    pub previous_referrer_id: Option<Uuid>,
    pub referrer_id: Option<Uuid>,
}

pub fn referral_changes(referral: ReferralAudit) -> AuditChanges {
    let id = |id: Option<Uuid>| id.map(|id| id.to_string());
    AuditChanges::new()
        .value("referral", referral.step)
        .value("referral_fields", json!(referral.fields))
        .value("previous_referrer_id", id(referral.previous_referrer_id))
        .value("referrer_id", id(referral.referrer_id))
}

/// Of a broker who left an agency: "left", or "held" while someone in it is held by a deal.
pub fn property_departed(
    actor: &Actor,
    property_id: Uuid,
    departure_id: Uuid,
    status: &str,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new()
        .value("departure", status)
        .value("departure_id", json!(departure_id));
    AuditEntry::new(
        actor,
        AuditAction::Updated,
        "property",
        property_id,
        changes,
    )
    .into_event(actor.workspace_id())
}

/// By the term, in nobody's name. The event does not say where the property went.
pub fn property_original_erased(
    actor: &Actor,
    property_id: Uuid,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value("copy_of_who_left_erased", true);
    AuditEntry::new(
        actor,
        AuditAction::Deleted,
        "property",
        property_id,
        changes,
    )
    .into_event(actor.workspace_id())
}

/// Of the account it arrived in, and never where it came from.
pub fn property_arrived(
    actor: &Actor,
    property_id: Uuid,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    AuditEntry::new(
        actor,
        AuditAction::Created,
        "property",
        property_id,
        changes,
    )
    .into_event(actor.workspace_id())
}

pub fn arrival_reviewed(actor: &Actor, property_id: Uuid) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value("arrival", "reviewed");
    AuditEntry::new(
        actor,
        AuditAction::Updated,
        "property",
        property_id,
        changes,
    )
    .into_event(actor.workspace_id())
}

/// The ones of the agency, which stay without a captor. One record for all.
pub fn captor_left(
    actor: &Actor,
    departure_id: Uuid,
    captor: Uuid,
    property_ids: &[Uuid],
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new()
        .value("captor_member_id", json!(captor))
        .value("property_ids", json!(property_ids));
    AuditEntry::new(
        actor,
        AuditAction::Updated,
        "departure",
        departure_id,
        changes,
    )
    .into_event(actor.workspace_id())
}

/// Without texts: only ids, options and names of sections.
pub fn development_event(
    actor: &Actor,
    action: AuditAction,
    development: &Development,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    let id = development.record().id;
    AuditEntry::new(actor, action, "development", id, changes).into_event(actor.workspace_id())
}

pub fn development_registered(
    actor: &Actor,
    development: &Development,
) -> Result<OutboxEvent, UseCaseError> {
    let category = development.data().category.as_str();
    let changes = AuditChanges::new().value("category", category);
    development_event(actor, AuditAction::Created, development, changes)
}

pub fn developer_renamed(
    actor: &Actor,
    developer: &Developer,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().changed("name");
    AuditEntry::new(
        actor,
        AuditAction::Updated,
        "developer",
        developer.id,
        changes,
    )
    .into_event(actor.workspace_id())
}

pub fn floor_plan_event(
    actor: &Actor,
    action: AuditAction,
    floor_plan: &FloorPlan,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    let record = floor_plan.record();
    let changes = changes.value("development_id", json!(record.development_id));
    AuditEntry::new(actor, action, "floor_plan", record.id, changes)
        .into_event(actor.workspace_id())
}

/// Never a price nor a day.
pub fn price_list_event(
    actor: &Actor,
    action: AuditAction,
    (development_id, id): (Uuid, Uuid),
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = changes.value("development_id", json!(development_id));
    AuditEntry::new(actor, action, "price_list", id, changes).into_event(actor.workspace_id())
}

/// Never the number, a price nor a day.
pub fn unit_event(
    actor: &Actor,
    action: AuditAction,
    unit: &Unit,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    let record = unit.record();
    let changes = changes.value("development_id", json!(record.development_id));
    AuditEntry::new(actor, action, "unit", record.id, changes).into_event(actor.workspace_id())
}

/// By the id of the unit, and never the one of the deal: the audit is not erased with a customer.
pub fn reservation_event(
    actor: &Actor,
    unit: &Unit,
    action: &UnitAction,
) -> Result<OutboxEvent, UseCaseError> {
    let record = unit.record();
    let done = match action {
        UnitAction::Reserve { .. } => AuditAction::Created,
        UnitAction::Release => AuditAction::Deleted,
        _ => AuditAction::Updated,
    };
    let changes = AuditChanges::new().value("development_id", json!(record.development_id));
    AuditEntry::new(actor, done, "unit_reservation", record.id, changes)
        .into_event(actor.workspace_id())
}

pub fn photo_event(
    actor: &Actor,
    action: AuditAction,
    photo: &Photo,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    let record = photo.record();
    let (entity, changes) = match record.owner {
        PhotoOwner::Property(id) => ("property_photo", changes.value("property_id", json!(id))),
        PhotoOwner::Development(id) => (
            "development_photo",
            changes.value("development_id", json!(id)),
        ),
        PhotoOwner::FloorPlan { development_id, id } => (
            "development_photo",
            changes
                .value("development_id", json!(development_id))
                .value("floor_plan_id", json!(id)),
        ),
    };
    AuditEntry::new(actor, action, entity, record.id, changes).into_event(actor.workspace_id())
}

pub fn photo_order_event(actor: &Actor, owner: PhotoOwner) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().changed("photo_order");
    let (entity, changes) = match owner {
        PhotoOwner::Property(_) => ("property", changes),
        PhotoOwner::Development(_) => ("development", changes),
        PhotoOwner::FloorPlan { development_id, .. } => (
            "floor_plan",
            changes.value("development_id", json!(development_id)),
        ),
    };
    AuditEntry::new(actor, AuditAction::Updated, entity, owner.id(), changes)
        .into_event(actor.workspace_id())
}

pub fn document_event(
    actor: &Actor,
    action: AuditAction,
    document: &Document,
) -> Result<OutboxEvent, UseCaseError> {
    let record = document.record();
    let changes = AuditChanges::new()
        .value("kind", record.kind.as_str())
        .value("property_id", json!(record.property_id));
    AuditEntry::new(actor, action, "property_document", record.id, changes)
        .into_event(actor.workspace_id())
}

pub fn development_file_event(
    actor: &Actor,
    action: AuditAction,
    file: &DevelopmentFile,
) -> Result<OutboxEvent, UseCaseError> {
    let record = file.record();
    let changes = AuditChanges::new()
        .value("kind", record.kind.as_str())
        .value("development_id", json!(record.development_id));
    AuditEntry::new(actor, action, "development_file", record.id, changes)
        .into_event(actor.workspace_id())
}

/// Who gave it and what it says stay out: `changed` has only names of fields.
pub fn authorization_event(
    actor: &Actor,
    action: AuditAction,
    authorization: &Authorization,
    changed: &[&str],
) -> Result<OutboxEvent, UseCaseError> {
    let record = authorization.record();
    let mut changes = AuditChanges::new().value("property_id", json!(record.property_id));
    for field in changed {
        changes = changes.changed(field);
    }
    AuditEntry::new(actor, action, "property_authorization", record.id, changes)
        .into_event(actor.workspace_id())
}

/// Without amounts, the reason of the ending nor names. The ids of the parties only when one is replaced.
pub fn rental_event(
    actor: &Actor,
    action: AuditAction,
    rental: &Rental,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    let record = rental.record();
    let changes = changes.value("property_id", json!(record.property_id));
    AuditEntry::new(actor, action, "property_rental", record.id, changes)
        .into_event(actor.workspace_id())
}

/// Without the name of the file, which may be the one of a person.
pub fn rental_file_event(
    actor: &Actor,
    action: AuditAction,
    file: &RentalFile,
) -> Result<OutboxEvent, UseCaseError> {
    let record = file.record();
    let changes = AuditChanges::new()
        .value("kind", record.kind.as_str())
        .value("property_id", json!(record.property_id))
        .value("rental_id", json!(record.rental_id));
    AuditEntry::new(actor, action, "property_rental_file", record.id, changes)
        .into_event(actor.workspace_id())
}

pub fn registered(actor: &Actor, property: &Property) -> Result<OutboxEvent, UseCaseError> {
    let data = property.data();
    let changes = AuditChanges::new()
        .value("purpose", data.purpose.as_str())
        .value("category", data.category.as_str())
        .value("sale_price_cents", data.sale_price_cents)
        .value("rent_price_cents", data.rent_cents);
    let changes = match &property.record().listing {
        None => changes,
        Some(listing) => changes
            .value("belongs_to", listing.belongs_to.as_str())
            .value("captor_member_id", json!(listing.captor_member_id)),
    };
    property_event(actor, AuditAction::Created, property, changes)
}

pub fn data_changes(before: &PropertyData, after: &PropertyData) -> AuditChanges {
    let mut changes = AuditChanges::new();
    for price in before.price_changes(after) {
        let field = format!("{}_price_cents", price.kind.as_str());
        changes = changes.value(&field, json!([price.from_cents, price.to_cents]));
    }
    for section in before.changed_sections(after) {
        changes = changes.changed(section.as_str());
    }
    changes
}

/// Never with the texts. The id is of the property, or of the account for the order of the highlights.
pub fn site_listing_event(
    actor: &Actor,
    action: AuditAction,
    id: Uuid,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    AuditEntry::new(actor, action, "site_listing", id, changes).into_event(actor.workspace_id())
}

/// Never with the text. The id is of the property.
pub fn ad_text_event(
    actor: &Actor,
    action: AuditAction,
    id: Uuid,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    AuditEntry::new(actor, action, "property_ad_text", id, changes).into_event(actor.workspace_id())
}

/// Never with the picture. The id is of the account.
pub fn photo_logo_event(actor: &Actor, action: AuditAction) -> Result<OutboxEvent, UseCaseError> {
    let workspace_id = actor.workspace_id();
    let changes = AuditChanges::new().changed("logo");
    AuditEntry::new(actor, action, "photo_logo", workspace_id, changes).into_event(workspace_id)
}
