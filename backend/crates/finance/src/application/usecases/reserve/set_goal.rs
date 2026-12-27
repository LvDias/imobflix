use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::audit::{self, AuditField, FinanceEntity};
use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::ReserveRepository;
use crate::enterprise::entities::{Reserve, ReserveGoal, ReserveGoalData, ReserveWindow};

pub struct SetReserveGoalRequest {
    pub book_id: Uuid,
    pub months: i32,
    pub version: Option<i32>,
    pub today: Date,
}

pub struct SetReserveGoalResponse {
    pub data: Reserve,
}

pub struct SetReserveGoalUseCase {
    book_access: BookAccess,
    reserve_repository: Arc<dyn ReserveRepository>,
}

fn audit_fields(goal: &ReserveGoal) -> Vec<AuditField> {
    vec![
        AuditField::shown("book_id", goal.book_id().to_string()),
        AuditField::shown("months", goal.data().months),
    ]
}

impl SetReserveGoalUseCase {
    pub fn new(book_access: BookAccess, reserve_repository: Arc<dyn ReserveRepository>) -> Self {
        Self {
            book_access,
            reserve_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetReserveGoalRequest,
    ) -> Result<SetReserveGoalResponse, UseCaseError> {
        actor.require_change()?;
        let book = self.book_access.open(actor, request.book_id).await?;
        let workspace_id = actor.workspace_id();
        let data = ReserveGoalData {
            months: request.months,
        };
        let new = ReserveGoal::new(workspace_id, book.id(), data.clone())?;
        let stored = self
            .reserve_repository
            .goal(workspace_id, book.id())
            .await?;
        let entity = FinanceEntity::ReserveGoal;
        let goal = match (stored, request.version) {
            (None, None) => {
                let event = audit::created(actor, entity, new.id(), audit_fields(&new))?;
                self.reserve_repository.create_goal(&new, &event).await?;
                new
            }
            (Some(current), version)
                if current.data() == &data
                    && version.is_none_or(|version| version == current.version()) =>
            {
                current
            }
            (Some(current), Some(version)) if version == current.version() => {
                let changed = ReserveGoal::restore(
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
                    audit_fields(&current),
                    audit_fields(&changed),
                )?;
                self.reserve_repository
                    .update_goal(&current, &changed, &event)
                    .await?;
                changed
            }
            _ => return Err(UseCaseError::Conflict("reserve goal".into())),
        };
        let window = ReserveWindow {
            today: request.today,
        };
        let movements = self
            .reserve_repository
            .movements(workspace_id, book.id(), window)
            .await?;
        Ok(SetReserveGoalResponse {
            data: Reserve::new(Some(&goal), movements, window),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;

    use super::super::scene::{TODAY, scene};
    use super::*;
    use crate::enterprise::entities::ReserveMovements;

    #[tokio::test]
    async fn types_changes_and_repeats_without_writing_twice() {
        let scene = scene();
        scene.reserves.set_movements(ReserveMovements {
            expenses_in_window: 1_200,
            first_expense: Some(date!(2024 - 01 - 01)),
            ..ReserveMovements::default()
        });
        let use_case = SetReserveGoalUseCase::new(scene.access.clone(), scene.reserves.clone());
        let request = |months, version| SetReserveGoalRequest {
            book_id: scene.book_id,
            months,
            version,
            today: TODAY,
        };
        for (actor, status) in scene.refused() {
            let refused = use_case.handle(actor, request(3, None)).await;
            assert_eq!(refused.err().unwrap().status(), status);
        }
        for (months, version, expected) in [
            (3, Some(1), Err(409)),
            (61, None, Err(422)),
            (0, None, Err(422)),
            (3, None, Ok(1)),
            (3, None, Ok(1)),
            (4, None, Err(409)),
            (4, Some(2), Err(409)),
            (4, Some(1), Ok(2)),
            (4, Some(2), Ok(2)),
        ] {
            let saved = use_case
                .handle(&scene.ana, request(months, version))
                .await
                .map_err(|error| error.status().as_u16())
                .map(|response| {
                    let target = response.data.target.unwrap();
                    assert_eq!(target.amount, i64::from(months) * 100);
                    response.data.version.unwrap()
                });
            assert_eq!(saved, expected, "{months} {version:?}");
        }
        let changes: Vec<_> = scene
            .reserves
            .events()
            .iter()
            .map(|event| {
                assert_eq!(event.payload["entity"], "finance.reserve_goal");
                event.payload["changes"].clone()
            })
            .collect();
        let created = json!({ "book_id": scene.book_id.to_string(), "months": 3 });
        assert_eq!(changes, [created, json!({ "months": [3, 4] })]);
    }
}
