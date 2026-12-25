use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::ports::{FollowedDeal, FollowedDeals};
use crate::application::scope::Scope;
use crate::application::usecases::property::{PropertyDesk, READ};

pub struct ListFollowedDealsRequest {
    pub property_id: Uuid,
    pub page: PageRequest,
}

pub struct ListFollowedDealsResponse {
    pub data: Vec<FollowedDeal>,
    pub meta: PageMeta,
}

/// Only for the captor of now, and not even for who manages the account and sees the whole property.
pub struct ListFollowedDealsUseCase {
    desk: PropertyDesk,
    followed_deals: Arc<dyn FollowedDeals>,
}

impl ListFollowedDealsUseCase {
    pub fn new(desk: PropertyDesk, followed_deals: Arc<dyn FollowedDeals>) -> Self {
        Self {
            desk,
            followed_deals,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListFollowedDealsRequest,
    ) -> Result<ListFollowedDealsResponse, UseCaseError> {
        actor.require(READ)?;

        let stored = self.desk.find_to_write(actor, request.property_id).await?;
        let listing = stored.property.record().listing.as_ref();
        let listing = listing.ok_or(UseCaseError::NotFound("property"))?;
        if !Scope::from(actor).is_captor(listing) {
            return Err(UseCaseError::Forbidden);
        }
        let ids = [request.property_id];
        let (data, total) = self.followed_deals.list(actor, &ids, request.page).await?;
        Ok(ListFollowedDealsResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::InMemoryFollowedDeals;
    use crate::application::usecases::property::scene::{Scene, status};
    use crate::application::usecases::property::{MANAGE, READ_DOCUMENTS, WRITE};
    use crate::enterprise::value_objects::{BelongsTo, FollowedStage};

    #[tokio::test]
    async fn only_the_captor_reads_the_deals_of_a_property() {
        let scene = Scene::new();
        let broker = [READ, WRITE, READ_DOCUMENTS];
        let captor = scene.in_agency("Captadora", &broker).await;
        let colleague = scene.in_agency("Colega", &broker).await;
        let everything = [READ, WRITE, MANAGE, READ_DOCUMENTS];
        let manager = scene.in_agency("Titular", &everything).await;
        let without_reading = scene.in_agency("Financeiro", &[]).await;
        let followed_deals = Arc::new(InMemoryFollowedDeals::default());
        let use_case = ListFollowedDealsUseCase::new(scene.desk(), followed_deals.clone());
        let list = async |actor: &Actor, property_id| {
            let page = PageRequest::default();
            let request = ListFollowedDealsRequest { property_id, page };
            use_case.handle(actor, request).await
        };
        for (side, by_a_colleague) in [(BelongsTo::Agency, 403), (BelongsTo::Captor, 404)] {
            let created = scene.register_for(&captor, Some(side)).await.unwrap();
            let id = created.stored.property.record().id;
            let deal = FollowedDeal {
                property_id: id,
                stage: FollowedStage::Visit,
                since: None,
                customer_name: Some("Rui I.".into()),
            };
            followed_deals.add(deal.clone());
            let read = list(&captor, id).await.unwrap();
            assert_eq!((read.data, read.meta.total), (vec![deal], 1));
            for (reader, expected) in [
                (&colleague, by_a_colleague),
                (&manager, 403),
                (&without_reading, 403),
                (&scene.stranger, 404),
            ] {
                assert_eq!(status(list(reader, id).await), expected);
            }
        }
        // An individual account has no captor.
        let own = scene.registered().await;
        assert_eq!(status(list(&scene.owner, own).await), 404);
    }
}
