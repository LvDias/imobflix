use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::READ;
use super::list::{ListPropertiesRequest, ListPropertiesResponse, ListPropertiesUseCase};
use crate::application::ports::OwnerDirectory;
use crate::enterprise::value_objects::text;

/// The list, whose text is also compared with the names of the owners.
pub struct SearchPropertiesUseCase {
    list: ListPropertiesUseCase,
    owner_directory: Arc<dyn OwnerDirectory>,
}

impl SearchPropertiesUseCase {
    pub fn new(list: ListPropertiesUseCase, owner_directory: Arc<dyn OwnerDirectory>) -> Self {
        Self {
            list,
            owner_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        mut request: ListPropertiesRequest,
    ) -> Result<ListPropertiesResponse, UseCaseError> {
        actor.require(READ)?;

        let filter = &mut request.filter;
        filter.text = text::line("text", filter.text.take(), text::TITLE)?;
        if let Some(text) = &filter.text {
            filter.owner_ids = self.owner_directory.named(actor, text).await?;
        }
        self.list.handle(actor, request).await
    }
}
