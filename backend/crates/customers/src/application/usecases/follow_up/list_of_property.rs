use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{FollowUpView, READ_PROPERTIES, show_visits};
use crate::application::ports::{MemberDirectory, PropertyDirectory};
use crate::application::repositories::traits::{FollowUpRepository, VisitState};

pub struct ListPropertyVisitsRequest {
    pub property_id: Uuid,
    pub state: VisitState,
    pub page: PageRequest,
}

pub struct ListPropertyVisitsResponse {
    pub data: Vec<FollowUpView>,
    pub meta: PageMeta,
    /// How many different customers the visits of every page have.
    pub customers: u64,
}

pub struct ListPropertyVisitsUseCase {
    follow_up_repository: Arc<dyn FollowUpRepository>,
    members: Arc<dyn MemberDirectory>,
    property_directory: Arc<dyn PropertyDirectory>,
}

impl ListPropertyVisitsUseCase {
    pub fn new(
        follow_up_repository: Arc<dyn FollowUpRepository>,
        members: Arc<dyn MemberDirectory>,
        property_directory: Arc<dyn PropertyDirectory>,
    ) -> Self {
        Self {
            follow_up_repository,
            members,
            property_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPropertyVisitsRequest,
    ) -> Result<ListPropertyVisitsResponse, UseCaseError> {
        actor.require("customer:read")?;
        actor.require(READ_PROPERTIES)?;
        let id = request.property_id;
        let properties = &*self.property_directory;
        if !properties.has_properties(actor) || properties.offer(actor, id).await?.is_none() {
            return Err(UseCaseError::NotFound("property"));
        }

        let visits = self
            .follow_up_repository
            .list_visits(actor.into(), id, request.state, request.page)
            .await?;
        let members = self.members.list(actor.workspace_id()).await?;
        let mut data: Vec<_> = visits
            .records
            .into_iter()
            .map(|record| FollowUpView::new(actor, record, &members))
            .collect();
        show_visits(properties, actor, &mut data).await?;

        Ok(ListPropertyVisitsResponse {
            data,
            meta: request.page.meta(visits.total),
            customers: visits.customers,
        })
    }
}
