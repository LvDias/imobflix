use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{BookRecord, BookRecordData};
use crate::enterprise::value_objects::{Amount, MonthlyRate, text};

pub type CardDebt = BookRecord<CardDebtData>;

#[derive(Clone, PartialEq, Eq)]
pub struct CardDebtData {
    pub name: String,
    pub balance: Amount,
    pub monthly_rate: MonthlyRate,
    pub monthly_payment: Amount,
    pub card_id: Option<Uuid>,
    pub external_reference: Option<String>,
}

impl BookRecordData for CardDebtData {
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
