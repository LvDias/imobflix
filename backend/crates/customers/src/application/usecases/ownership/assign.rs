use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::authorize_agency_manager;
use crate::application::audit::contact_assigned;
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::OwnershipRepository;

pub struct AssignContactRequest {
    pub id: Uuid,
    pub version: i64,
    pub assignee_id: Option<Uuid>,
}

pub struct AssignContactResponse {
    pub version: i64,
}

pub struct AssignContactUseCase {
    ownership_repository: Arc<dyn OwnershipRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl AssignContactUseCase {
    pub fn new(
        ownership_repository: Arc<dyn OwnershipRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            ownership_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AssignContactRequest,
    ) -> Result<AssignContactResponse, UseCaseError> {
        authorize_agency_manager(actor)?;
        actor.require("customer:write")?;

        let contact = self
            .ownership_repository
            .find(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        if contact.version() != request.version {
            return Err(UseCaseError::Conflict("contact".into()));
        }
        if let Some(id) = request.assignee_id {
            let members = self.members.list(actor.workspace_id()).await?;
            if !members
                .iter()
                .any(|member| member.id == id && member.is_active)
            {
                return Err(UseCaseError::validation(
                    "assignee_id",
                    "Escolha um responsável que faz parte da conta.",
                ));
            }
        }
        let audit = |before| contact_assigned(actor, request.id, before, request.assignee_id);
        let version = self
            .ownership_repository
            .assign(actor.into(), &contact, request.assignee_id, &audit)
            .await?;

        Ok(AssignContactResponse { version })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::clock;

    use super::*;
    use crate::application::ports::Member;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::fakes::InMemoryOwnershipRepository;
    use crate::enterprise::entities::Contact;
    use crate::test_support::{actor, broker, full_contact_data};

    #[tokio::test]
    async fn only_who_runs_an_agency_chooses_an_active_person_and_the_audit_has_the_id() {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let member = |is_active| Member {
            id: Uuid::now_v7(),
            user_id: Uuid::now_v7(),
            name: "Bia Inventada".into(),
            is_owner: false,
            is_active,
            is_in_agency: true,
            sees_all_customers: false,
        };
        let [bia, gone] = [member(true), member(false)];
        let members = InMemoryMemberDirectory::default()
            .with(workspace_id, bia.clone())
            .with(workspace_id, gone.clone());
        let repository = Arc::new(InMemoryOwnershipRepository::default().with(&contact));
        let use_case = AssignContactUseCase::new(repository.clone(), Arc::new(members));
        let individual = actor(workspace_id, &["customer:write"]);
        let manager = individual.clone().in_agency(Uuid::now_v7());
        let reader = actor(workspace_id, &[]).in_agency(Uuid::now_v7());
        let request = |id, version, assignee_id| AssignContactRequest {
            id,
            version,
            assignee_id,
        };
        let (id, chosen) = (contact.id(), Some(bia.id));
        for (who, request, status) in [
            (&broker(workspace_id), request(id, 1, chosen), 403),
            (&individual, request(id, 1, chosen), 403),
            (&reader, request(id, 1, chosen), 403),
            (&manager, request(Uuid::now_v7(), 1, chosen), 404),
            (&manager, request(id, 2, chosen), 409),
            (&manager, request(id, 1, Some(gone.id)), 422),
            (&manager, request(id, 1, Some(bia.user_id)), 422),
        ] {
            let refused = use_case.handle(who, request).await.err().unwrap();
            assert_eq!(refused.status(), status);
        }
        assert_eq!(repository.audits(), []);

        for assignee in [chosen, None] {
            use_case
                .handle(&manager, request(id, 1, assignee))
                .await
                .unwrap();
        }
        let changes = repository
            .audits()
            .into_iter()
            .map(|event| event.payload["changes"].clone())
            .collect::<Vec<_>>();
        assert_eq!(
            changes,
            [
                json!({ "previous_assignee_member_id": null, "assignee_member_id": bia.id }),
                json!({ "previous_assignee_member_id": null, "assignee_member_id": null })
            ]
        );
    }
}
