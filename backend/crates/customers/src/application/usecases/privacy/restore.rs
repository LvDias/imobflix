use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use super::authorize;
use crate::application::audit::contact_restored;
use crate::application::repositories::traits::PrivacyRepository;

pub struct RestoreContactRequest {
    pub id: Uuid,
}

pub struct RestoreContactUseCase {
    privacy_repository: Arc<dyn PrivacyRepository>,
}

impl RestoreContactUseCase {
    pub fn new(privacy_repository: Arc<dyn PrivacyRepository>) -> Self {
        Self { privacy_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RestoreContactRequest,
    ) -> Result<(), UseCaseError> {
        authorize(actor)?;

        let audit = contact_restored(actor, request.id)?;
        self.privacy_repository
            .restore(actor.into(), request.id, clock::now(), audit)
            .await
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::Channel;

    use super::*;
    use crate::application::repositories::fakes::InMemoryPrivacyRepository;
    use crate::enterprise::entities::Contact;
    use crate::test_support::{actor, full_contact_data};

    #[tokio::test]
    async fn only_who_can_erase_restores_only_on_the_web_and_the_audit_names_nobody() {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let repository = Arc::new(InMemoryPrivacyRepository::default().with(&contact));
        let use_case = RestoreContactUseCase::new(repository.clone());
        let restore = async |actor: Actor| {
            let restored = use_case.handle(&actor, RestoreContactRequest { id: contact.id() });
            restored.await.map_err(|error| error.status().as_u16())
        };

        let writer = actor(workspace_id, &["customer:read", "customer:write"]);
        assert_eq!(restore(writer).await, Err(403));
        let permissions = vec!["customer:manage".to_string()];
        for channel in [Channel::Mcp, Channel::Assistant] {
            let elsewhere = Actor::new(Uuid::now_v7(), workspace_id, permissions.clone(), channel);
            assert_eq!(restore(elsewhere).await, Err(403));
        }
        let stranger = actor(Uuid::now_v7(), &["customer:manage"]);
        assert_eq!(restore(stranger).await, Err(404));
        assert!(repository.events().is_empty());

        let manager = actor(workspace_id, &["customer:manage"]);
        assert_eq!(restore(manager.clone()).await, Ok(()));
        let events = repository.events();
        assert_eq!(events.len(), 1);
        let audit = &events[0].payload;
        assert_eq!(audit["action"], "updated");
        assert_eq!(audit["entity_id"], json!(contact.id()));
        assert_eq!(audit["actor_id"], json!(manager.user_id()));
        assert_eq!(audit["changes"], json!({ "restored": true }));
        assert_eq!(restore(manager).await, Err(404));
    }
}
