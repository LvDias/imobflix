use std::sync::Arc;

use shared_kernel::{Actor, PageRequest, UseCaseError};

use crate::application::ports::{FollowedDeal, FollowedDeals};
use crate::application::repositories::traits::CapturedProperty;
use crate::application::scope::Scope;
use crate::application::usecases::property::{PropertyDesk, READ};

const SHOWN: PageRequest = PageRequest {
    page: 1,
    per_page: 5,
};

pub struct ListMyFollowedDealsResponse {
    pub data: Vec<(CapturedProperty, FollowedDeal)>,
}

/// The last that moved, of every property that the person captures now.
pub struct ListMyFollowedDealsUseCase {
    desk: PropertyDesk,
    followed_deals: Arc<dyn FollowedDeals>,
}

impl ListMyFollowedDealsUseCase {
    pub fn new(desk: PropertyDesk, followed_deals: Arc<dyn FollowedDeals>) -> Self {
        Self {
            desk,
            followed_deals,
        }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<ListMyFollowedDealsResponse, UseCaseError> {
        actor.require(READ)?;

        let captured = match Scope::from(actor).captured() {
            Some(seen) => self.desk.property_repository.list_captured(seen).await?,
            None => Vec::new(),
        };
        if captured.is_empty() {
            return Ok(ListMyFollowedDealsResponse { data: Vec::new() });
        }
        let ids: Vec<_> = captured.iter().map(|property| property.id).collect();
        let (deals, _) = self.followed_deals.list(actor, &ids, SHOWN).await?;
        let with_property = |deal: FollowedDeal| {
            let mut captured = captured.iter();
            let property = captured.find(|property| property.id == deal.property_id)?;
            Some((property.clone(), deal))
        };
        Ok(ListMyFollowedDealsResponse {
            data: deals.into_iter().filter_map(with_property).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::InMemoryFollowedDeals;
    use crate::application::usecases::property::scene::{Scene, status};
    use crate::application::usecases::property::{READ_DOCUMENTS, WRITE};
    use crate::enterprise::value_objects::{BelongsTo, FollowedStage};

    #[tokio::test]
    async fn each_captor_reads_a_few_of_their_own_properties() {
        let scene = Scene::new();
        let broker = [READ, WRITE, READ_DOCUMENTS];
        let captor = scene.in_agency("Captadora", &broker).await;
        let colleague = scene.in_agency("Colega", &broker).await;
        let without_reading = scene.in_agency("Financeiro", &[]).await;
        let followed_deals = Arc::new(InMemoryFollowedDeals::default());
        for side in [BelongsTo::Agency, BelongsTo::Captor] {
            let created = scene.register_for(&captor, Some(side)).await.unwrap();
            for _ in 0..3 {
                followed_deals.add(FollowedDeal {
                    property_id: created.stored.property.record().id,
                    stage: FollowedStage::Visit,
                    since: None,
                    customer_name: None,
                });
            }
        }
        let use_case = ListMyFollowedDealsUseCase::new(scene.desk(), followed_deals);
        let read = use_case.handle(&captor).await.unwrap().data;
        assert_eq!(read.len(), 5);
        assert!(
            read.iter()
                .all(|(property, deal)| property.id == deal.property_id)
        );
        for reader in [&colleague, &scene.owner] {
            assert!(use_case.handle(reader).await.unwrap().data.is_empty());
        }
        assert_eq!(status(use_case.handle(&without_reading).await), 403);
    }
}
