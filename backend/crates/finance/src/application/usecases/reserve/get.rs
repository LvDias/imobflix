use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::ReserveRepository;
use crate::enterprise::entities::{Reserve, ReserveWindow};

pub struct GetReserveRequest {
    pub book_id: Uuid,
    pub today: Date,
}

pub struct GetReserveResponse {
    pub data: Reserve,
}

pub struct GetReserveUseCase {
    book_access: BookAccess,
    reserve_repository: Arc<dyn ReserveRepository>,
}

impl GetReserveUseCase {
    pub fn new(book_access: BookAccess, reserve_repository: Arc<dyn ReserveRepository>) -> Self {
        Self {
            book_access,
            reserve_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetReserveRequest,
    ) -> Result<GetReserveResponse, UseCaseError> {
        let book = self.book_access.open(actor, request.book_id).await?;
        let workspace_id = actor.workspace_id();
        let window = ReserveWindow {
            today: request.today,
        };
        let goal = self
            .reserve_repository
            .goal(workspace_id, book.id())
            .await?;
        let movements = self
            .reserve_repository
            .movements(workspace_id, book.id(), window)
            .await?;
        Ok(GetReserveResponse {
            data: Reserve::new(goal.as_ref(), movements, window),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{TODAY, scene};
    use super::*;
    use crate::enterprise::value_objects::MissingTarget;

    #[tokio::test]
    async fn starts_with_a_goal_of_6_months_nobody_typed() {
        let scene = scene();
        let use_case = GetReserveUseCase::new(scene.access.clone(), scene.reserves.clone());
        let request = || GetReserveRequest {
            book_id: scene.book_id,
            today: TODAY,
        };
        let reserve = use_case.handle(&scene.ana, request()).await.unwrap().data;
        assert_eq!((reserve.months, reserve.version), (6, None));
        assert_eq!(
            (reserve.saved, reserve.target),
            (0, Err(MissingTarget::NoCompleteMonth))
        );
        for (actor, status) in scene.refused() {
            let refused = use_case.handle(actor, request()).await;
            assert_eq!(refused.err().unwrap().status(), status);
        }
    }
}
