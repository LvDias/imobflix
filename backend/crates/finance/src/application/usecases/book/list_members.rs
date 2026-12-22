use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::require_owner;
use crate::application::ports::{FinanceMember, FinanceMembers};

pub struct ListFinanceMembersRequest;

pub struct ListFinanceMembersResponse {
    pub data: Vec<FinanceMember>,
}

pub struct ListFinanceMembersUseCase {
    members: Arc<dyn FinanceMembers>,
}

impl ListFinanceMembersUseCase {
    pub fn new(members: Arc<dyn FinanceMembers>) -> Self {
        Self { members }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ListFinanceMembersRequest,
    ) -> Result<ListFinanceMembersResponse, UseCaseError> {
        require_owner(actor)?;
        let mut data = self.members.list(actor.workspace_id()).await?;
        data.retain(|member| !member.is_owner);
        Ok(ListFinanceMembersResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::book_access::ACCESS_PERMISSION;
    use crate::application::ports::InMemoryFinanceMembers;
    use crate::test_support::{actor, member, owner};

    #[tokio::test]
    async fn only_the_owner_lists_who_can_receive_a_book() {
        let workspace_id = Uuid::now_v7();
        let ana = owner(workspace_id);
        let bia = member(Uuid::now_v7());
        let mut titular = member(ana.user_id());
        titular.is_owner = true;
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(workspace_id, vec![titular, bia.clone()]);
        let use_case = ListFinanceMembersUseCase::new(members);

        let listed = use_case.handle(&ana, ListFinanceMembersRequest).await;
        assert_eq!(listed.unwrap().data, [bia]);
        let other = owner(Uuid::now_v7());
        let listed = use_case.handle(&other, ListFinanceMembersRequest).await;
        assert_eq!(listed.unwrap().data, []);
        let broker = actor(workspace_id, &[ACCESS_PERMISSION]);
        let refused = use_case.handle(&broker, ListFinanceMembersRequest).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }
}
