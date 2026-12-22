pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Map, Value};

use crate::application::audit::AuditField;
use crate::enterprise::entities::Budget;
use crate::enterprise::value_objects::Amount;

fn audit_fields(budget: &Budget, compared: Option<&Budget>) -> Vec<AuditField> {
    let data = budget.data();
    let amounts: Map<String, Value> = data
        .amounts
        .iter()
        .filter(|&(month, amount)| {
            compared.and_then(|other| other.data().amounts.get(month)) != Some(amount)
        })
        .map(|(month, amount)| {
            let month = format!("{}-{:02}", month.year(), month.number());
            (month, amount.map(Amount::cents).into())
        })
        .collect();
    vec![
        AuditField::shown("book_id", budget.book_id().to_string()),
        AuditField::shown("category_id", data.category_id.to_string()),
        AuditField::shown("amounts_cents", amounts),
        AuditField::private("external_reference", data.external_reference.clone()),
    ]
}

#[cfg(test)]
mod scene;
