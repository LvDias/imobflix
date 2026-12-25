use std::sync::Arc;

use rust_decimal::Decimal;
use shared_kernel::{Actor, PageRequest, UseCaseError};
use time::OffsetDateTime;
use time::macros::{date, datetime};
use uuid::Uuid;

use super::confirm::{
    ConfirmCommissionRequest, ConfirmCommissionResponse, ConfirmCommissionUseCase, Installments,
};
use super::list::{CommissionView, ListCommissionsRequest, ListCommissionsUseCase};
use super::register::{RegisterCommissionRequest, RegisterCommissionUseCase};
use super::reopen::ReopenCommissionUseCase;
use super::review::{ReviewCommissionRequest, ReviewCommissionUseCase, ReviewStep};
use super::{CommissionDesk, CommissionDetails};
use crate::application::book_access::{ACCESS_PERMISSION, BookAccess};
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::{DealName, InMemoryDealDirectory, InMemoryFinanceMembers};
use crate::application::repositories::fakes::{
    InMemoryBookRepository, InMemoryCommissionRepository, InMemoryEntryRepository,
};
use crate::application::repositories::traits::{DealReopening, EntryRepository};
use crate::enterprise::entities::{Book, ClosedDeal, Commission, EntryData};
use crate::enterprise::value_objects::{BookKind, EntryGroup, EntryStatus};
use crate::test_support::{Catalog, actor, cents, member, owner};

pub const NOW: OffsetDateTime = datetime!(2026-12-23 12:00 UTC);

pub struct Visitor {
    pub actor: Actor,
    pub waiting: u16,
    pub confirmed: u16,
    pub confirms: u16,
}

pub struct Scene {
    pub desk: CommissionDesk,
    pub entries: Arc<InMemoryEntryRepository>,
    pub commissions: Arc<InMemoryCommissionRepository>,
    pub deals: Arc<InMemoryDealDirectory>,
    pub catalog: Catalog,
    pub personal: Catalog,
    pub owner: Actor,
    pub company_member: Actor,
    branch_member: Actor,
    personal_member: Actor,
}

impl Scene {
    pub fn new() -> Self {
        let owner = owner(Uuid::now_v7());
        let workspace_id = owner.workspace_id();
        let books = Arc::new(InMemoryBookRepository::default());
        let members = Arc::new(InMemoryFinanceMembers::default());
        let mut people = Vec::new();
        let [
            (catalog, company_member),
            (_, branch_member),
            (personal, personal_member),
        ] = [
            ("Empresa", BookKind::Business),
            ("Filial", BookKind::Business),
            ("Pessoal", BookKind::Personal),
        ]
        .map(|(name, kind)| {
            let book = Book::new(workspace_id, name, kind).unwrap();
            books.insert(book.clone());
            let actor = actor(workspace_id, &[ACCESS_PERMISSION]);
            let person = member(actor.user_id());
            books.grant(book.id(), person.id);
            people.push(person);
            (Catalog::for_book(workspace_id, book.id()), actor)
        });
        members.set(workspace_id, people);
        let entries = Arc::new(InMemoryEntryRepository::with([
            catalog.book.clone(),
            personal.book.clone(),
        ]));
        let commissions = Arc::new(InMemoryCommissionRepository::new(entries.clone()));
        let deals = Arc::new(InMemoryDealDirectory::default());
        Self {
            desk: CommissionDesk::new(
                BookAccess::new(books, members),
                entries.clone(),
                entries.clone(),
                commissions.clone(),
                Some(deals.clone()),
            ),
            entries,
            commissions,
            deals,
            catalog,
            personal,
            owner,
            company_member,
            branch_member,
            personal_member,
        }
    }

    pub fn visitors(&self) -> Vec<Visitor> {
        let workspace_id = self.owner.workspace_id();
        [
            (self.owner.clone(), [200, 409, 200]),
            (self.company_member.clone(), [200, 409, 200]),
            (self.branch_member.clone(), [200, 404, 404]),
            (self.personal_member.clone(), [403, 403, 404]),
            (owner(Uuid::now_v7()), [404, 404, 404]),
            (actor(workspace_id, &["finance:manage"]), [403, 403, 403]),
        ]
        .into_iter()
        .map(|(actor, [waiting, confirmed, confirms])| Visitor {
            actor,
            waiting,
            confirmed,
            confirms,
        })
        .collect()
    }

    pub fn seller(&self) -> Actor {
        let permissions = [ACCESS_PERMISSION, "finance:manage", "customer:read"];
        actor(self.owner.workspace_id(), &permissions)
    }

    pub fn name_deal(&self, deal: &ClosedDeal) {
        self.title_deal(deal, "Casa Inventada");
    }

    pub fn title_deal(&self, deal: &ClosedDeal, title: &str) {
        self.deals.insert(DealName {
            deal_id: deal.deal_id,
            property_title: Some(title.into()),
            buyer_name: Some("Cliente Inventado".into()),
            can_open: true,
        });
    }

    pub async fn deliver(&self, deal: &ClosedDeal) {
        RegisterCommissionUseCase::new(self.commissions.clone())
            .handle(RegisterCommissionRequest {
                workspace_id: self.owner.workspace_id(),
                deal: deal.clone(),
            })
            .await
            .unwrap();
    }

    pub async fn close(&self, deal: &ClosedDeal) -> Uuid {
        self.deliver(deal).await;
        let commissions = self.commissions.commissions();
        commissions.last().unwrap().record().id
    }

    pub async fn reopen(&self, deal: &ClosedDeal) -> Result<(), UseCaseError> {
        ReopenCommissionUseCase::new(self.entries.clone(), self.commissions.clone())
            .handle(DealReopening {
                workspace_id: self.owner.workspace_id(),
                deal_id: deal.deal_id,
                closing_id: deal.closing_id,
                reopened_at: NOW,
            })
            .await
    }

    pub fn commission(&self, id: Uuid) -> Commission {
        let mut commissions = self.commissions.commissions();
        commissions.retain(|commission| commission.record().id == id);
        commissions.remove(0)
    }

    pub fn confirmation(&self, id: Uuid, count: u16) -> ConfirmCommissionRequest {
        ConfirmCommissionRequest {
            id,
            book_id: self.catalog.book.book_id,
            category_id: self.catalog.category(EntryGroup::Income),
            amount: cents(self.commission(id).record().deal.fee),
            installments: Installments::Equal {
                first_date: date!(2026 - 10 - 31),
                count,
            },
            accepts_difference: false,
            similar_income_id: None,
            now: NOW,
        }
    }

    pub async fn confirm(&self, id: Uuid, count: u16) -> Result<CommissionDetails, UseCaseError> {
        ConfirmCommissionUseCase::new(self.desk.clone())
            .handle(&self.owner, self.confirmation(id, count))
            .await
            .map(confirmed)
    }

    pub async fn review(
        &self,
        id: Uuid,
        step: ReviewStep,
    ) -> Result<CommissionDetails, UseCaseError> {
        ReviewCommissionUseCase::new(self.desk.clone())
            .handle(&self.owner, ReviewCommissionRequest { id, step, now: NOW })
            .await
            .map(|response| response.data)
    }

    pub async fn list_to_review(&self) -> Vec<CommissionDetails> {
        ListCommissionsUseCase::new(self.desk.clone())
            .handle(
                &self.owner,
                ListCommissionsRequest {
                    view: CommissionView::ToReview,
                    page: PageRequest::default(),
                },
            )
            .await
            .unwrap()
            .data
    }

    pub async fn change_entry(&self, index: usize, status: EntryStatus, transfer_id: Option<Uuid>) {
        let entry = self.entries.entries().remove(index);
        let data = EntryData {
            status,
            transfer_id,
            ..entry.data().clone()
        };
        let after = entry
            .changed(&self.catalog.book, entry.version(), data)
            .unwrap();
        let batch = EntryBatch::new(&self.owner).update(entry, after);
        self.entries.save(&batch).await.unwrap();
    }
}

pub fn closed_deal(fee: i64) -> ClosedDeal {
    ClosedDeal {
        deal_id: Uuid::now_v7(),
        closing_id: Uuid::now_v7(),
        closed_on: date!(2026 - 12 - 22),
        sale_value: 35_000_000,
        fee,
        fee_percentage: Decimal::new(26_000, 4),
    }
}

pub fn confirmed(response: ConfirmCommissionResponse) -> CommissionDetails {
    match response {
        ConfirmCommissionResponse::Confirmed(details) => *details,
        ConfirmCommissionResponse::SimilarIncome(_) => panic!("it asked"),
    }
}

pub fn status<T>(result: Result<T, UseCaseError>) -> u16 {
    result.map_or_else(|error| error.status().as_u16(), |_| 200)
}

pub fn field<T>(result: Result<T, UseCaseError>) -> Option<String> {
    result.err().and_then(|error| error.body().error.field)
}
