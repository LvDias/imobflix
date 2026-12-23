use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Duration;
use uuid::Uuid;

use super::authorize;
use crate::application::audit::contact_revealed;
use crate::application::ports::{Limit, Limits};
use crate::application::repositories::traits::{ContactExport, PrivacyRepository};

const EXPORTS_PER_PERSON: Limit = Limit {
    scope: "customers.exports_per_user",
    max: 10,
    window: Duration::HOUR,
};

pub struct ExportContactRequest {
    pub id: Uuid,
}

pub struct ExportContactResponse {
    pub data: ContactExport,
}

pub struct ExportContactUseCase {
    privacy_repository: Arc<dyn PrivacyRepository>,
    limits: Arc<dyn Limits>,
}

impl ExportContactUseCase {
    pub fn new(privacy_repository: Arc<dyn PrivacyRepository>, limits: Arc<dyn Limits>) -> Self {
        Self {
            privacy_repository,
            limits,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ExportContactRequest,
    ) -> Result<ExportContactResponse, UseCaseError> {
        authorize(actor)?;
        actor.require("customer:document")?;

        let person = actor.user_id().to_string();
        self.limits
            .reserve(&[(EXPORTS_PER_PERSON, &person)])
            .await?;
        let audit = contact_revealed(actor, request.id, "export")?;
        let data = self
            .privacy_repository
            .export(actor.workspace_id(), request.id, audit)
            .await?;

        Ok(ExportContactResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::{Channel, clock};

    use super::*;
    use crate::application::ports::fakes::InMemoryLimits;
    use crate::application::repositories::fakes::InMemoryPrivacyRepository;
    use crate::enterprise::entities::Contact;
    use crate::test_support::{actor, full_contact_data};

    #[tokio::test]
    async fn only_who_manages_customers_exports_on_the_web_and_each_time_is_audited() {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, full_contact_data(), clock::now()).unwrap();
        let id = contact.id();
        let repository = Arc::new(InMemoryPrivacyRepository::default().with(&contact));
        let use_case =
            ExportContactUseCase::new(repository.clone(), Arc::new(InMemoryLimits::default()));
        let both = ["customer:manage", "customer:document"];
        let machine = Actor::new(
            Uuid::now_v7(),
            workspace_id,
            both.map(Into::into).to_vec(),
            Channel::Mcp,
        );
        for (who, status) in [
            (actor(workspace_id, &["customer:document"]), 403),
            (actor(workspace_id, &["customer:manage"]), 403),
            (machine, 403),
            (actor(Uuid::now_v7(), &both), 404),
        ] {
            let refused = use_case.handle(&who, ExportContactRequest { id }).await;
            assert_eq!(refused.err().unwrap().status(), status);
        }
        assert_eq!(repository.events(), []);

        let manager = actor(workspace_id, &both);
        for _ in 0..EXPORTS_PER_PERSON.max {
            let exported = use_case.handle(&manager, ExportContactRequest { id }).await;
            assert!(exported.unwrap().data.contact == contact);
        }
        let limited = use_case.handle(&manager, ExportContactRequest { id }).await;
        assert_eq!(limited.err().unwrap().status(), 429);
        let events = repository.events();
        assert_eq!(events.len(), EXPORTS_PER_PERSON.max);
        assert_eq!(events[0].payload["action"], "revealed");
        assert_eq!(events[0].payload["changes"], json!({ "field": "export" }));
    }
}
