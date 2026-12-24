use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::audit::ownership_request_event;
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{NewOwnershipRequest, OwnershipRequestRepository};
use crate::enterprise::entities::AgencyMember;
use crate::enterprise::value_objects::text;

const MAX_REASON: usize = 500;

pub struct RequestOwnershipRequest {
    pub contact_id: Uuid,
    pub reason: Option<String>,
}

pub struct RequestOwnershipResponse {
    pub id: Uuid,
}

pub struct RequestOwnershipUseCase {
    requests: Arc<dyn OwnershipRequestRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl RequestOwnershipUseCase {
    pub fn new(
        requests: Arc<dyn OwnershipRequestRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self { requests, members }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RequestOwnershipRequest,
    ) -> Result<RequestOwnershipResponse, UseCaseError> {
        actor.require("customer:write")?;
        actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
        let reason = text::paragraph("reason", request.reason, MAX_REASON)?;
        let members = self.members.list(actor.workspace_id()).await?;
        let team: Vec<_> = members
            .into_iter()
            .filter(|member| member.is_active)
            .map(|member| AgencyMember {
                id: member.id,
                is_manager: member.sees_all_customers,
            })
            .collect();
        let request = NewOwnershipRequest {
            contact_id: request.contact_id,
            reason,
            team: &team,
        };
        let audit = |step| ownership_request_event(actor, step);
        let id = self
            .requests
            .open(actor.into(), actor.user_id(), request, &audit)
            .await?;

        Ok(RequestOwnershipResponse { id })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::fakes::InMemoryOwnershipRequestRepository;
    use crate::test_support::{actor, broker, member};

    #[tokio::test]
    async fn only_in_an_agency_and_the_reason_stays_out_of_the_audit() {
        let workspace_id = Uuid::now_v7();
        let bia = broker(workspace_id);
        let requests = Arc::new(InMemoryOwnershipRequestRepository::brought_by(
            bia.agency_member_id().unwrap(),
        ));
        let team = |is_active| {
            let members =
                InMemoryMemberDirectory::default().with(workspace_id, member("Ana", is_active));
            RequestOwnershipUseCase::new(requests.clone(), Arc::new(members))
        };
        let request = |reason: String| RequestOwnershipRequest {
            contact_id: Uuid::now_v7(),
            reason: Some(reason),
        };
        let individual = actor(workspace_id, &["customer:write"]);
        let reader = actor(workspace_id, &[]).in_agency(Uuid::now_v7());
        for (who, is_active, reason, status) in [
            (&individual, true, "x".into(), 403),
            (&reader, true, "x".into(), 403),
            (&bia, true, "x".repeat(501), 422),
            (&bia, false, "x".into(), 409),
        ] {
            let refused = team(is_active).handle(who, request(reason)).await;
            assert_eq!(refused.err().unwrap().status(), status);
        }
        assert_eq!(requests.audits(), []);

        let secret = "Conheci numa visita".to_string();
        team(true).handle(&bia, request(secret)).await.unwrap();
        let [audit] = requests.audits().try_into().unwrap();
        assert_eq!(audit.payload["changes"]["ownership_request"], "open");
        assert_eq!(audit.payload["changes"]["requested_ownership"], "agency");
        assert!(!audit.payload.to_string().contains("visita"));
    }
}
