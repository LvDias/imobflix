use serde_json::Value;
use shared_kernel::{Actor, OutboxEvent, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::audit::{self, AuditField, FinanceEntity};
use crate::enterprise::entities::{Card, Entry};

pub struct CardInstallments {
    pub card: Card,
    pub billed_on: Vec<(Uuid, Date)>,
}

pub struct EntryBatch {
    workspace_id: Uuid,
    actor: Option<Actor>,
    created: Vec<Entry>,
    updated: Vec<(Entry, Entry)>,
    removed: Vec<Entry>,
    card_installments: Option<CardInstallments>,
}

impl EntryBatch {
    pub fn new(actor: &Actor) -> Self {
        Self {
            actor: Some(actor.clone()),
            ..Self::from_event(actor.workspace_id())
        }
    }

    pub fn from_event(workspace_id: Uuid) -> Self {
        Self {
            workspace_id,
            actor: None,
            created: Vec::new(),
            updated: Vec::new(),
            removed: Vec::new(),
            card_installments: None,
        }
    }

    pub fn create(mut self, entries: impl IntoIterator<Item = Entry>) -> Self {
        self.created.extend(entries);
        self
    }

    pub fn bill(mut self, installments: Option<CardInstallments>) -> Self {
        self.card_installments = installments;
        self
    }

    pub fn update(mut self, before: Entry, after: Entry) -> Self {
        let after_it = |(other, _): &(Entry, Entry)| other.id() <= before.id();
        let place = self.updated.partition_point(after_it);
        self.updated.insert(place, (before, after));
        self
    }

    pub fn remove(mut self, entry: Entry) -> Self {
        self.removed.push(entry);
        self.removed.sort_by_key(Entry::id);
        self
    }

    pub fn workspace_id(&self) -> Uuid {
        self.workspace_id
    }

    pub fn created(&self) -> &[Entry] {
        &self.created
    }

    pub fn updated(&self) -> &[(Entry, Entry)] {
        &self.updated
    }

    pub fn removed(&self) -> &[Entry] {
        &self.removed
    }

    pub fn card_installments(&self) -> Option<&CardInstallments> {
        self.card_installments.as_ref()
    }

    pub fn created_ids(&self) -> Vec<Uuid> {
        self.created.iter().map(Entry::id).collect()
    }

    pub fn saved_ids(&self) -> Vec<Uuid> {
        let updated = self.updated.iter().map(|(before, _)| before.id());
        self.created.iter().map(Entry::id).chain(updated).collect()
    }

    pub fn events(&self) -> Result<Vec<OutboxEvent>, UseCaseError> {
        let Some(actor) = &self.actor else {
            return Ok(Vec::new());
        };
        actor.require_change()?;
        let entity = FinanceEntity::Entry;
        let created = self
            .created
            .iter()
            .map(|entry| audit::created(actor, entity, entry.id(), fields(entry)));
        let changed = self
            .updated
            .iter()
            .filter(|(before, after)| before != after);
        let updated = changed.map(|(before, after)| {
            audit::updated(actor, entity, before.id(), fields(before), fields(after))
        });
        let removed = self
            .removed
            .iter()
            .map(|entry| audit::deleted(actor, entity, entry.id(), fields(entry)));
        created.chain(updated).chain(removed).collect()
    }
}

fn fields(entry: &Entry) -> Vec<AuditField> {
    let data = entry.data();
    let id = |id: Option<Uuid>| Value::from(id.map(|id| id.to_string()));
    vec![
        AuditField::shown("book_id", entry.book_id().to_string()),
        AuditField::shown("date", data.date.to_string()),
        AuditField::private("description", data.description.as_str()),
        AuditField::shown("category_id", data.category_id.to_string()),
        AuditField::shown("subcategory_id", id(data.subcategory_id)),
        AuditField::shown("payment_method", data.payment_method.as_str()),
        AuditField::shown("account_id", id(data.account_id)),
        AuditField::shown("card_id", id(data.card_id)),
        AuditField::shown("amount_cents", data.amount.cents()),
        AuditField::shown("status", data.status.as_str()),
        AuditField::shown("frequency", data.frequency.as_str()),
        AuditField::private("note", data.note.clone()),
        AuditField::private("external_reference", data.external_reference.clone()),
        AuditField::shown("origin", data.origin.kind().as_str()),
        AuditField::shown("origin_id", id(data.origin.id())),
        AuditField::shown("transfer_id", id(data.transfer_id)),
        AuditField::shown("invoice_payment_id", id(data.invoice_payment_id)),
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::enterprise::entities::EntryData;
    use crate::enterprise::value_objects::EntryGroup;
    use crate::test_support::{Catalog, cents, owner};

    #[test]
    fn each_changed_entry_gets_one_audit_event_with_what_changed() {
        let catalog = Catalog::new();
        let actor = owner(catalog.book.workspace_id);
        let data = EntryData {
            description: "Pagamento a Pessoa Inventada".into(),
            external_reference: Some("Recibo de Pessoa Inventada".into()),
            ..catalog.entry(EntryGroup::Expense)
        };
        let entry = || Entry::new(&catalog.book, data.clone()).unwrap();
        let [created, before, same, removed] = [entry(), entry(), entry(), entry()];
        let after = before
            .changed(
                &catalog.book,
                1,
                EntryData {
                    description: "Pagamento a Outra Pessoa".into(),
                    amount: cents(999),
                    note: Some("texto privado".into()),
                    ..before.data().clone()
                },
            )
            .unwrap();
        let batch = EntryBatch::new(&actor)
            .create([created.clone()])
            .update(before.clone(), after)
            .update(same.clone(), same)
            .remove(removed.clone());

        let events = batch.events().unwrap();
        let summary: Vec<_> = events
            .iter()
            .map(|event| {
                (
                    event.payload["action"].as_str().unwrap(),
                    event.payload["entity_id"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("created", created.id().to_string()),
                ("updated", before.id().to_string()),
                ("deleted", removed.id().to_string()),
            ]
        );
        assert_eq!(
            events[1].payload["changes"],
            json!({
                "description": { "changed": true },
                "amount_cents": [before.data().amount.cents(), 999],
                "note": { "changed": true }
            })
        );
        for event in [&events[0], &events[2]] {
            let changes = &event.payload["changes"];
            assert_eq!(changes["description"], json!({ "changed": true }));
            assert_eq!(changes["external_reference"], json!({ "changed": true }));
            assert_eq!(changes["amount_cents"], before.data().amount.cents());
            assert!(!event.payload.to_string().contains("Pessoa"));
        }
    }

    #[test]
    fn what_an_event_changes_alone_has_no_actor_to_record() {
        let catalog = Catalog::new();
        let entry = Entry::new(&catalog.book, catalog.entry(EntryGroup::Income)).unwrap();
        let batch = EntryBatch::from_event(catalog.book.workspace_id).remove(entry);
        assert_eq!(batch.events().unwrap(), vec![]);
    }
}
