use shared_kernel::UseCaseError;
use time::Date;

use super::{BookRecord, BookRecordData};
use crate::enterprise::value_objects::{Amount, AssetKind, Month, text};

pub type Asset = BookRecord<AssetData>;

#[derive(Clone, PartialEq, Eq)]
pub struct AssetData {
    pub name: String,
    pub kind: AssetKind,
    pub value: Amount,
    pub valued_on: Date,
    pub note: Option<String>,
    pub external_reference: Option<String>,
}

impl BookRecordData for AssetData {
    fn validated(self) -> Result<Self, UseCaseError> {
        if !Month::YEARS.contains(&self.valued_on.year()) {
            return Err(UseCaseError::validation(
                "valued_on",
                "Informe uma data válida.",
            ));
        }
        Ok(Self {
            name: text::required("name", &self.name, text::NAME_MAX)?,
            note: text::note(self.note.as_deref())?,
            external_reference: text::external_reference(self.external_reference.as_deref())?,
            ..self
        })
    }
}
