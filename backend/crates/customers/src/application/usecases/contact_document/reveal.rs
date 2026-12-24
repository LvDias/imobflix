use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, Channel, Storage, UseCaseError};
use uuid::Uuid;

use super::{PERMISSION, find};
use crate::application::audit::contact_document_event;
use crate::application::ports::{Limit, Limits};
use crate::application::repositories::traits::ContactDocumentRepository;

pub const URL_LIFETIME: std::time::Duration = std::time::Duration::from_secs(2 * 60);
pub const OPENINGS_PER_PERSON: Limit = Limit {
    scope: "customers.document_openings_per_user",
    max: 60,
    window: time::Duration::HOUR,
};

pub struct RevealContactDocumentRequest {
    pub id: Uuid,
}

pub struct RevealContactDocumentResponse {
    pub data: String,
}

pub struct RevealContactDocumentUseCase {
    contact_document_repository: Arc<dyn ContactDocumentRepository>,
    storage: Arc<dyn Storage>,
    limits: Arc<dyn Limits>,
}

impl RevealContactDocumentUseCase {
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
        request: RevealContactDocumentRequest,
    ) -> Result<RevealContactDocumentResponse, UseCaseError> {
        actor.require(PERMISSION)?;
        if actor.channel() != Channel::Web {
            return Err(UseCaseError::Forbidden);
        }

        let person = actor.user_id().to_string();
        self.limits
            .reserve(&[(OPENINGS_PER_PERSON, &person)])
            .await?;
        let repository = self.contact_document_repository.as_ref();
        let document = find(repository, actor.into(), request.id).await?;
        let url = self
            .storage
            .presigned_get(actor.workspace_id(), document.storage_key(), URL_LIFETIME)
            .await?;
        let audit = contact_document_event(actor, AuditAction::Revealed, &document)?;
        repository.record_reveal(audit).await?;

        Ok(RevealContactDocumentResponse { data: url })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::test_support::{Scenario, scenario};
    use super::*;
    use crate::application::ports::fakes::InMemoryLimits;
    use crate::application::repositories::fakes::InMemoryContactDocumentRepository;
    use crate::test_support::actor;

    struct Opening {
        repository: Arc<InMemoryContactDocumentRepository>,
        use_case: RevealContactDocumentUseCase,
        id: Uuid,
    }

    fn opening(scenario: &mut Scenario) -> Opening {
        let repository = Arc::new(std::mem::take(&mut scenario.repository));
        Opening {
            use_case: RevealContactDocumentUseCase::new(
                repository.clone(),
                scenario.storage.clone(),
                Arc::new(InMemoryLimits::default()),
            ),
            repository,
            id: scenario.document.id(),
        }
    }

    impl Opening {
        async fn open(&self, who: &Actor) -> Result<String, u16> {
            self.use_case
                .handle(who, RevealContactDocumentRequest { id: self.id })
                .await
                .map(|response| response.data)
                .map_err(|error| error.status().as_u16())
        }
    }

    #[tokio::test]
    async fn the_link_lasts_two_minutes_and_each_opening_is_audited() {
        let mut scenario = scenario().await;
        let opening = opening(&mut scenario);

        for _ in 0..60 {
            let url = opening.open(&scenario.broker).await.unwrap();
            assert!(url.contains(scenario.document.storage_key()));
            assert!(url.ends_with("expires_in=120"));
        }

        let audits = opening.repository.audits();
        assert_eq!(audits.len(), 60);
        assert_eq!(audits[0].payload["action"], "revealed");
        assert_eq!(audits[0].payload["entity_id"], json!(opening.id));
        assert_eq!(opening.open(&scenario.broker).await, Err(429));
        assert_eq!(opening.repository.audits().len(), 60);
    }

    #[tokio::test]
    async fn nothing_opens_without_permission_web_channel_workspace_or_audit() {
        let mut first = scenario().await;
        let workspace_id = first.document.workspace_id();
        let web = opening(&mut first);
        let assistant = actor(workspace_id, &["customer:read", "customer:write"]);
        let stranger = actor(Uuid::now_v7(), &["customer:document"]);
        let permissions = vec!["customer:document".into()];
        let mcp = Actor::new(Uuid::now_v7(), workspace_id, permissions, Channel::Mcp);
        for (who, status) in [(&assistant, 403), (&mcp, 403), (&stranger, 404)] {
            assert_eq!(web.open(who).await, Err(status));
        }
        assert!(web.repository.audits().is_empty());

        let mut second = scenario().await;
        second.repository.fails_to_write = true;
        let unaudited = opening(&mut second);
        assert_eq!(unaudited.open(&second.broker).await, Err(500));
    }
}
