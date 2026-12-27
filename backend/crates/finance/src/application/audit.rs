use serde_json::{Value, json};
use shared_kernel::{
    Actor, AuditAction, AuditChanges, AuditEntry, FINANCE_ENTITY_PREFIX, OutboxEvent, UseCaseError,
};
use uuid::Uuid;

use crate::enterprise::value_objects::text_enum;

text_enum!(FinanceEntity {
    Book = "book",
    BookAccess = "book_access",
    Account = "account",
    AccountBalance = "account_balance",
    AccountMove = "account_move",
    Card = "card",
    Category = "category",
    Subcategory = "subcategory",
    OpeningBalance = "opening_balance",
    Entry = "entry",
    Transfer = "transfer",
    InvoicePayment = "invoice_payment",
    RecurringCharge = "recurring_charge",
    Budget = "budget",
    ReserveGoal = "reserve_goal",
    CardDebt = "card_debt",
    Loan = "loan",
    Asset = "asset",
    StatementImport = "statement_import",
    Commission = "commission",
    RentalFee = "rental_fee",
});

#[derive(Clone, PartialEq)]
pub struct AuditField {
    name: &'static str,
    value: Value,
    private: bool,
}

impl AuditField {
    pub fn shown(name: &'static str, value: impl Into<Value>) -> Self {
        Self {
            name,
            value: value.into(),
            private: false,
        }
    }

    pub fn private(name: &'static str, value: impl Into<Value>) -> Self {
        Self {
            name,
            value: value.into(),
            private: true,
        }
    }
}

pub fn created(
    actor: &Actor,
    entity: FinanceEntity,
    id: Uuid,
    fields: Vec<AuditField>,
) -> Result<OutboxEvent, UseCaseError> {
    record(actor, AuditAction::Created, entity, id, present(fields))
}

pub fn updated(
    actor: &Actor,
    entity: FinanceEntity,
    id: Uuid,
    before: Vec<AuditField>,
    after: Vec<AuditField>,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = before
        .into_iter()
        .zip(after)
        .filter(|(before, after)| before != after)
        .fold(AuditChanges::new(), |changes, (before, after)| {
            if after.private {
                changes.changed(after.name)
            } else {
                changes.value(after.name, json!([before.value, after.value]))
            }
        });
    record(actor, AuditAction::Updated, entity, id, changes)
}

pub fn deleted(
    actor: &Actor,
    entity: FinanceEntity,
    id: Uuid,
    fields: Vec<AuditField>,
) -> Result<OutboxEvent, UseCaseError> {
    record(actor, AuditAction::Deleted, entity, id, present(fields))
}

pub fn revealed(
    actor: &Actor,
    entity: FinanceEntity,
    id: Uuid,
    field: &'static str,
) -> Result<OutboxEvent, UseCaseError> {
    let changes = AuditChanges::new().value("field", field);
    record(actor, AuditAction::Revealed, entity, id, changes)
}

fn present(fields: Vec<AuditField>) -> AuditChanges {
    fields
        .into_iter()
        .filter(|field| !field.value.is_null())
        .fold(AuditChanges::new(), |changes, field| {
            if field.private {
                changes.changed(field.name)
            } else {
                changes.value(field.name, field.value)
            }
        })
}

fn record(
    actor: &Actor,
    action: AuditAction,
    entity: FinanceEntity,
    id: Uuid,
    changes: AuditChanges,
) -> Result<OutboxEvent, UseCaseError> {
    let entity = format!("{FINANCE_ENTITY_PREFIX}{}", entity.as_str());
    AuditEntry::new(actor, action, &entity, id, changes).into_event(actor.workspace_id())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::owner;

    #[test]
    fn every_entity_and_action_is_a_finance_record_of_the_actors_workspace() {
        let actor = owner(Uuid::now_v7());
        let id = Uuid::now_v7();
        for entity in FinanceEntity::ALL {
            for (action, event) in [
                ("created", created(&actor, *entity, id, vec![])),
                ("updated", updated(&actor, *entity, id, vec![], vec![])),
                ("deleted", deleted(&actor, *entity, id, vec![])),
                ("revealed", revealed(&actor, *entity, id, "field")),
            ] {
                let event = event.unwrap();
                let entry = AuditEntry::from_event(&event).unwrap();
                assert_eq!(entry.entity, format!("finance.{}", entity.as_str()));
                assert!(entry.entity.starts_with(FINANCE_ENTITY_PREFIX));
                assert_eq!(entry.action, action);
                assert_eq!(entry.actor_id, actor.user_id());
                assert_eq!(event.workspace_id, actor.workspace_id());
            }
        }
    }

    #[test]
    fn records_only_what_changed_and_never_the_text_of_a_private_field() {
        let actor = owner(Uuid::now_v7());
        let fields = |amount: i64, note: &str| {
            vec![
                AuditField::shown("amount_cents", amount),
                AuditField::shown("card_id", Value::Null),
                AuditField::private("note", note),
            ]
        };
        let id = Uuid::now_v7();
        let created = created(&actor, FinanceEntity::Entry, id, fields(10, "segredo")).unwrap();
        assert_eq!(
            created.payload["changes"],
            json!({ "amount_cents": 10, "note": { "changed": true } })
        );
        let updated = updated(
            &actor,
            FinanceEntity::Entry,
            id,
            fields(10, "segredo"),
            fields(12, "segredo"),
        )
        .unwrap();
        assert_eq!(
            updated.payload["changes"],
            json!({ "amount_cents": [10, 12] })
        );
    }
}
