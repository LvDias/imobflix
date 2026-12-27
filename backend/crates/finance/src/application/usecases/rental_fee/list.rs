use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{RentalFeeDesk, RentalFeeDetails};
use crate::enterprise::entities::Book;
use crate::enterprise::value_objects::RentalFeeStatus;

pub struct ListRentalFeesRequest {
    pub status: RentalFeeStatus,
    pub page: PageRequest,
}

pub struct ListRentalFeesResponse {
    pub data: Vec<RentalFeeDetails>,
    pub meta: PageMeta,
    pub to_review: u64,
    pub issues: u64,
}

pub struct ListRentalFeesUseCase {
    desk: RentalFeeDesk,
}

impl ListRentalFeesUseCase {
    pub fn new(desk: RentalFeeDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListRentalFeesRequest,
    ) -> Result<ListRentalFeesResponse, UseCaseError> {
        let books = self.desk.book_access.list_business(actor).await?;
        let book_ids: Vec<Uuid> = books.iter().map(Book::id).collect();
        let repository = &self.desk.rental_fee_repository;
        let workspace_id = actor.workspace_id();
        let counts = repository.counts(workspace_id, &book_ids).await?;
        let total = |status: RentalFeeStatus| {
            let mut found = counts.iter().filter(|(known, _)| *known == status);
            found.next().map_or(0, |(_, count)| *count)
        };
        let found = repository
            .list(workspace_id, &book_ids, request.status, request.page)
            .await?;
        Ok(ListRentalFeesResponse {
            data: self.desk.details(actor, &books, found).await?,
            meta: request.page.meta(total(request.status)),
            to_review: total(RentalFeeStatus::ToReview),
            issues: total(RentalFeeStatus::Issue),
        })
    }
}
