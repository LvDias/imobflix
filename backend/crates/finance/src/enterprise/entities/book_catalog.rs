use uuid::Uuid;

use super::{Account, BookRecord, BookRecordData, Card, Category, Subcategory};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookCatalog {
    pub workspace_id: Uuid,
    pub book_id: Uuid,
    pub categories: Vec<Category>,
    pub subcategories: Vec<Subcategory>,
    pub accounts: Vec<Account>,
    pub cards: Vec<Card>,
}

impl BookCatalog {
    pub fn category(&self, id: Uuid) -> Option<&Category> {
        self.find(&self.categories, id)
    }

    pub fn subcategory(&self, id: Uuid) -> Option<&Subcategory> {
        self.find(&self.subcategories, id)
    }

    pub fn account(&self, id: Uuid) -> Option<&Account> {
        self.find(&self.accounts, id)
    }

    pub fn card(&self, id: Uuid) -> Option<&Card> {
        self.find(&self.cards, id)
    }

    fn find<'a, D: BookRecordData>(
        &self,
        records: &'a [BookRecord<D>],
        id: Uuid,
    ) -> Option<&'a BookRecord<D>> {
        records.iter().find(|record| {
            record.id() == id
                && record.book_id() == self.book_id
                && record.workspace_id() == self.workspace_id
        })
    }
}
