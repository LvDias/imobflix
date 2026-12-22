use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::ReportRepository;
use crate::enterprise::entities::{OpeningInUse, Statement};
use crate::enterprise::value_objects::Month;

pub struct GetCashFlowRequest {
    pub book_id: Uuid,
    pub year: i32,
}

pub struct CashFlow {
    pub opening: OpeningInUse,
    pub months: Vec<(Month, Statement)>,
    pub year: Statement,
}

pub struct GetCashFlowResponse {
    pub data: CashFlow,
}

pub struct GetCashFlowUseCase {
    book_access: BookAccess,
    report_repository: Arc<dyn ReportRepository>,
}

impl GetCashFlowUseCase {
    pub fn new(book_access: BookAccess, report_repository: Arc<dyn ReportRepository>) -> Self {
        Self {
            book_access,
            report_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetCashFlowRequest,
    ) -> Result<GetCashFlowResponse, UseCaseError> {
        let book = self.book_access.open(actor, request.book_id).await?;
        let january = Month::new(request.year, 1)?;
        let results = self
            .report_repository
            .results(actor.workspace_id(), book.id())
            .await?;
        let months = (0..12).map(|index| january.plus(index));
        Ok(GetCashFlowResponse {
            data: CashFlow {
                opening: results.opening(request.year),
                months: months.map(|month| (month, results.month(month))).collect(),
                year: results.year_of(january),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_scene::{assert_refused_without_access, scene, total};
    use super::*;
    use crate::enterprise::value_objects::{EntryGroup, OpeningSource};

    #[tokio::test]
    async fn shows_twelve_months_that_start_from_the_carried_balance() {
        let scene = scene();
        for total in [
            total(2024, 6, EntryGroup::Income, 1_000, 1_000),
            total(2025, 2, EntryGroup::Income, 500, 200),
            total(2025, 11, EntryGroup::Expense, 100, 100),
        ] {
            scene.reports.add_total(scene.book_id, total);
        }
        let use_case = GetCashFlowUseCase::new(scene.access.clone(), scene.reports.clone());
        let request = |year| GetCashFlowRequest {
            book_id: scene.book_id,
            year,
        };

        let flow = use_case.handle(&scene.ana, request(2025)).await.unwrap();
        let flow = flow.data;
        assert_eq!(flow.opening.source, OpeningSource::Carried);
        assert_eq!(flow.opening.amount.counted, 1_000);
        let accumulated: Vec<i64> = flow
            .months
            .iter()
            .map(|(_, statement)| statement.accumulated().counted)
            .collect();
        let expected = [vec![1_000], vec![1_500; 9], vec![1_400; 2]].concat();
        assert_eq!(accumulated, expected);
        let numbers: Vec<u8> = flow
            .months
            .iter()
            .map(|(month, _)| month.number())
            .collect();
        assert_eq!(numbers, (1..=12).collect::<Vec<u8>>());
        assert_eq!(flow.year.balance().counted, 400);
        assert_eq!(flow.year.accumulated().settled, 1_100);

        for year in [1899, 2200] {
            let refused = use_case.handle(&scene.ana, request(year)).await;
            let field = refused.err().unwrap().body().error.field;
            assert_eq!(field.as_deref(), Some("year"));
        }
        assert_refused_without_access!(scene, use_case, request(2025));
    }
}
