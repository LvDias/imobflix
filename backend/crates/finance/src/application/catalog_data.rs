use serde_json::Value;
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::audit::{AuditField, FinanceEntity};
use crate::enterprise::entities::{
    AccountData, BookCatalog, BookRecord, BookRecordData, CardData, CategoryData, SubcategoryData,
};
use crate::enterprise::value_objects::{LastDigits, Risk};

pub trait CatalogData: BookRecordData + Clone + PartialEq + Send + Sync + 'static {
    const ENTITY: FinanceEntity;

    fn records(catalog: &BookCatalog) -> &[BookRecord<Self>];

    fn audit_fields(&self) -> Vec<AuditField>;

    fn check_references(&self, _catalog: &BookCatalog) -> Result<(), UseCaseError> {
        Ok(())
    }
}

pub fn active<D: CatalogData>(
    catalog: &BookCatalog,
    id: Uuid,
) -> Result<&BookRecord<D>, UseCaseError> {
    D::records(catalog)
        .iter()
        .find(|record| record.id() == id && !record.is_removed())
        .ok_or(UseCaseError::NotFound(D::ENTITY.as_str()))
}

pub fn audit_fields<D: CatalogData>(record: &BookRecord<D>) -> Vec<AuditField> {
    let mut fields = vec![AuditField::shown("book_id", record.book_id().to_string())];
    fields.extend(record.data().audit_fields());
    fields
}

fn last_digits(digits: Option<&LastDigits>) -> AuditField {
    AuditField::private("last_digits", digits.map(LastDigits::as_str))
}

impl CatalogData for CategoryData {
    const ENTITY: FinanceEntity = FinanceEntity::Category;

    fn records(catalog: &BookCatalog) -> &[BookRecord<Self>] {
        &catalog.categories
    }

    fn audit_fields(&self) -> Vec<AuditField> {
        vec![
            AuditField::private("name", self.name.as_str()),
            AuditField::shown("group", self.group.as_str()),
            AuditField::shown("risk", self.risk.map(Risk::as_str)),
            AuditField::private("external_reference", self.external_reference.clone()),
        ]
    }
}

impl CatalogData for SubcategoryData {
    const ENTITY: FinanceEntity = FinanceEntity::Subcategory;

    fn records(catalog: &BookCatalog) -> &[BookRecord<Self>] {
        &catalog.subcategories
    }

    fn audit_fields(&self) -> Vec<AuditField> {
        let category_id = Value::from(self.category_id.map(|id| id.to_string()));
        vec![
            AuditField::private("name", self.name.as_str()),
            AuditField::shown("category_id", category_id),
        ]
    }

    fn check_references(&self, catalog: &BookCatalog) -> Result<(), UseCaseError> {
        let Some(id) = self.category_id else {
            return Ok(());
        };
        catalog
            .category(id)
            .filter(|category| !category.is_removed())
            .map(|_| ())
            .ok_or_else(|| {
                UseCaseError::validation("category", "Escolha uma categoria deste livro.")
            })
    }
}

impl CatalogData for AccountData {
    const ENTITY: FinanceEntity = FinanceEntity::Account;

    fn records(catalog: &BookCatalog) -> &[BookRecord<Self>] {
        &catalog.accounts
    }

    fn audit_fields(&self) -> Vec<AuditField> {
        vec![
            AuditField::private("name", self.name.as_str()),
            AuditField::private("bank", self.bank.clone()),
            last_digits(self.last_digits.as_ref()),
        ]
    }
}

impl CatalogData for CardData {
    const ENTITY: FinanceEntity = FinanceEntity::Card;

    fn records(catalog: &BookCatalog) -> &[BookRecord<Self>] {
        &catalog.cards
    }

    fn audit_fields(&self) -> Vec<AuditField> {
        vec![
            AuditField::private("name", self.name.as_str()),
            AuditField::shown("limit_cents", self.limit.cents()),
            AuditField::shown("closing_day", self.closing_day.get()),
            AuditField::shown("due_day", self.due_day.get()),
            last_digits(self.last_digits.as_ref()),
            AuditField::private("external_reference", self.external_reference.clone()),
        ]
    }
}
