use std::sync::Arc;

use shared_kernel::{Actor, Channel, UseCaseError};
use time::Duration;
use uuid::Uuid;

use crate::application::audit::contact_revealed;
use crate::application::ports::{Limit, Limits};
use crate::application::repositories::traits::ContactRepository;

const REVEALS_PER_PERSON: Limit = Limit {
    scope: "customers.reveals_per_user",
    max: 30,
    window: Duration::HOUR,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevealableField {
    Document,
    Rg,
}

impl RevealableField {
    fn as_str(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Rg => "rg",
        }
    }
}

pub struct RevealContactFieldRequest {
    pub id: Uuid,
    pub field: RevealableField,
}

pub struct RevealContactFieldResponse {
    pub data: String,
}

pub struct RevealContactFieldUseCase {
    contact_repository: Arc<dyn ContactRepository>,
    limits: Arc<dyn Limits>,
}

impl RevealContactFieldUseCase {
    pub fn new(contact_repository: Arc<dyn ContactRepository>, limits: Arc<dyn Limits>) -> Self {
        Self {
            contact_repository,
            limits,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RevealContactFieldRequest,
    ) -> Result<RevealContactFieldResponse, UseCaseError> {
        actor.require("customer:document")?;
        if actor.channel() != Channel::Web {
            return Err(UseCaseError::Forbidden);
        }

        let person = actor.user_id().to_string();
        self.limits
            .reserve(&[(REVEALS_PER_PERSON, &person)])
            .await?;
        let record = self
            .contact_repository
            .find(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        let contact = record.contact.data();
        let value = match request.field {
            RevealableField::Document => contact.document.as_ref().map(|value| value.number()),
            RevealableField::Rg => contact.rg.as_ref().map(|value| value.number()),
        }
        .ok_or(UseCaseError::NotFound("contact field"))?;

        let audit = contact_revealed(actor, request.id, request.field.as_str())?;
        self.contact_repository.record_reveal(audit).await?;

        Ok(RevealContactFieldResponse { data: value.into() })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::clock;

    use super::*;
    use crate::application::ports::fakes::InMemoryLimits;
    use crate::application::repositories::fakes::InMemoryContactRepository;
    use crate::enterprise::entities::{Contact, ContactData};
    use crate::test_support::{actor, full_contact_data};

    struct Scenario {
        repository: Arc<InMemoryContactRepository>,
        use_case: RevealContactFieldUseCase,
        id: Uuid,
        workspace_id: Uuid,
    }

    fn scenario(data: ContactData, fails_to_audit: bool) -> Scenario {
        let workspace_id = Uuid::now_v7();
        let contact = Contact::new(workspace_id, data, clock::now()).unwrap();
        let mut repository = InMemoryContactRepository::default().with(&contact);
        repository.fails_to_audit = fails_to_audit;
        let repository = Arc::new(repository);
        Scenario {
            use_case: RevealContactFieldUseCase::new(
                repository.clone(),
                Arc::new(InMemoryLimits::default()),
            ),
            repository,
            id: contact.id(),
            workspace_id,
        }
    }

    impl Scenario {
        async fn reveal(&self, who: &Actor, field: RevealableField) -> Result<String, u16> {
            self.use_case
                .handle(who, RevealContactFieldRequest { id: self.id, field })
                .await
                .map(|revealed| revealed.data)
                .map_err(|error| error.status().as_u16())
        }
    }

    #[tokio::test]
    async fn returns_the_value_and_audits_only_the_name_of_the_field() {
        let scenario = scenario(full_contact_data(), false);
        let broker = actor(scenario.workspace_id, &["customer:document"]);

        let document = scenario.reveal(&broker, RevealableField::Document).await;
        assert_eq!(document.unwrap(), "52998224725");
        let rg = scenario.reveal(&broker, RevealableField::Rg).await;
        assert_eq!(rg.unwrap(), "1234567");

        let audits = scenario.repository.audits();
        for (audit, field) in audits.iter().zip(["document", "rg"]) {
            assert_eq!(audit.payload["action"], "revealed");
            assert_eq!(audit.payload["entity_id"], json!(scenario.id));
            assert_eq!(audit.payload["changes"], json!({ "field": field }));
        }
        assert_eq!(audits.len(), 2);
    }

    #[tokio::test]
    async fn a_person_reveals_at_most_thirty_values_per_hour() {
        let scenario = scenario(full_contact_data(), false);
        let broker = actor(scenario.workspace_id, &["customer:document"]);
        for _ in 0..30 {
            let revealed = scenario.reveal(&broker, RevealableField::Rg).await;
            assert!(revealed.is_ok());
        }
        let over = scenario.reveal(&broker, RevealableField::Document).await;
        assert_eq!(over, Err(429));
        assert_eq!(scenario.repository.audits().len(), 30);
        let other = actor(scenario.workspace_id, &["customer:document"]);
        assert!(scenario.reveal(&other, RevealableField::Rg).await.is_ok());
    }

    #[tokio::test]
    async fn nothing_leaves_without_permission_web_channel_audit_or_value() {
        let full = scenario(full_contact_data(), false);
        let assistant = actor(full.workspace_id, &["customer:read", "customer:write"]);
        let stranger = actor(Uuid::now_v7(), &["customer:document"]);
        let assistant_app = Actor::new(
            Uuid::now_v7(),
            full.workspace_id,
            vec!["customer:document".into()],
            Channel::Mcp,
        );
        for (who, status) in [(&assistant, 403), (&assistant_app, 403), (&stranger, 404)] {
            let refused = full.reveal(who, RevealableField::Document).await;
            assert_eq!(refused, Err(status));
        }
        assert!(full.repository.audits().is_empty());

        let empty = ContactData {
            rg: None,
            ..full_contact_data()
        };
        let empty = scenario(empty, false);
        let broker = actor(empty.workspace_id, &["customer:document"]);
        assert_eq!(empty.reveal(&broker, RevealableField::Rg).await, Err(404));

        let unaudited = scenario(full_contact_data(), true);
        let broker = actor(unaudited.workspace_id, &["customer:document"]);
        let refused = unaudited.reveal(&broker, RevealableField::Rg).await;
        assert_eq!(refused, Err(500));
    }
}
