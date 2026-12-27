use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{AccountBalanceDesk, MoveDetails, move_details};

pub struct ListAccountMovesRequest {
    pub book_id: Uuid,
    pub page: PageRequest,
}

pub struct ListAccountMovesResponse {
    pub data: Vec<MoveDetails>,
    pub meta: PageMeta,
}

pub struct ListAccountMovesUseCase {
    desk: AccountBalanceDesk,
}

impl ListAccountMovesUseCase {
    pub fn new(desk: AccountBalanceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListAccountMovesRequest,
    ) -> Result<ListAccountMovesResponse, UseCaseError> {
        let catalog = self.desk.catalog(actor, request.book_id).await?;
        let (moves, total) = self
            .desk
            .balances
            .moves(actor.workspace_id(), request.book_id, request.page)
            .await?;
        Ok(ListAccountMovesResponse {
            data: moves
                .into_iter()
                .map(|record| move_details(&catalog, record))
                .collect::<Result<_, _>>()?,
            meta: request.page.meta(total),
        })
    }
}
