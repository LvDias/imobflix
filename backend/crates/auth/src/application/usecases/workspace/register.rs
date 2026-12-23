use std::sync::Arc;

use serde_json::json;
use shared_kernel::{
    AuditAction, AuditChanges, AuditEntry, Channel, OutboxEvent, SignedInUser, UseCaseError,
    WORKSPACE_CREATED, clock,
};
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::{
    MembershipRepository, WorkspaceInsertion, WorkspaceRepository,
};
use crate::enterprise::entities::{Member, MemberData, Workspace};
use crate::enterprise::value_objects::{Document, DocumentType, RateLimit, Role};

pub struct RegisterWorkspaceRequest {
    pub name: String,
    pub document_type: String,
    pub document: String,
    pub channel: Channel,
}

#[derive(Debug)]
pub struct RegisterWorkspaceResponse {
    pub data: Workspace,
}

pub struct RegisterWorkspaceUseCase {
    workspace_repository: Arc<dyn WorkspaceRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
    rate_limiter: Arc<RateLimiter>,
    refused_documents: RateLimit,
}

impl RegisterWorkspaceUseCase {
    pub fn new(
        workspace_repository: Arc<dyn WorkspaceRepository>,
        membership_repository: Arc<dyn MembershipRepository>,
        rate_limiter: Arc<RateLimiter>,
        refused_documents: RateLimit,
    ) -> Self {
        Self {
            workspace_repository,
            membership_repository,
            rate_limiter,
            refused_documents,
        }
    }

    pub async fn handle(
        &self,
        user: SignedInUser,
        request: RegisterWorkspaceRequest,
    ) -> Result<RegisterWorkspaceResponse, UseCaseError> {
        if let Some(data) = self.workspace_repository.find_owned(user.user_id).await? {
            return Ok(RegisterWorkspaceResponse { data });
        }
        if !self
            .membership_repository
            .list(user.user_id)
            .await?
            .is_empty()
        {
            return Err(already_member());
        }
        let now = clock::now();
        let document_type = DocumentType::parse(&request.document_type).ok_or_else(|| {
            UseCaseError::validation("document_type", "Escolha pessoa física ou jurídica.")
        })?;
        let document = Document::parse(document_type, &request.document)?;
        let workspace = Workspace::new(&request.name, document, now)?;
        let owner = Member::new(MemberData {
            workspace_id: workspace.id(),
            user_id: user.user_id,
            role: Role::Owner,
            finance_granted: false,
        })?;
        let events = [
            created_event(&workspace)?,
            AuditEntry::new(
                &owner.actor(request.channel),
                AuditAction::Created,
                "workspace",
                workspace.id(),
                AuditChanges::new()
                    .value("name", workspace.name())
                    .value("holder_document_type", document_type.as_str())
                    .masked("holder_document", workspace.holder_document().number()),
            )
            .into_event(workspace.id())?,
        ];

        let reservation = self
            .rate_limiter
            .reserve(&[(self.refused_documents, &user.user_id.to_string())], now)
            .await?;
        let result = self
            .insert(workspace, &owner, user.session_id, &events)
            .await;
        if !matches!(result, Err(UseCaseError::Validation { .. })) {
            self.rate_limiter.release(reservation).await?;
        }
        result.map(|data| RegisterWorkspaceResponse { data })
    }

    async fn insert(
        &self,
        workspace: Workspace,
        owner: &Member,
        session_id: Uuid,
        events: &[OutboxEvent],
    ) -> Result<Workspace, UseCaseError> {
        let outcome = self
            .workspace_repository
            .insert(&workspace, owner, session_id, events)
            .await?;
        if outcome == WorkspaceInsertion::Inserted {
            return Ok(workspace);
        }
        if let Some(owned) = self
            .workspace_repository
            .find_owned(owner.user_id())
            .await?
        {
            return Ok(owned);
        }
        Err(match outcome {
            WorkspaceInsertion::AlreadyMember => already_member(),
            _ => UseCaseError::validation(
                "document",
                "Não foi possível usar este documento. Fale com o suporte.",
            ),
        })
    }
}

fn already_member() -> UseCaseError {
    UseCaseError::Conflict("user already has a workspace".into())
}

fn created_event(workspace: &Workspace) -> Result<OutboxEvent, UseCaseError> {
    let occurred_at = workspace
        .created_at()
        .format(&Rfc3339)
        .map_err(|error| UseCaseError::Internal(error.to_string()))?;
    Ok(OutboxEvent::new(
        workspace.id(),
        WORKSPACE_CREATED,
        json!({ "workspace_id": workspace.id(), "occurred_at": occurred_at }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::limits::AuthLimits;
    use crate::application::repositories::fakes::{
        InMemoryAccountStore, InMemoryRateLimitRepository,
    };
    use crate::test_support::secrets;

    fn use_case(store: &Arc<InMemoryAccountStore>) -> RegisterWorkspaceUseCase {
        RegisterWorkspaceUseCase::new(
            store.clone(),
            store.clone(),
            Arc::new(RateLimiter::new(
                Arc::new(InMemoryRateLimitRepository::default()),
                secrets(),
            )),
            AuthLimits::default().refused_documents_per_user,
        )
    }

    fn user() -> SignedInUser {
        SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        }
    }

    fn request(document: &str) -> RegisterWorkspaceRequest {
        RegisterWorkspaceRequest {
            name: "Ana Imóveis".into(),
            document_type: "cpf".into(),
            document: document.into(),
            channel: Channel::Web,
        }
    }

    #[tokio::test]
    async fn the_creator_becomes_owner_and_the_event_and_audit_are_published() {
        let store = Arc::new(InMemoryAccountStore::default());
        let user = user();

        let workspace = use_case(&store)
            .handle(user, request("529.982.247-25"))
            .await
            .unwrap()
            .data;

        let state = store.state();
        assert_eq!(state.members[0].user_id(), user.user_id);
        assert_eq!(state.members[0].role(), Role::Owner);
        let [created, audit] = &state.events[..] else {
            panic!("expected two events");
        };
        assert_eq!(created.event_type, WORKSPACE_CREATED);
        assert_eq!(created.workspace_id, workspace.id());
        assert_eq!(created.payload["workspace_id"], json!(workspace.id()));
        assert!(created.payload["occurred_at"].is_string());
        assert_eq!(audit.workspace_id, workspace.id());
        assert_eq!(audit.payload["actor_id"], json!(user.user_id));
        assert_eq!(audit.payload["changes"]["holder_document"], "•••••••••25");
    }

    #[tokio::test]
    async fn repeating_the_request_returns_the_workspace_already_created() {
        let store = Arc::new(InMemoryAccountStore::default());
        let use_case = use_case(&store);
        let user = user();
        let first = use_case.handle(user, request("52998224725")).await.unwrap();

        for document in ["52998224725", "11144477735", ""] {
            let again = use_case.handle(user, request(document)).await.unwrap();
            assert_eq!(again.data, first.data);
        }
        assert_eq!(store.state().workspaces.len(), 1);
        assert_eq!(store.state().events.len(), 2);
    }

    #[tokio::test]
    async fn a_document_in_use_is_refused_without_a_reason_five_times_a_day() {
        let store = Arc::new(InMemoryAccountStore::default());
        let use_case = use_case(&store);
        use_case
            .handle(user(), request("52998224725"))
            .await
            .unwrap();
        let other = user();

        for _ in 0..7 {
            let error = use_case.handle(other, request("123")).await.unwrap_err();
            assert!(error.body().error.message.starts_with("CPF inválido"));
        }
        for _ in 0..5 {
            let error = use_case
                .handle(other, request("52998224725"))
                .await
                .unwrap_err()
                .body()
                .error;
            assert_eq!(error.field.as_deref(), Some("document"));
            assert_eq!(
                error.message,
                "Não foi possível usar este documento. Fale com o suporte."
            );
        }
        let blocked = use_case.handle(other, request("52998224725")).await;
        assert!(matches!(
            blocked,
            Err(UseCaseError::DailyLimitReached { .. })
        ));
        assert!(
            use_case
                .handle(user(), request("11144477735"))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn a_member_of_another_workspace_cannot_create_one() {
        let store = Arc::new(InMemoryAccountStore::default());
        let user = user();
        let member = Member::new(MemberData {
            workspace_id: Uuid::now_v7(),
            user_id: user.user_id,
            role: Role::Broker,
            finance_granted: false,
        });
        store.state().members.push(member.unwrap());

        let use_case = use_case(&store);
        use_case
            .handle(self::user(), request("52998224725"))
            .await
            .unwrap();

        for document in ["52998224725", "11144477735", "123"] {
            for _ in 0..6 {
                let refused = use_case.handle(user, request(document)).await;
                assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
            }
        }
    }
}
