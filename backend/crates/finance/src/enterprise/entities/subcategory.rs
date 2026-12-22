use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::{BookRecord, BookRecordData};
use crate::enterprise::value_objects::text;

pub type Subcategory = BookRecord<SubcategoryData>;

#[derive(Clone, PartialEq, Eq)]
pub struct SubcategoryData {
    pub category_id: Option<Uuid>,
    pub name: String,
}

impl BookRecordData for SubcategoryData {
    fn validated(self) -> Result<Self, UseCaseError> {
        Ok(Self {
            name: text::required("name", &self.name, text::NAME_MAX)?,
            ..self
        })
    }
}
