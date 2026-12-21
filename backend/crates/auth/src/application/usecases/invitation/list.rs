use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::InvitationRepository;
use crate::enterprise::entities::Invitation;

pub struct ListInvitationsRequest {
    pub page: PageRequest,
}

pub struct ListInvitationsResponse {
    pub data: Vec<Invitation>,
    pub meta: PageMeta,
}

pub struct ListInvitationsUseCase {
    invitation_repository: Arc<dyn InvitationRepository>,
}

impl ListInvitationsUseCase {
    pub fn new(invitation_repository: Arc<dyn InvitationRepository>) -> Self {
        Self {
            invitation_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListInvitationsRequest,
    ) -> Result<ListInvitationsResponse, UseCaseError> {
        actor.require("member:write")?;

        let (data, total) = self
            .invitation_repository
            .list_pending(actor.workspace_id(), request.page)
            .await?;

        Ok(ListInvitationsResponse {
            data,
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;

    use super::*;
    use crate::enterprise::value_objects::Role;
    use crate::test_support::account_store;

    #[tokio::test]
    async fn only_managers_list_invitations() {
        let (store, members) = account_store();
        let use_case = ListInvitationsUseCase::new(store);
        for member in members {
            let response = use_case
                .handle(
                    &member.actor(Channel::Web),
                    ListInvitationsRequest {
                        page: PageRequest::default(),
                    },
                )
                .await;
            assert_eq!(
                response.is_ok(),
                matches!(member.role(), Role::Owner | Role::Admin)
            );
        }
    }
}
