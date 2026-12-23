use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::authorize;
use crate::application::repositories::traits::{PrivacyRepository, SharedDeal};

pub struct PreviewAnonymizationRequest {
    pub id: Uuid,
}

pub struct PreviewAnonymizationResponse {
    pub data: Vec<SharedDeal>,
}

pub struct PreviewAnonymizationUseCase {
    privacy_repository: Arc<dyn PrivacyRepository>,
}

impl PreviewAnonymizationUseCase {
    pub fn new(privacy_repository: Arc<dyn PrivacyRepository>) -> Self {
        Self { privacy_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewAnonymizationRequest,
    ) -> Result<PreviewAnonymizationResponse, UseCaseError> {
        authorize(actor)?;

        let data = self
            .privacy_repository
            .list_shared_deals(actor.workspace_id(), request.id)
            .await?;

        Ok(PreviewAnonymizationResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::application::repositories::fakes::InMemoryPrivacyRepository;
    use crate::enterprise::entities::Contact;
    use crate::test_support::{actor, full_contact_data};

    #[tokio::test]
    async fn only_who_can_anonymize_sees_the_deals_with_other_people() {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let repository = Arc::new(InMemoryPrivacyRepository::default().with(&contact));
        let use_case = PreviewAnonymizationUseCase::new(repository);
        let preview = async |actor: Actor| {
            let request = PreviewAnonymizationRequest { id: contact.id() };
            let result = use_case.handle(&actor, request).await;
            result.map_err(|error| error.status().as_u16())
        };

        let writer = actor(workspace_id, &["customer:write"]);
        assert_eq!(preview(writer).await.err(), Some(403));
        let stranger = actor(Uuid::now_v7(), &["customer:manage"]);
        assert_eq!(preview(stranger).await.err(), Some(404));
        let manager = actor(workspace_id, &["customer:manage"]);
        assert_eq!(preview(manager).await.unwrap().data.len(), 1);
    }
}
