use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{PropertyDesk, READ};
use crate::application::repositories::traits::PricedLine;

pub struct ListPriceChangesRequest {
    pub id: Uuid,
    pub page: PageRequest,
}

pub struct ListPriceChangesResponse {
    pub data: Vec<(PricedLine, Option<String>)>,
    pub meta: PageMeta,
}

pub struct ListPriceChangesUseCase {
    desk: PropertyDesk,
}

impl ListPriceChangesUseCase {
    pub fn new(desk: PropertyDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPriceChangesRequest,
    ) -> Result<ListPriceChangesResponse, UseCaseError> {
        actor.require(READ)?;

        self.desk.find(actor, request.id).await?;
        let workspace_id = actor.workspace_id();
        let (lines, total) = self
            .desk
            .property_repository
            .list_price_changes(workspace_id, request.id, request.page)
            .await?;
        let names = self.desk.names(workspace_id).await?;
        let named = |line: PricedLine| {
            let author = line.changed_by_member_id;
            let name = author.and_then(|id| names.get(&id).cloned());
            (line, name)
        };
        Ok(ListPriceChangesResponse {
            data: lines.into_iter().map(named).collect(),
            meta: request.page.meta(total),
        })
    }
}
