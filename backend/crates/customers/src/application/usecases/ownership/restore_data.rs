use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::contact_event;
use crate::application::repositories::traits::OwnershipRepository;
use crate::enterprise::entities::{Contact, DataBlock};

const NOTHING_KEPT: &str = "Não há um valor seu para voltar neste dado.";

pub struct RestoreContactDataRequest {
    pub id: Uuid,
    pub version: i64,
    pub block: DataBlock,
}

pub struct RestoreContactDataResponse {
    pub data: Contact,
}

pub struct RestoreContactDataUseCase {
    ownership_repository: Arc<dyn OwnershipRepository>,
}

impl RestoreContactDataUseCase {
    pub fn new(ownership_repository: Arc<dyn OwnershipRepository>) -> Self {
        Self {
            ownership_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RestoreContactDataRequest,
    ) -> Result<RestoreContactDataResponse, UseCaseError> {
        actor.require("customer:write")?;
        if matches!(request.block, DataBlock::Document | DataBlock::Rg) {
            actor.require("customer:document")?;
        }
        let before = self
            .ownership_repository
            .find(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("contact".into()));
        }
        let after = self
            .ownership_repository
            .with_kept_value(actor.into(), &before, request.block)
            .await?
            .ok_or_else(|| UseCaseError::Refused(NOTHING_KEPT.into()))?;
        let audit = contact_event(actor, AuditAction::Updated, Some(&before), &after)?;
        self.ownership_repository
            .restore(actor.into(), &before, &after, request.block, audit)
            .await?;

        Ok(RestoreContactDataResponse { data: after })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{Channel, clock};

    use super::*;
    use crate::application::repositories::fakes::InMemoryOwnershipRepository;
    use crate::test_support::{broker, full_contact_data};

    #[tokio::test]
    async fn the_kept_value_comes_back_and_neither_the_audit_nor_a_refusal_says_it() {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let mut kept = full_contact_data();
        kept.profession = Some("Marceneira".into());
        let repository = InMemoryOwnershipRepository::default()
            .with(&contact)
            .keeping(DataBlock::Profession, kept);
        let repository = Arc::new(repository);
        let use_case = RestoreContactDataUseCase::new(repository.clone());
        let bia = broker(workspace_id);
        let writes = vec!["customer:write".into()];
        let without_document = Actor::new(bia.user_id(), workspace_id, writes, Channel::Web);
        let reader = Actor::new(bia.user_id(), workspace_id, Vec::new(), Channel::Web);
        let request = |id, version, block| RestoreContactDataRequest { id, version, block };
        let id = contact.id();
        for (who, request, status) in [
            (&reader, request(id, 1, DataBlock::Profession), 403),
            (&without_document, request(id, 1, DataBlock::Document), 403),
            (&bia, request(Uuid::now_v7(), 1, DataBlock::Profession), 404),
            (&bia, request(id, 2, DataBlock::Profession), 409),
            (&bia, request(id, 1, DataBlock::Address), 409),
        ] {
            let refused = use_case.handle(who, request).await.err().unwrap();
            assert_eq!(refused.status(), status);
        }
        assert_eq!(repository.audits(), []);

        use_case
            .handle(&bia, request(id, 1, DataBlock::Profession))
            .await
            .unwrap();
        let [saved] = repository.stored().try_into().unwrap();
        assert_eq!(saved.data().profession.as_deref(), Some("Marceneira"));
        let [audit] = repository.audits().try_into().unwrap();
        assert!(!audit.payload.to_string().contains("Marceneira"));
    }
}
