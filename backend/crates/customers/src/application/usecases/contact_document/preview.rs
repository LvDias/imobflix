use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, Channel, FilePreview, Storage, UseCaseError};
use uuid::Uuid;

use super::{PERMISSION, find};
use crate::application::audit::contact_document_event;
use crate::application::ports::{Limit, Limits};
use crate::application::repositories::traits::ContactDocumentRepository;

pub const PREVIEWS_PER_PERSON: Limit = Limit {
    scope: "customers.document_previews_per_user",
    max: 300,
    window: time::Duration::HOUR,
};

pub struct PreviewContactDocumentRequest {
    pub id: Uuid,
}

pub struct PreviewContactDocumentResponse {
    pub data: FilePreview,
}

pub struct PreviewContactDocumentUseCase {
    contact_document_repository: Arc<dyn ContactDocumentRepository>,
    storage: Arc<dyn Storage>,
    limits: Arc<dyn Limits>,
}

impl PreviewContactDocumentUseCase {
    pub fn new(
        contact_document_repository: Arc<dyn ContactDocumentRepository>,
        storage: Arc<dyn Storage>,
        limits: Arc<dyn Limits>,
    ) -> Self {
        Self {
            contact_document_repository,
            storage,
            limits,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PreviewContactDocumentRequest,
    ) -> Result<PreviewContactDocumentResponse, UseCaseError> {
        actor.require(PERMISSION)?;
        if actor.channel() != Channel::Web {
            return Err(UseCaseError::Forbidden);
        }

        let person = actor.user_id().to_string();
        self.limits
            .reserve(&[(PREVIEWS_PER_PERSON, &person)])
            .await?;
        let repository = self.contact_document_repository.as_ref();
        let document = find(repository, actor.into(), request.id).await?;
        let file = self
            .storage
            .open(actor.workspace_id(), document.storage_key())
            .await?
            .ok_or(UseCaseError::NotFound("contact document"))?;
        let audit = contact_document_event(actor, AuditAction::Previewed, &document)?;
        repository.record_reveal(audit).await?;

        Ok(PreviewContactDocumentResponse {
            data: FilePreview {
                file_type: document.data().file_type,
                file,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use serde_json::json;

    use super::super::test_support::{Scenario, scenario};
    use super::*;
    use crate::application::ports::fakes::InMemoryLimits;
    use crate::application::repositories::fakes::InMemoryContactDocumentRepository;
    use crate::application::usecases::contact_document::reveal::OPENINGS_PER_PERSON;
    use crate::test_support::actor;

    struct Preview {
        repository: Arc<InMemoryContactDocumentRepository>,
        limits: Arc<InMemoryLimits>,
        use_case: PreviewContactDocumentUseCase,
        id: Uuid,
    }

    fn preview(scenario: &mut Scenario) -> Preview {
        let repository = Arc::new(std::mem::take(&mut scenario.repository));
        let limits = Arc::new(InMemoryLimits::default());
        Preview {
            use_case: PreviewContactDocumentUseCase::new(
                repository.clone(),
                scenario.storage.clone(),
                limits.clone(),
            ),
            repository,
            limits,
            id: scenario.document.id(),
        }
    }

    impl Preview {
        async fn see(&self, who: &Actor) -> Result<Vec<u8>, u16> {
            let request = PreviewContactDocumentRequest { id: self.id };
            let seen = self.use_case.handle(who, request).await;
            let preview = seen.map_err(|error| error.status().as_u16())?.data;
            let bytes = to_bytes(preview.file.body, usize::MAX).await.unwrap();
            assert_eq!(bytes.len(), preview.file.size);
            Ok(bytes.to_vec())
        }
    }

    #[tokio::test]
    async fn each_preview_is_audited_as_one_and_counted_apart_from_the_openings() {
        let mut scenario = scenario().await;
        let key = scenario.document.storage_key().to_string();
        let stored = scenario
            .storage
            .get(scenario.document.workspace_id(), &key)
            .unwrap();
        let preview = preview(&mut scenario);

        for _ in 0..300 {
            assert_eq!(preview.see(&scenario.broker).await.unwrap(), stored);
        }

        let audits = preview.repository.audits();
        assert_eq!(audits.len(), 300);
        assert_eq!(audits[0].payload["action"], "previewed");
        assert_eq!(audits[0].payload["entity_id"], json!(preview.id));
        assert_eq!(preview.see(&scenario.broker).await, Err(429));
        assert_eq!(preview.repository.audits().len(), 300);
        let person = scenario.broker.user_id().to_string();
        let opening = [(OPENINGS_PER_PERSON, person.as_str())];
        assert!(preview.limits.reserve(&opening).await.is_ok());
    }

    #[tokio::test]
    async fn nothing_is_handed_over_without_permission_web_channel_workspace_file_or_audit() {
        let mut first = scenario().await;
        let workspace_id = first.document.workspace_id();
        let web = preview(&mut first);
        let assistant = actor(workspace_id, &["customer:read", "customer:write"]);
        let stranger = actor(Uuid::now_v7(), &["customer:document"]);
        let permissions = vec!["customer:document".into()];
        let mcp = Actor::new(Uuid::now_v7(), workspace_id, permissions, Channel::Mcp);
        for (who, status) in [(&assistant, 403), (&mcp, 403), (&stranger, 404)] {
            assert_eq!(web.see(who).await, Err(status));
        }
        let key = first.document.storage_key();
        first.storage.delete(workspace_id, key).await.unwrap();
        assert_eq!(web.see(&first.broker).await, Err(404));
        assert!(web.repository.audits().is_empty());

        let mut second = scenario().await;
        second.repository.fails_to_write = true;
        let unaudited = preview(&mut second);
        assert_eq!(unaudited.see(&second.broker).await, Err(500));
    }
}
