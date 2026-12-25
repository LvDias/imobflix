pub mod get_cash_flow;
pub mod get_numbers;
pub mod get_summary;
pub mod list_opening_balances;
pub mod remove_opening_balance;
pub mod set_opening_balance;

use serde_json::Value;

use crate::application::audit::AuditField;
use crate::enterprise::entities::OpeningBalance;

fn audit_fields(opening: &OpeningBalance) -> Vec<AuditField> {
    vec![
        AuditField::shown("book_id", opening.book_id().to_string()),
        AuditField::shown("year", Value::from(opening.data().year)),
        AuditField::shown("amount_cents", opening.data().amount_cents),
    ]
}

#[cfg(test)]
mod test_scene;
