use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::ports::{PropertyDirectory, PropertyName};
use crate::application::repositories::traits::OwnerNoticeRepository;
use crate::enterprise::entities::{OwnerNotice, OwnerNoticeKind};

pub struct ListOwnerNoticesRequest {
    pub only_unseen: bool,
    pub page: PageRequest,
}

pub struct ListOwnerNoticesResponse {
    /// With the property it is about, when the reader sees it now.
    pub data: Vec<(OwnerNotice, Option<PropertyName>)>,
    pub meta: PageMeta,
}

pub struct ListOwnerNoticesUseCase {
    notices: Arc<dyn OwnerNoticeRepository>,
    properties: Arc<dyn PropertyDirectory>,
}

impl ListOwnerNoticesUseCase {
    pub fn new(
        notices: Arc<dyn OwnerNoticeRepository>,
        properties: Arc<dyn PropertyDirectory>,
    ) -> Self {
        Self {
            notices,
            properties,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListOwnerNoticesRequest,
    ) -> Result<ListOwnerNoticesResponse, UseCaseError> {
        actor.require("customer:read")?;
        actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
        let ListOwnerNoticesRequest { only_unseen, page } = request;
        let (notices, total) = self.notices.list(actor.into(), only_unseen, page).await?;
        let about = |notice: &OwnerNotice| notice.property.as_ref().map(|(id, _)| *id);
        let ids: Vec<_> = notices.iter().filter_map(about).collect();
        let named = match ids.is_empty() {
            true => Vec::new(),
            false => self.properties.names(actor, &ids).await?,
        };
        let data = notices.into_iter().map(|mut notice| {
            let id = about(&notice);
            let property = named.iter().find(|one| Some(one.id) == id).cloned();
            // The kind would still say what happened to one that the reader does not see.
            if id.is_some() && property.is_none() {
                notice.kind = OwnerNoticeKind::PropertyEdited;
            }
            (notice, property)
        });
        let data = data.collect();

        Ok(ListOwnerNoticesResponse {
            data,
            meta: page.meta(total),
        })
    }
}
