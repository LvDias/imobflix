pub mod confirm;
pub mod list;
pub mod partner;
pub mod register;
pub mod reopen;
pub mod review;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde_json::Value;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::audit::{self, AuditField, FinanceEntity};
use crate::application::book_access::{BookAccess, MANAGE_PERMISSION};
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::{DealDirectory, DealName};
use crate::application::repositories::traits::{
    CommissionChange, CommissionRepository, EntryListRepository, EntryRepository,
};
use crate::enterprise::entities::{Book, Commission, CommissionTotals, Entry};
use crate::enterprise::value_objects::{Amount, BookKind, CommissionStatus, EntryOrigin};

const TITLE_MAX: usize = 150;

#[derive(Clone)]
pub struct CommissionDetails {
    pub commission: Commission,
    pub deal: Option<DealName>,
    pub book: Option<Book>,
    pub totals: CommissionTotals,
    /// The expense with what the partner has to receive.
    pub share: Option<Entry>,
    pub has_other_issue: bool,
}

#[derive(Clone)]
pub struct CommissionDesk {
    book_access: BookAccess,
    entry_repository: Arc<dyn EntryRepository>,
    entry_list_repository: Arc<dyn EntryListRepository>,
    commission_repository: Arc<dyn CommissionRepository>,
    deals: Option<Arc<dyn DealDirectory>>,
}

impl CommissionDesk {
    pub fn new(
        book_access: BookAccess,
        entry_repository: Arc<dyn EntryRepository>,
        entry_list_repository: Arc<dyn EntryListRepository>,
        commission_repository: Arc<dyn CommissionRepository>,
        deals: Option<Arc<dyn DealDirectory>>,
    ) -> Self {
        Self {
            book_access,
            entry_repository,
            entry_list_repository,
            commission_repository,
            deals,
        }
    }

    async fn business_books(&self, actor: &Actor) -> Result<Vec<Book>, UseCaseError> {
        let mut books = self.book_access.list(actor).await?;
        books.retain(|book| book.kind() == BookKind::Business);
        if books.is_empty() {
            actor.require(MANAGE_PERMISSION)?;
        }
        Ok(books)
    }

    async fn find(&self, actor: &Actor, id: Uuid) -> Result<(Commission, Vec<Book>), UseCaseError> {
        let books = self.business_books(actor).await?;
        let commission = self
            .commission_repository
            .find(actor.workspace_id(), id)
            .await?
            .filter(|commission| {
                let book_id = commission.record().book_id;
                book_id.is_none_or(|id| books.iter().any(|book| book.id() == id))
            })
            .ok_or(UseCaseError::NotFound("commission"))?;
        Ok((commission, books))
    }

    async fn read(&self, actor: &Actor, id: Uuid) -> Result<CommissionDetails, UseCaseError> {
        let (commission, books) = self.find(actor, id).await?;
        self.details(actor, &books, vec![commission])
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("commission"))
    }

    async fn deal_names(&self, actor: &Actor, deal_ids: &[Uuid]) -> HashMap<Uuid, DealName> {
        let Some(deals) = &self.deals else {
            return HashMap::new();
        };
        let names = deals.names(actor, deal_ids).await.unwrap_or_else(|error| {
            tracing::error!(%error, "deals of the commissions were not read");
            Vec::new()
        });
        names.into_iter().map(|name| (name.deal_id, name)).collect()
    }

    async fn description(&self, actor: &Actor, commission: &Commission, what: &str) -> String {
        let deal = &commission.record().deal;
        let mut names = self.deal_names(actor, &[deal.deal_id]).await;
        let title = names
            .remove(&deal.deal_id)
            .and_then(|name| name.property_title);
        match title {
            Some(title) => {
                let title: String = title.chars().take(TITLE_MAX).collect();
                format!("{what}: {title}")
            }
            None => {
                let (year, month, day) = deal.closed_on.to_calendar_date();
                let month = u8::from(month);
                format!("{what} do negócio fechado em {day:02}/{month:02}/{year}")
            }
        }
    }

    async fn details(
        &self,
        actor: &Actor,
        books: &[Book],
        commissions: Vec<Commission>,
    ) -> Result<Vec<CommissionDetails>, UseCaseError> {
        if commissions.is_empty() {
            return Ok(Vec::new());
        }
        let workspace_id = actor.workspace_id();
        let ids: Vec<Uuid> = commissions.iter().map(|found| found.record().id).collect();
        let deal_ids: Vec<Uuid> = commissions
            .iter()
            .map(|found| found.record().deal.deal_id)
            .collect();
        let book_ids: Vec<Uuid> = books.iter().map(Book::id).collect();
        let names = self.deal_names(actor, &deal_ids).await;
        let entries = self
            .commission_repository
            .entries_of(workspace_id, &ids)
            .await?;
        let with_issue: HashSet<Uuid> = self
            .commission_repository
            .deals_with_issue(workspace_id, &book_ids, &deal_ids)
            .await?
            .into_iter()
            .collect();
        Ok(commissions
            .into_iter()
            .map(|commission| {
                let record = commission.record();
                let origin = EntryOrigin::Commission(record.id);
                let own = entries.iter().filter(|entry| entry.data().origin == origin);
                let share = EntryOrigin::CommissionShare(record.id);
                let share = entries.iter().find(|entry| entry.data().origin == share);
                CommissionDetails {
                    deal: names.get(&record.deal.deal_id).cloned(),
                    book: books
                        .iter()
                        .find(|book| Some(book.id()) == record.book_id)
                        .cloned(),
                    totals: CommissionTotals::of(own),
                    share: share.cloned(),
                    has_other_issue: record.status == CommissionStatus::ToReview
                        && with_issue.contains(&record.deal.deal_id),
                    commission,
                }
            })
            .collect())
    }

    async fn save(
        &self,
        actor: &Actor,
        before: &Commission,
        after: &Commission,
        batch: &EntryBatch,
        action: Option<&Action>,
    ) -> Result<(), UseCaseError> {
        let (fields, changed) = (audit_fields(before), audit_fields(after));
        // Passing the share on changes only its entry, which has a record of its own.
        let event = (fields != changed)
            .then(|| {
                let id = before.record().id;
                audit::updated(actor, FinanceEntity::Commission, id, fields, changed)
            })
            .transpose()?;
        self.commission_repository
            .save(&CommissionChange {
                before,
                after,
                batch,
                action,
                event: event.as_ref(),
            })
            .await
    }
}

fn audit_fields(commission: &Commission) -> Vec<AuditField> {
    let record = commission.record();
    let partner = record.partner.as_ref();
    vec![
        AuditField::shown("status", record.status.as_str()),
        AuditField::shown(
            "book_id",
            Value::from(record.book_id.map(|id| id.to_string())),
        ),
        AuditField::shown("amount_cents", record.amount.map(Amount::cents)),
        AuditField::private("partner_name", partner.map(|partner| partner.name.as_str())),
        AuditField::private(
            "partner_creci",
            partner.map(|partner| partner.creci.as_str()),
        ),
        AuditField::private(
            "partner_creci_state",
            partner.map(|partner| partner.creci_state.as_str()),
        ),
        AuditField::shown(
            "partner_percentage",
            partner
                .and_then(|partner| partner.percentage)
                .map(|percentage| percentage.normalize().to_string()),
        ),
        AuditField::shown(
            "partner_share_cents",
            partner.map(|partner| partner.share.cents()),
        ),
    ]
}

#[cfg(test)]
mod scene;
