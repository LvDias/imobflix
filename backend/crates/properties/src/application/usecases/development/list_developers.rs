use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use super::DevelopmentDesk;
use crate::application::usecases::property::READ;
use crate::enterprise::entities::Developer;
use crate::enterprise::value_objects::text;

pub struct ListDevelopersRequest {
    pub text: Option<String>,
    pub page: PageRequest,
}

pub struct ListDevelopersResponse {
    pub data: Vec<Developer>,
    pub meta: PageMeta,
}

pub struct ListDevelopersUseCase {
    desk: DevelopmentDesk,
}

impl ListDevelopersUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListDevelopersRequest,
    ) -> Result<ListDevelopersResponse, UseCaseError> {
        actor.require(READ)?;

        let text = text::line("text", request.text, text::SHORT)?;
        let (data, total) = self
            .desk
            .development_repository
            .list_developers(actor.workspace_id(), text.as_deref(), request.page)
            .await?;
        Ok(ListDevelopersResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}
