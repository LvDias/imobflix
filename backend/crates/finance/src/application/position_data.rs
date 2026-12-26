use serde_json::Value;
use uuid::Uuid;

use super::audit::{AuditField, FinanceEntity};
use crate::enterprise::entities::{AssetData, BookRecord, BookRecordData, CardDebtData, LoanData};

pub trait PositionData: BookRecordData + Clone + PartialEq + Send + Sync + 'static {
    const ENTITY: FinanceEntity;
    const REGISTER: &'static str;

    fn audit_fields(&self) -> Vec<AuditField>;

    fn changed_from(self, before: &Self) -> Self;

    fn card_id(&self) -> Option<Uuid> {
        None
    }
}

pub fn audit_fields<D: PositionData>(record: &BookRecord<D>) -> Vec<AuditField> {
    let mut fields = vec![AuditField::shown("book_id", record.book_id().to_string())];
    fields.extend(record.data().audit_fields());
    fields
}

impl PositionData for CardDebtData {
    const ENTITY: FinanceEntity = FinanceEntity::CardDebt;
    const REGISTER: &'static str = "card_debt.register";

    fn audit_fields(&self) -> Vec<AuditField> {
        let card_id = Value::from(self.card_id.map(|id| id.to_string()));
        vec![
            AuditField::private("name", self.name.as_str()),
            AuditField::shown("balance_cents", self.balance.cents()),
            AuditField::shown("monthly_rate", self.monthly_rate.to_string()),
            AuditField::shown("monthly_payment_cents", self.monthly_payment.cents()),
            AuditField::shown("card_id", card_id),
            AuditField::private("external_reference", self.external_reference.clone()),
        ]
    }

    fn changed_from(self, before: &Self) -> Self {
        Self {
            external_reference: before.external_reference.clone(),
            ..self
        }
    }

    fn card_id(&self) -> Option<Uuid> {
        self.card_id
    }
}

impl PositionData for LoanData {
    const ENTITY: FinanceEntity = FinanceEntity::Loan;
    const REGISTER: &'static str = "loan.register";

    fn audit_fields(&self) -> Vec<AuditField> {
        let monthly_rate = self.monthly_rate.map(|rate| rate.to_string());
        vec![
            AuditField::private("name", self.name.as_str()),
            AuditField::shown("installment_cents", self.installment.cents()),
            AuditField::shown("total_installments", self.total_installments),
            AuditField::shown("paid_installments", self.paid_installments),
            AuditField::shown("next_due_on", self.next_due_on.to_string()),
            AuditField::shown("due_day", self.due_day().get()),
            AuditField::shown("monthly_rate", monthly_rate),
            AuditField::private("external_reference", self.external_reference.clone()),
        ]
    }

    fn changed_from(self, before: &Self) -> Self {
        let kept = before
            .due_day
            .filter(|_| self.next_due_on == before.next_due_on);
        Self {
            due_day: self.due_day.or(kept),
            external_reference: before.external_reference.clone(),
            ..self
        }
    }
}

impl PositionData for AssetData {
    const ENTITY: FinanceEntity = FinanceEntity::Asset;
    const REGISTER: &'static str = "asset.register";

    fn audit_fields(&self) -> Vec<AuditField> {
        vec![
            AuditField::private("name", self.name.as_str()),
            AuditField::shown("kind", self.kind.as_str()),
            AuditField::shown("value_cents", self.value.cents()),
            AuditField::shown("valued_on", self.valued_on.to_string()),
            AuditField::private("note", self.note.clone()),
            AuditField::private("external_reference", self.external_reference.clone()),
        ]
    }

    fn changed_from(self, before: &Self) -> Self {
        Self {
            external_reference: before.external_reference.clone(),
            ..self
        }
    }
}
