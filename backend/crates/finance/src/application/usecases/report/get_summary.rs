use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::ReportRepository;
use crate::enterprise::entities::{OpeningInUse, Statement};
use crate::enterprise::value_objects::Month;

pub struct GetSummaryRequest {
    pub book_id: Uuid,
    pub month: Month,
}

pub struct Summary {
    pub has_entries: bool,
    pub opening: OpeningInUse,
    pub month: Statement,
    pub year: Statement,
}

pub struct GetSummaryResponse {
    pub data: Summary,
}

pub struct GetSummaryUseCase {
    book_access: BookAccess,
    report_repository: Arc<dyn ReportRepository>,
}

impl GetSummaryUseCase {
    pub fn new(book_access: BookAccess, report_repository: Arc<dyn ReportRepository>) -> Self {
        Self {
            book_access,
            report_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetSummaryRequest,
    ) -> Result<GetSummaryResponse, UseCaseError> {
        let book = self.book_access.open(actor, request.book_id).await?;
        let results = self
            .report_repository
            .results(actor.workspace_id(), book.id())
            .await?;
        Ok(GetSummaryResponse {
            data: Summary {
                has_entries: results.has_entries,
                opening: results.opening(request.month.year()),
                month: results.month(request.month),
                year: results.year_of(request.month),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_scene::{assert_refused_without_access, scene, total};
    use super::*;
    use crate::enterprise::entities::Totals;
    use crate::enterprise::value_objects::EntryGroup;

    #[tokio::test]
    async fn shows_the_month_and_the_year_with_the_largest_category_first() {
        let scene = scene();
        let use_case = GetSummaryUseCase::new(scene.access.clone(), scene.reports.clone());
        let request = || GetSummaryRequest {
            book_id: scene.book_id,
            month: Month::new(2025, 3).unwrap(),
        };
        let empty = use_case.handle(&scene.ana, request()).await.unwrap().data;
        assert!(!empty.has_entries);
        assert_eq!(empty.year.accumulated(), Totals::default());

        let rent = total(2025, 3, EntryGroup::Expense, 300, 300);
        let mut rent_before = total(2025, 1, EntryGroup::Expense, 150, 150);
        rent_before.category_id = rent.category_id;
        let ads = total(2025, 3, EntryGroup::Expense, 400, 0);
        for total in [&rent, &rent_before, &ads] {
            scene.reports.add_total(scene.book_id, total.clone());
        }
        let summary = use_case.handle(&scene.ana, request()).await.unwrap().data;
        assert!(summary.has_entries);
        let order = |statement: &Statement| -> Vec<(Uuid, i64)> {
            let categories = statement.categories().iter();
            categories
                .map(|category| (category.category_id, category.totals.counted))
                .collect()
        };
        let [rent, ads] = [rent.category_id, ads.category_id];
        assert_eq!(order(&summary.month), [(ads, 400), (rent, 300)]);
        assert_eq!(order(&summary.year), [(rent, 450), (ads, 400)]);
        assert_eq!(summary.month.result().counted, -700);
        assert_eq!(summary.month.accumulated().counted, -850);
        assert_eq!(summary.month.accumulated().settled, -450);

        assert_refused_without_access!(scene, use_case, request());
    }
}
