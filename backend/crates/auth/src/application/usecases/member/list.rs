use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::{MemberProfile, MemberRepository};

pub struct ListMembersRequest {
    pub page: PageRequest,
}

pub struct ListMembersResponse {
    pub data: Vec<MemberProfile>,
    pub shows_emails: bool,
    pub meta: PageMeta,
}

pub struct ListMembersUseCase {
    member_repository: Arc<dyn MemberRepository>,
}

impl ListMembersUseCase {
    pub fn new(member_repository: Arc<dyn MemberRepository>) -> Self {
        Self { member_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMembersRequest,
    ) -> Result<ListMembersResponse, UseCaseError> {
        actor.require("member:read")?;

        let (data, total) = self
            .member_repository
            .list(actor.workspace_id(), request.page)
            .await?;

        Ok(ListMembersResponse {
            data,
            shows_emails: actor.require("member:write").is_ok(),
            meta: request.page.meta(total),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::value_objects::Role;
    use crate::test_support::account_store;

    #[tokio::test]
    async fn every_role_lists_members_but_only_managers_are_shown_emails() {
        let (store, members) = account_store();
        let use_case = ListMembersUseCase::new(store);
        for member in members {
            let response = use_case
                .handle(
                    &member.actor(Channel::Web),
                    ListMembersRequest {
                        page: PageRequest::default(),
                    },
                )
                .await
                .unwrap();
            assert_eq!(response.meta.total, 5);
            assert_eq!(
                response.shows_emails,
                matches!(member.role(), Role::Owner | Role::Admin)
            );
        }
        let stranger = Actor::new(Uuid::now_v7(), Uuid::now_v7(), vec![], Channel::Web);
        let refused = use_case
            .handle(
                &stranger,
                ListMembersRequest {
                    page: PageRequest::default(),
                },
            )
            .await;
        assert!(matches!(refused.err(), Some(UseCaseError::Forbidden)));
    }
}
