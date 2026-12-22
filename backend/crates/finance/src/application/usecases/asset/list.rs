use std::cmp::Reverse;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::position::PositionDesk;
use crate::enterprise::entities::{Asset, AssetData};

pub struct ListAssetsRequest {
    pub book_id: Uuid,
}

pub struct ListAssetsResponse {
    pub data: Vec<Asset>,
    pub total: i64,
}

pub struct ListAssetsUseCase {
    desk: PositionDesk<AssetData>,
}

impl ListAssetsUseCase {
    pub fn new(desk: PositionDesk<AssetData>) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListAssetsRequest,
    ) -> Result<ListAssetsResponse, UseCaseError> {
        let mut assets = self.desk.list(actor, request.book_id).await?;
        assets.sort_by_key(|asset| (Reverse(asset.data().value), asset.id()));
        Ok(ListAssetsResponse {
            total: assets.iter().map(|asset| asset.data().value.cents()).sum(),
            data: assets,
        })
    }
}
