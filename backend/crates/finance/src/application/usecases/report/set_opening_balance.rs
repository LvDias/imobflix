use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::audit_fields;
use crate::application::audit::{self, FinanceEntity};
use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::ReportRepository;
use crate::enterprise::entities::{OpeningBalance, OpeningBalanceData, OpeningInUse};

pub struct SetOpeningBalanceRequest {
    pub book_id: Uuid,
    pub year: i32,
    pub amount_cents: i64,
    pub version: Option<i32>,
}

pub struct SetOpeningBalanceResponse {
    pub data: OpeningInUse,
}

pub struct SetOpeningBalanceUseCase {
    book_access: BookAccess,
    report_repository: Arc<dyn ReportRepository>,
}

impl SetOpeningBalanceUseCase {
    pub fn new(book_access: BookAccess, report_repository: Arc<dyn ReportRepository>) -> Self {
        Self {
            book_access,
            report_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetOpeningBalanceRequest,
    ) -> Result<SetOpeningBalanceResponse, UseCaseError> {
        actor.require_change()?;
        let book = self.book_access.open(actor, request.book_id).await?;
        let workspace_id = actor.workspace_id();
        let data = OpeningBalanceData {
            year: request.year,
            amount_cents: request.amount_cents,
        };
        let new = OpeningBalance::new(workspace_id, book.id(), data.clone())?;
        let results = self
            .report_repository
            .results(workspace_id, book.id())
            .await?;
        let entity = FinanceEntity::OpeningBalance;
        match (results.typed(request.year), request.version) {
            (None, None) => {
                let event = audit::created(actor, entity, new.id(), audit_fields(&new))?;
                self.report_repository.create_opening(&new, &event).await?;
            }
            (Some(current), version)
                if current.data() == &data
                    && version.is_none_or(|version| version == current.version()) => {}
            (Some(current), Some(version)) if version == current.version() => {
                let changed = OpeningBalance::restore(
                    current.id(),
                    workspace_id,
                    book.id(),
                    data,
                    version + 1,
                    false,
                );
                let event = audit::updated(
                    actor,
                    entity,
                    current.id(),
                    audit_fields(current),
                    audit_fields(&changed),
                )?;
                self.report_repository
                    .update_opening(current, &changed, &event)
                    .await?;
            }
            _ => return Err(UseCaseError::Conflict("opening balance".into())),
        }
        let results = self
            .report_repository
            .results(workspace_id, book.id())
            .await?;
        Ok(SetOpeningBalanceResponse {
            data: results.opening(request.year),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::test_scene::{assert_refused_without_access, scene};
    use super::*;
    use crate::enterprise::value_objects::OpeningSource;

    #[tokio::test]
    async fn types_changes_and_repeats_without_writing_twice() {
        let scene = scene();
        let use_case = SetOpeningBalanceUseCase::new(scene.access.clone(), scene.reports.clone());
        let request = |amount_cents, version| SetOpeningBalanceRequest {
            book_id: scene.book_id,
            year: 2025,
            amount_cents,
            version,
        };
        for (amount, version, expected) in [
            (-35_000, None, Ok(1)),
            (-35_000, None, Ok(1)),
            (10, None, Err(409)),
            (10, Some(2), Err(409)),
            (10, Some(1), Ok(2)),
            (10, Some(2), Ok(2)),
            (10, Some(1), Err(409)),
        ] {
            let saved = use_case
                .handle(&scene.ana, request(amount, version))
                .await
                .map_err(|error| error.status().as_u16())
                .map(|response| {
                    assert_eq!(response.data.source, OpeningSource::Typed);
                    assert_eq!(response.data.amount.counted, amount);
                    response.data.version.unwrap()
                });
            assert_eq!(saved, expected, "{amount} {version:?}");
        }
        let changes: Vec<_> = scene
            .reports
            .events()
            .iter()
            .map(|event| {
                assert_eq!(event.payload["entity"], "finance.opening_balance");
                event.payload["changes"].clone()
            })
            .collect();
        let book_id = scene.book_id.to_string();
        let created = json!({ "book_id": book_id, "year": 2025, "amount_cents": -35_000 });
        assert_eq!(changes, [created, json!({ "amount_cents": [-35_000, 10] })]);
    }

    #[tokio::test]
    async fn refuses_a_version_of_what_does_not_exist_an_invalid_value_and_no_access() {
        let scene = scene();
        let use_case = SetOpeningBalanceUseCase::new(scene.access.clone(), scene.reports.clone());
        let request = |year, amount_cents, version| SetOpeningBalanceRequest {
            book_id: scene.book_id,
            year,
            amount_cents,
            version,
        };
        for (request, status, field) in [
            (request(2025, 1, Some(1)), 409, None),
            (request(1899, 1, None), 422, Some("year")),
            (request(2025, 100_000_000_000, None), 422, Some("amount")),
        ] {
            let refused = use_case.handle(&scene.ana, request).await.err().unwrap();
            assert_eq!(refused.status(), status);
            assert_eq!(refused.body().error.field.as_deref(), field);
        }
        assert_refused_without_access!(scene, use_case, request(2025, 1, None));
        assert_eq!(scene.reports.events(), []);
    }
}
