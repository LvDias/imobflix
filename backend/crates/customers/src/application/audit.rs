use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::enterprise::entities::{Contact, ContactData};

pub fn contact_event(
    actor: &Actor,
    action: AuditAction,
    before: Option<&Contact>,
    after: &Contact,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = contact_changes(before, after);
    AuditEntry::new(actor, action, "contact", after.id(), changes).into_event(actor.workspace_id())
}

pub fn contact_revealed(
    actor: &Actor,
    contact_id: Uuid,
    field: &str,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value("field", field);
    AuditEntry::new(actor, AuditAction::Revealed, "contact", contact_id, changes)
        .into_event(actor.workspace_id())
}

fn contact_changes(before: Option<&Contact>, after: &Contact) -> AuditChanges {
    let old = before.map(Contact::data);
    let new = after.data();
    let mut changes = AuditChanges::new();
    let differs = |same: fn(&ContactData, &ContactData) -> bool, filled: bool| match old {
        Some(old) => !same(old, new),
        None => filled,
    };

    if differs(|a, b| a.contact_type == b.contact_type, true) {
        changes = changes.value("contact_type", new.contact_type.as_str());
    }
    if differs(|a, b| a.whatsapp == b.whatsapp, true) {
        changes = changes.masked("whatsapp", new.whatsapp.as_e164());
    }
    if differs(|a, b| a.email == b.email, new.email.is_some()) {
        let email = new.email.as_ref().map_or("", |email| email.address());
        changes = changes.masked("email", email);
    }
    if differs(|a, b| a.document == b.document, new.document.is_some()) {
        let document = new
            .document
            .as_ref()
            .map_or("", |document| document.number());
        changes = changes.masked("document", document);
    }
    if differs(|a, b| a.profiles == b.profiles, !new.profiles.is_empty()) {
        let profiles: Vec<&str> = new
            .profiles
            .iter()
            .map(|profile| profile.as_str())
            .collect();
        changes = changes.value("profiles", profiles);
    }
    if differs(|a, b| a.source == b.source, new.source.is_some()) {
        changes = changes.value("source", new.source.map(|source| source.as_str()));
    }
    if differs(|a, b| a.legal_basis == b.legal_basis, true) {
        changes = changes.value("legal_basis", new.legal_basis.as_str());
    }
    if differs(|a, b| a.first_contact_on == b.first_contact_on, true) {
        changes = changes.value("first_contact_on", new.first_contact_on.to_string());
    }
    for (field, changed) in [
        ("name", differs(|a, b| a.name == b.name, true)),
        ("rg", differs(|a, b| a.rg == b.rg, new.rg.is_some())),
        (
            "rg_issuer",
            differs(|a, b| a.rg_issuer == b.rg_issuer, new.rg_issuer.is_some()),
        ),
        (
            "birth_date",
            differs(
                |a, b| a.birth_date == b.birth_date,
                new.birth_date.is_some(),
            ),
        ),
        (
            "marital_status",
            differs(
                |a, b| a.marital_status == b.marital_status,
                new.marital_status.is_some(),
            ),
        ),
        (
            "profession",
            differs(
                |a, b| a.profession == b.profession,
                new.profession.is_some(),
            ),
        ),
        (
            "address",
            differs(
                |a, b| a.address == b.address,
                new.address != Default::default(),
            ),
        ),
        (
            "notes",
            differs(|a, b| a.notes == b.notes, new.notes.is_some()),
        ),
        (
            "external_reference",
            differs(
                |a, b| a.external_reference == b.external_reference,
                new.external_reference.is_some(),
            ),
        ),
    ] {
        if changed {
            changes = changes.changed(field);
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use shared_kernel::clock;

    use super::*;
    use crate::enterprise::value_objects::WhatsApp;
    use crate::test_support::{actor, full_contact_data};

    #[test]
    fn personal_values_never_appear_and_only_changed_fields_are_listed() {
        let now = clock::now();
        let workspace_id = Uuid::now_v7();
        let full = Contact::new(workspace_id, full_contact_data(), now).unwrap();

        let writer = actor(workspace_id, &[]);
        let event = contact_event(&writer, AuditAction::Created, None, &full).unwrap();

        assert_eq!(event.workspace_id, workspace_id);
        assert_eq!(event.payload["entity"], "contact");
        assert_eq!(event.payload["entity_id"], json!(full.id()));
        let created = &event.payload["changes"];
        let text = created.to_string();
        for secret in [
            "Ana",
            "62900000001",
            "ana@example.com",
            "52998224725",
            "1234567",
            "SSP",
            "1985",
            "married",
            "Arquiteta",
            "Rua das Flores",
            "Prefere manhã",
            "PLANILHA-7",
        ] {
            assert!(!text.contains(secret), "{secret}: {text}");
        }
        assert_eq!(created.as_object().unwrap().len(), 17);

        let bare = ContactData::named("Ana".into(), WhatsApp::parse("62900000001").unwrap(), now);
        let bare = Contact::new(workspace_id, bare, now).unwrap();
        let created = Value::from(contact_changes(None, &bare));
        let mut fields: Vec<&String> = created.as_object().unwrap().keys().collect();
        fields.sort();
        assert_eq!(
            fields,
            [
                "contact_type",
                "first_contact_on",
                "legal_basis",
                "name",
                "whatsapp"
            ]
        );

        let renamed = ContactData {
            name: "Bia".into(),
            email: None,
            ..full_contact_data()
        };
        let renamed = full.updated(renamed, now).unwrap();
        assert_eq!(
            Value::from(contact_changes(Some(&full), &renamed)),
            json!({ "name": { "changed": true }, "email": "" })
        );
    }
}
