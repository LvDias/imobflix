use shared_kernel::UseCaseError;

use super::{BookRecord, BookRecordData};
use crate::enterprise::value_objects::{LastDigits, text};

pub type Account = BookRecord<AccountData>;

#[derive(Clone, PartialEq, Eq)]
pub struct AccountData {
    pub name: String,
    pub bank: Option<String>,
    pub last_digits: Option<LastDigits>,
}

impl BookRecordData for AccountData {
    fn validated(self) -> Result<Self, UseCaseError> {
        Ok(Self {
            name: text::required("name", &self.name, text::NAME_MAX)?,
            bank: text::optional("bank", self.bank.as_deref(), text::NAME_MAX)?,
            ..self
        })
    }
}
