use shared_kernel::UseCaseError;

use super::{BookRecord, BookRecordData};
use crate::enterprise::value_objects::{Amount, BillingDay, LastDigits, text};

pub type Card = BookRecord<CardData>;

#[derive(Clone, PartialEq, Eq)]
pub struct CardData {
    pub name: String,
    pub limit: Amount,
    pub closing_day: BillingDay,
    pub due_day: BillingDay,
    pub last_digits: Option<LastDigits>,
    pub external_reference: Option<String>,
}

impl BookRecordData for CardData {
    fn validated(self) -> Result<Self, UseCaseError> {
        Ok(Self {
            name: text::required("name", &self.name, text::NAME_MAX)?,
            external_reference: text::optional(
                "external_reference",
                self.external_reference.as_deref(),
                text::EXTERNAL_REFERENCE_MAX,
            )?,
            ..self
        })
    }
}
