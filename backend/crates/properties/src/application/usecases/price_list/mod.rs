pub mod correct;
pub mod get;
pub mod list;
pub mod list_changes;
pub mod list_notices;
pub mod remove;
pub mod save;

#[cfg(test)]
mod tests;

use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use super::development::DevelopmentDesk;
use crate::application::repositories::traits::StoredPriceList;

pub struct PriceListDetails {
    pub stored: StoredPriceList,
    /// None when the person left the account.
    pub saved_by: Option<String>,
}

impl DevelopmentDesk {
    /// `ids` are of the development and of the price list.
    async fn find_price_list(
        &self,
        actor: &Actor,
        ids: (Uuid, Uuid),
    ) -> Result<StoredPriceList, UseCaseError> {
        let today = clock::business_date(clock::now());
        self.price_list_repository
            .find((actor.workspace_id(), ids.0), ids.1, today)
            .await?
            .ok_or(UseCaseError::NotFound("price list"))
    }

    async fn price_list_details(
        &self,
        actor: &Actor,
        ids: (Uuid, Uuid),
    ) -> Result<PriceListDetails, UseCaseError> {
        let stored = self.find_price_list(actor, ids).await?;
        let names = self.property_desk.names(actor.workspace_id()).await?;
        let saved_by = names.get(&stored.price_list.saved_by_member_id).cloned();
        Ok(PriceListDetails { stored, saved_by })
    }
}
