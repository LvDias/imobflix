use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::ReportRepository;
use crate::enterprise::entities::OpeningInUse;

pub struct ListOpeningBalancesRequest {
    pub book_id: Uuid,
    pub today: Date,
}

pub struct ListOpeningBalancesResponse {
    pub data: Vec<OpeningInUse>,
}

pub struct ListOpeningBalancesUseCase {
    book_access: BookAccess,
    report_repository: Arc<dyn ReportRepository>,
}

impl ListOpeningBalancesUseCase {
    pub fn new(book_access: BookAccess, report_repository: Arc<dyn ReportRepository>) -> Self {
        Self {
            book_access,
            report_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListOpeningBalancesRequest,
    ) -> Result<ListOpeningBalancesResponse, UseCaseError> {
        let book = self.book_access.open(actor, request.book_id).await?;
        let results = self
            .report_repository
            .results(actor.workspace_id(), book.id())
            .await?;
        Ok(ListOpeningBalancesResponse {
            data: results.openings(request.today.year()),
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::super::test_scene::{assert_refused_without_access, scene, total};
    use super::*;
    use crate::enterprise::value_objects::{EntryGroup, OpeningSource};

    #[tokio::test]
    async fn lists_the_current_year_and_the_ones_with_entries_newest_first() {
        let scene = scene();
        let use_case = ListOpeningBalancesUseCase::new(scene.access.clone(), scene.reports.clone());
        let request = || ListOpeningBalancesRequest {
            book_id: scene.book_id,
            today: date!(2026 - 01 - 15),
        };
        let total = total(2024, 7, EntryGroup::Withdrawal, 90, 40);
        scene.reports.add_total(scene.book_id, total);

        let listed = use_case.handle(&scene.ana, request()).await.unwrap().data;
        let rows: Vec<_> = listed
            .iter()
            .map(|row| (row.year, row.source, row.amount.counted, row.amount.settled))
            .collect();
        let expected = [
            (2026, OpeningSource::Carried, -90, -40),
            (2024, OpeningSource::Zero, 0, 0),
        ];
        assert_eq!(rows, expected);

        assert_refused_without_access!(scene, use_case, request());
    }
}
