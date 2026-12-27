use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::audit_fields;
use crate::application::audit::{self, FinanceEntity};
use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::ReportRepository;
use crate::enterprise::entities::OpeningInUse;

pub struct RemoveOpeningBalanceRequest {
    pub book_id: Uuid,
    pub year: i32,
    pub version: i32,
}

pub struct RemoveOpeningBalanceResponse {
    pub data: OpeningInUse,
}

pub struct RemoveOpeningBalanceUseCase {
    book_access: BookAccess,
    report_repository: Arc<dyn ReportRepository>,
}

impl RemoveOpeningBalanceUseCase {
    pub fn new(book_access: BookAccess, report_repository: Arc<dyn ReportRepository>) -> Self {
        Self {
            book_access,
            report_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveOpeningBalanceRequest,
    ) -> Result<RemoveOpeningBalanceResponse, UseCaseError> {
        actor.require_change()?;
        let book = self.book_access.open(actor, request.book_id).await?;
        let workspace_id = actor.workspace_id();
        let results = self
            .report_repository
            .results(workspace_id, book.id())
            .await?;
        let current = results
            .typed(request.year)
            .ok_or(UseCaseError::NotFound("opening balance"))?;
        if current.version() != request.version {
            return Err(UseCaseError::Conflict("opening balance".into()));
        }
        let entity = FinanceEntity::OpeningBalance;
        let event = audit::deleted(actor, entity, current.id(), audit_fields(current))?;
        self.report_repository
            .remove_opening(current, &event)
            .await?;
        let results = self
            .report_repository
            .results(workspace_id, book.id())
            .await?;
        Ok(RemoveOpeningBalanceResponse {
            data: results.opening(request.year),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::set_opening_balance::{SetOpeningBalanceRequest, SetOpeningBalanceUseCase};
    use super::super::test_scene::{assert_refused_without_access, scene, total};
    use super::*;
    use crate::enterprise::value_objects::{EntryGroup, OpeningSource};

    #[tokio::test]
    async fn goes_back_to_the_calculated_balance_and_says_which_one_it_is() {
        let scene = scene();
        let total = total(2024, 7, EntryGroup::Income, 90, 40);
        scene.reports.add_total(scene.book_id, total);
        let set = SetOpeningBalanceUseCase::new(scene.access.clone(), scene.reports.clone());
        let request = SetOpeningBalanceRequest {
            book_id: scene.book_id,
            year: 2025,
            amount_cents: 5,
            version: None,
        };
        set.handle(&scene.ana, request).await.unwrap();

        let use_case =
            RemoveOpeningBalanceUseCase::new(scene.access.clone(), scene.reports.clone());
        let request = |year, version| RemoveOpeningBalanceRequest {
            book_id: scene.book_id,
            year,
            version,
        };
        assert_refused_without_access!(scene, use_case, request(2025, 1));
        for (year, version, status) in [(2024, 1, 404), (2025, 2, 409)] {
            let refused = use_case.handle(&scene.ana, request(year, version)).await;
            assert_eq!(refused.err().unwrap().status(), status);
        }
        assert_eq!(scene.reports.events().len(), 1);

        let removed = use_case.handle(&scene.ana, request(2025, 1)).await.unwrap();
        assert_eq!(removed.data.source, OpeningSource::Carried);
        assert_eq!(removed.data.amount.counted, 90);
        assert_eq!(removed.data.version, None);
        assert_eq!(scene.reports.events()[1].payload["action"], "deleted");
    }
}
