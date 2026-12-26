use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use uuid::Uuid;

use super::authorize;
use crate::application::repositories::traits::{PrivacyRepository, RestorationPreview};

pub struct PreviewRestorationRequest {
    pub id: Uuid,
}

pub struct PreviewRestorationResponse {
    pub data: RestorationPreview,
}

pub struct PreviewRestorationUseCase {
    privacy_repository: Arc<dyn PrivacyRepository>,
}

impl PreviewRestorationUseCase {
    pub fn new(privacy_repository: Arc<dyn PrivacyRepository>) -> Self {
        Self { privacy_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewRestorationRequest,
    ) -> Result<PreviewRestorationResponse, UseCaseError> {
        authorize(actor)?;

        let data = self
            .privacy_repository
            .preview_restoration(actor.into(), request.id, clock::now())
            .await?;

        Ok(PreviewRestorationResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;

    use super::*;
    use crate::application::repositories::fakes::InMemoryPrivacyRepository;
    use crate::enterprise::entities::Contact;
    use crate::test_support::{actor, full_contact_data};

    #[tokio::test]
    async fn only_who_can_restore_reads_it_and_only_on_the_web() {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let repository = Arc::new(InMemoryPrivacyRepository::default().with(&contact));
        let use_case = PreviewRestorationUseCase::new(repository);
        let permissions = vec!["customer:manage".to_string()];
        let token = Actor::new(Uuid::now_v7(), workspace_id, permissions, Channel::Mcp);
        for (who, expected) in [
            (actor(workspace_id, &["customer:manage"]), Ok(())),
            (actor(workspace_id, &["customer:write"]), Err(403)),
            (token, Err(403)),
            (actor(Uuid::now_v7(), &["customer:manage"]), Err(404)),
        ] {
            let read = use_case.handle(&who, PreviewRestorationRequest { id: contact.id() });
            let read = read.await.map(|_| ());
            assert_eq!(read.map_err(|error| error.status().as_u16()), expected);
        }
    }
}
