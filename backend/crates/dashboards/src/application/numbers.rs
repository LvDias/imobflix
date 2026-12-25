use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::enterprise::value_objects::{Grouping, Measure, Source, Span};

/// What a card asks, with the dates that its period means today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub source: Source,
    pub measures: Vec<Measure>,
    pub group_by: Option<Grouping>,
    pub span: Option<Span>,
    pub book_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub stage_id: Option<Uuid>,
    pub card_id: Option<Uuid>,
    pub with_pending: bool,
    /// In São Paulo. A month after this one, with nothing recorded, has no value yet.
    pub today: Date,
}

/// Which properties are in the numbers: not always the ones of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counted {
    Account,
    Agency,
    Captured,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    /// One for each measure, of everything, also of what does not fit in `rows`. None: there is no value yet, which is not zero.
    pub totals: Vec<Option<i64>>,
    pub rows: Option<Vec<ReadingRow>>,
    /// Lost deals without the day of the loss, which a period leaves out.
    pub undated: Option<u64>,
    /// Only in properties.
    pub counted: Option<Counted>,
    pub credit_card: Option<CreditCard>,
}

/// As the screen of the cards shows it, in cents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditCard {
    pub name: String,
    pub limit: i64,
    pub available: i64,
    pub invoice: Invoice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Invoice {
    pub closing_on: Date,
    pub due_on: Date,
    pub status: Option<InvoiceStatus>,
    pub pending: i64,
    pub pending_count: i64,
    pub settled: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvoiceStatus {
    Open,
    Closed,
    Late,
    Paid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadingRow {
    /// A month comes as 2026-12.
    pub key: String,
    /// None in a month: this module names it.
    pub name: Option<String>,
    /// As in `totals`, also with None.
    pub values: Vec<Option<i64>>,
}

/// Reads with the calculation and the access of the screen that each number comes from.
#[async_trait]
pub trait NumberReader: Send + Sync {
    /// All of the same source and book, so that one reading serves them. One answer for each ask, in order: none when
    /// this person does not reach only that one.
    async fn read(&self, actor: &Actor, asks: &[Ask])
    -> Result<Vec<Option<Reading>>, UseCaseError>;
}

#[async_trait]
pub trait ReadingLimit: Send + Sync {
    async fn admit(&self, user_id: Uuid) -> Result<(), UseCaseError>;
}
