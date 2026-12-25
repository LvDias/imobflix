use serde_json::json;
use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, OutboxEvent, UseCaseError};

use crate::enterprise::entities::{
    Authorization, Document, Photo, Property, PropertyData, Rental, RentalFile,
};

pub fn property_event(
    actor: &Actor,
    action: AuditAction,
    property: &Property,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    let id = property.record().id;
    AuditEntry::new(actor, action, "property", id, changes).into_event(actor.workspace_id())
}

pub fn photo_event(
    actor: &Actor,
    action: AuditAction,
    photo: &Photo,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    let record = photo.record();
    let changes = changes.value("property_id", json!(record.property_id));
    AuditEntry::new(actor, action, "property_photo", record.id, changes)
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
