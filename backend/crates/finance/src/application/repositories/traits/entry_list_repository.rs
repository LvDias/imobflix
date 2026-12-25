use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::action::Action;
use crate::enterprise::entities::{Entry, Installment};
use crate::enterprise::value_objects::{EntryGroup, EntryStatus, PaymentMethod};

#[derive(Clone)]
pub struct EntryFilter {
    pub first_day: Date,
    pub last_day: Date,
    pub groups: Vec<EntryGroup>,
    pub statuses: Vec<EntryStatus>,
    pub category_id: Option<Uuid>,
    pub subcategory_id: Option<Uuid>,
    pub payment_method: Option<PaymentMethod>,
    pub account_id: Option<Uuid>,
    pub card_id: Option<Uuid>,
    pub commission_id: Option<Uuid>,
    /// Only the installments of a commission that a line of this account may be.
    pub awaited_in: Option<Uuid>,
    pub search: Option<EntrySearch>,
}

#[derive(Clone)]
pub struct EntrySearch {
    pub text: String,
    pub visible_books: Vec<Uuid>,
}

#[derive(Debug)]
pub struct EntryPage {
    pub entries: Vec<Entry>,
    pub total: u64,
    pub counted_totals: Vec<(EntryGroup, i64)>,
}

#[async_trait]
pub trait EntryListRepository: Send + Sync {
    async fn registered_by(&self, action: &Action) -> Result<Option<Vec<Uuid>>, UseCaseError>;

    async fn list(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        filter: &EntryFilter,
        page: PageRequest,
    ) -> Result<EntryPage, UseCaseError>;

    async fn installments_from(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        first: Installment,
    ) -> Result<Vec<Entry>, UseCaseError>;

    async fn transfers_with_hidden_side(
        &self,
        workspace_id: Uuid,
        visible_books: &[Uuid],
        transfer_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError>;
}
