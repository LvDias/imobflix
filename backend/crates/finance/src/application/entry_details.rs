use shared_kernel::UseCaseError;

use crate::enterprise::entities::{
    BookCatalog, BookRecord, BookRecordData, Entry, EntryData, EntryRecord,
};

const HIDDEN_TRANSFER: &str = "Transferência com outro livro";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryDetails {
    pub entry: Entry,
    pub category: String,
    pub subcategory: Option<String>,
    pub account: Option<String>,
    pub card: Option<String>,
    pub is_linked: bool,
    pub has_hidden_side: bool,
}

impl EntryDetails {
    pub fn new(
        catalog: &BookCatalog,
        entry: Entry,
        has_hidden_side: bool,
    ) -> Result<Self, UseCaseError> {
        let data = entry.data();
        Ok(Self {
            category: name(catalog.category(data.category_id), |data| &data.name)?,
            subcategory: data
                .subcategory_id
                .map(|id| name(catalog.subcategory(id), |data| &data.name))
                .transpose()?,
            account: data
                .account_id
                .map(|id| name(catalog.account(id), |data| &data.name))
                .transpose()?,
            card: data
                .card_id
                .map(|id| name(catalog.card(id), |data| &data.name))
                .transpose()?,
            is_linked: entry.is_linked(),
            has_hidden_side,
            entry: if has_hidden_side {
                without_other_side(&entry)
            } else {
                entry
            },
        })
    }
}

fn name<D: BookRecordData>(
    record: Option<&BookRecord<D>>,
    name: fn(&D) -> &String,
) -> Result<String, UseCaseError> {
    record
        .map(|record| name(record.data()).clone())
        .ok_or_else(|| UseCaseError::Internal("entry reference without a record".into()))
}

fn without_other_side(entry: &Entry) -> Entry {
    Entry::restore(EntryRecord {
        id: entry.id(),
        workspace_id: entry.workspace_id(),
        book_id: entry.book_id(),
        group: entry.group(),
        installment: entry.installment(),
        version: entry.version(),
        data: EntryData {
            description: HIDDEN_TRANSFER.into(),
            note: None,
            external_reference: None,
            transfer_id: None,
            ..entry.data().clone()
        },
    })
}
