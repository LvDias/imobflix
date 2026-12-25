use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{SideRequestDesk, SideRequestDetails, member_of, named};
use crate::application::repositories::traits::SideRequestFilter;
use crate::application::scope::{Access, Scope};
use crate::application::usecases::property::READ;
use crate::enterprise::value_objects::SideRequestStatus;

pub struct ListSideRequestsRequest {
    pub property_id: Option<Uuid>,
    pub status: Option<SideRequestStatus>,
    /// Only the open ones that the actor answers.
    pub is_answerable: bool,
    pub page: PageRequest,
}

pub struct ListSideRequestsResponse {
    pub data: Vec<SideRequestDetails>,
    pub meta: PageMeta,
}

pub struct ListSideRequestsUseCase {
    desk: SideRequestDesk,
}

impl ListSideRequestsUseCase {
    pub fn new(desk: SideRequestDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListSideRequestsRequest,
    ) -> Result<ListSideRequestsResponse, UseCaseError> {
        actor.require(READ)?;

        // An individual account has none.
        let who = member_of(actor).ok();
        let filter = SideRequestFilter {
            property_id: request.property_id,
            status: request.status,
            answerable_by: who.filter(|_| request.is_answerable),
        };
        let seen = Scope::from(actor).seen(Access::Everything);
        let (listed, total) = self
            .desk
            .side_request_repository
            .list(seen, filter, request.page)
            .await?;
        let names = self.desk.property_desk.names(actor.workspace_id()).await?;
        let data = listed.into_iter().map(|one| named(one, &names, who));
        Ok(ListSideRequestsResponse {
            data: data.collect(),
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;
    use crate::application::usecases::side_request::close::Closing;
    use crate::enterprise::value_objects::BelongsTo;

    #[tokio::test]
    async fn each_one_lists_the_requests_of_the_properties_they_see_whole() {
        let scene = Scene::new().await;
        let (ana, bia, caio) = (&scene.ana, &scene.bia, &scene.caio);
        let first = scene.property(bia, BelongsTo::Agency).await;
        let opened = scene.open(bia, first, BelongsTo::Captor).await.unwrap();
        let second = scene.property(caio, BelongsTo::Captor).await;
        scene.open(ana, second, BelongsTo::Agency).await.unwrap();

        let request = |is_answerable| ListSideRequestsRequest {
            property_id: None,
            status: None,
            is_answerable,
            page: PageRequest::default(),
        };
        for (who, all, answerable) in [
            (ana, 2, 1),
            (bia, 1, 0),
            (caio, 1, 1),
            (&scene.assistant, 0, 0),
            (&scene.elsewhere, 0, 0),
            (&scene.individual, 0, 0),
        ] {
            for (is_answerable, expected) in [(false, all), (true, answerable)] {
                let listed = scene.list(who, request(is_answerable)).await.unwrap();
                assert_eq!(listed.data.len(), expected);
                assert_eq!(listed.meta.total, expected as u64);
                let answers = |one: &SideRequestDetails| one.can_answer;
                assert!(!is_answerable || listed.data.iter().all(answers));
            }
        }
        assert_eq!(
            status(scene.list(&scene.finance, request(false)).await),
            403
        );

        let id = opened.listed.request.id;
        let cancelled = scene.close(bia, first, id, Closing::Cancel).await;
        cancelled.unwrap();
        for (property_id, status, expected) in [
            (Some(first), None, 1),
            (Some(first), Some(SideRequestStatus::Open), 0),
            (None, Some(SideRequestStatus::Cancelled), 1),
            (None, None, 2),
        ] {
            let request = ListSideRequestsRequest {
                property_id,
                status,
                ..request(false)
            };
            let listed = scene.list(ana, request).await.unwrap().data;
            assert_eq!(listed.len(), expected);
        }
    }
}
