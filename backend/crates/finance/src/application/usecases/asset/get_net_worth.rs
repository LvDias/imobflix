use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::NetWorthRepository;
use crate::enterprise::entities::NetWorth;

pub struct GetNetWorthRequest {
    pub book_id: Uuid,
    pub today: Date,
}

pub struct GetNetWorthResponse {
    pub data: NetWorth,
}

pub struct GetNetWorthUseCase {
    book_access: BookAccess,
    net_worth_repository: Arc<dyn NetWorthRepository>,
}

impl GetNetWorthUseCase {
    pub fn new(book_access: BookAccess, net_worth_repository: Arc<dyn NetWorthRepository>) -> Self {
        Self {
            book_access,
            net_worth_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetNetWorthRequest,
    ) -> Result<GetNetWorthResponse, UseCaseError> {
        let book = self.book_access.open(actor, request.book_id).await?;
        let worth = self
            .net_worth_repository
            .net_worth(actor.workspace_id(), book.id(), request.today)
            .await?;
        Ok(GetNetWorthResponse { data: worth })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::repositories::fakes::InMemoryNetWorthRepository;
    use crate::application::usecases::position::scene::Scene;

    #[tokio::test]
    async fn only_who_opens_the_book_sees_its_net_worth_of_today() {
        let scene = Scene::new();
        let today = date!(2026 - 01 - 15);
        let worth = NetWorth::new(500, &[], 800, 0);
        let use_case = GetNetWorthUseCase::new(
            scene.access.clone(),
            Arc::new(InMemoryNetWorthRepository {
                book_id: scene.book_id(),
                today,
                worth,
            }),
        );
        let request = || GetNetWorthRequest {
            book_id: scene.book_id(),
            today,
        };
        let shown = use_case.handle(&scene.owner, request()).await.unwrap();
        assert_eq!(shown.data, worth);
        let refused = use_case.handle(&scene.outsider, request()).await;
        assert!(matches!(refused, Err(UseCaseError::NotFound("book"))));
    }
}
