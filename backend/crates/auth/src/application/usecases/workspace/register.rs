use std::sync::Arc;

use serde_json::json;
use shared_kernel::{
    AuditAction, AuditChanges, AuditEntry, Channel, OutboxEvent, SignedInUser, UseCaseError,
    WORKSPACE_CREATED, clock,
};
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::{WorkspaceInsertion, WorkspaceRepository};
use crate::enterprise::entities::{Member, MemberData, Workspace};
use crate::enterprise::value_objects::{
    AccountLimits, Document, DocumentType, RateLimit, Role, WorkspaceKind,
};

pub struct RegisterWorkspaceRequest {
    pub kind: String,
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
    pub workspace_repository: Arc<dyn WorkspaceRepository>,
    pub rate_limiter: Arc<RateLimiter>,
    pub refused_documents: RateLimit,
    pub limits: AccountLimits,
    pub agency_creation_enabled: bool,
}

impl RegisterWorkspaceUseCase {
    pub async fn handle(
        &self,
        user: SignedInUser,
        request: RegisterWorkspaceRequest,
    ) -> Result<RegisterWorkspaceResponse, UseCaseError> {
        let kind = WorkspaceKind::parse(&request.kind)
            .ok_or_else(|| UseCaseError::validation("kind", "Escolha o tipo da conta."))?;
        if kind == WorkspaceKind::Agency && !self.agency_creation_enabled {
            return Err(UseCaseError::AgencyUnavailable);
        }
        let document = DocumentType::parse(&request.document_type)
            .ok_or_else(|| {
                UseCaseError::validation("document_type", "Escolha pessoa física ou jurídica.")
            })
            .and_then(|document_type| Document::parse(document_type, &request.document));
        if let Some(data) = self.repeated(user.user_id, kind, &document).await? {
            return Ok(RegisterWorkspaceResponse { data });
        }
        let now = clock::now();
        let owned = self.workspace_repository.list_owned(user.user_id).await?;
        if let Err(refused) = self.limits.admit(kind, &owned, now) {
            let repeated = self.repeated(user.user_id, kind, &document).await?;
            return repeated
                .map(|data| RegisterWorkspaceResponse { data })
                .ok_or(refused);
        }
        let document = document?;
        let workspace = Workspace::new(&request.name, kind, document, now)?;
        let owner = Member::new(MemberData {
            workspace_id: workspace.id(),
            workspace_kind: kind,
            user_id: user.user_id,
            role: Role::Owner,
            finance_granted: false,
        })?;
        let mut changes = AuditChanges::new()
            .value("name", workspace.name())
            .value("kind", kind.as_str())
            .value(
                "holder_document_type",
                workspace.holder_document().document_type().as_str(),
            )
            .masked("holder_document", workspace.holder_document().number());
        if let Some(hold_days) = workspace.hold_days() {
            changes = changes.value("hold_days", hold_days.days());
        }
        let events = [
            created_event(&workspace)?,
            AuditEntry::new(
                &owner.actor(request.channel),
                AuditAction::Created,
                "workspace",
                workspace.id(),
                changes,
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

    /// Asked again when a limit refuses: the same request, sent twice at once, may have been stored
    /// after the first look.
    async fn repeated(
        &self,
        user_id: Uuid,
        kind: WorkspaceKind,
        document: &Result<Document, UseCaseError>,
    ) -> Result<Option<Workspace>, UseCaseError> {
        let Ok(document) = document else {
            return Ok(None);
        };
        self.workspace_repository
            .find_owned(user_id, kind, document)
            .await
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
            .insert(&workspace, owner, session_id, events, &self.limits)
            .await?;
        match outcome {
            WorkspaceInsertion::Inserted => Ok(workspace),
            WorkspaceInsertion::AlreadyOwned => self
                .workspace_repository
                .find_owned(
                    owner.user_id(),
                    workspace.kind(),
                    workspace.holder_document(),
                )
                .await?
                .ok_or(UseCaseError::NotFound("workspace")),
            WorkspaceInsertion::DocumentTaken => Err(UseCaseError::validation(
                "document",
                "Não foi possível usar este documento. Fale com o suporte.",
            )),
        }
    }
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
    use std::sync::Mutex;

    use async_trait::async_trait;

    use super::*;
    use crate::application::limits::AuthLimits;
    use crate::application::repositories::fakes::{
        InMemoryAccountStore, InMemoryRateLimitRepository,
    };
    use crate::enterprise::value_objects::OwnedAccount;
    use crate::test_support::secrets;

    fn use_case(store: &Arc<InMemoryAccountStore>) -> RegisterWorkspaceUseCase {
        use_case_with(store, false)
    }

    fn use_case_with(
        store: &Arc<InMemoryAccountStore>,
        agency_creation_enabled: bool,
    ) -> RegisterWorkspaceUseCase {
        use_case_over(store.clone(), agency_creation_enabled)
    }

    fn use_case_over(
        workspace_repository: Arc<dyn WorkspaceRepository>,
        agency_creation_enabled: bool,
    ) -> RegisterWorkspaceUseCase {
        let limits = AuthLimits::default();
        RegisterWorkspaceUseCase {
            workspace_repository,
            rate_limiter: Arc::new(RateLimiter::new(
                Arc::new(InMemoryRateLimitRepository::default()),
                secrets(),
            )),
            refused_documents: limits.refused_documents_per_user,
            limits: limits.accounts,
            agency_creation_enabled,
        }
    }

    /// Between `find_owned` and `list_owned` of a request, stores the other one.
    struct OtherInBetween {
        store: Arc<InMemoryAccountStore>,
        other: Mutex<Option<(SignedInUser, RegisterWorkspaceRequest)>>,
    }

    #[async_trait]
    impl WorkspaceRepository for OtherInBetween {
        async fn insert(
            &self,
            workspace: &Workspace,
            owner: &Member,
            session_id: Uuid,
            events: &[OutboxEvent],
            limits: &AccountLimits,
        ) -> Result<WorkspaceInsertion, UseCaseError> {
            let store = &self.store;
            store
                .insert(workspace, owner, session_id, events, limits)
                .await
        }

        async fn find_by_id(&self, id: Uuid) -> Result<Option<Workspace>, UseCaseError> {
            WorkspaceRepository::find_by_id(&*self.store, id).await
        }

        async fn find_owned(
            &self,
            user_id: Uuid,
            kind: WorkspaceKind,
            document: &Document,
        ) -> Result<Option<Workspace>, UseCaseError> {
            self.store.find_owned(user_id, kind, document).await
        }

        async fn list_owned(&self, user_id: Uuid) -> Result<Vec<OwnedAccount>, UseCaseError> {
            let other = self.other.lock().unwrap().take();
            if let Some((user, request)) = other {
                let stored = use_case_with(&self.store, true).handle(user, request).await;
                stored.unwrap();
            }
            self.store.list_owned(user_id).await
        }
    }

    fn user() -> SignedInUser {
        SignedInUser {
            user_id: Uuid::now_v7(),
            session_id: Uuid::now_v7(),
        }
    }

    fn request(document: &str) -> RegisterWorkspaceRequest {
        RegisterWorkspaceRequest {
            kind: "individual".into(),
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
    async fn only_the_same_document_returns_the_workspace_already_created() {
        let store = Arc::new(InMemoryAccountStore::default());
        let use_case = use_case(&store);
        let user = user();
        let first = use_case.handle(user, request("52998224725")).await.unwrap();

        for document in ["52998224725", "529.982.247-25"] {
            let again = use_case.handle(user, request(document)).await.unwrap();
            assert_eq!(again.data, first.data);
        }
        use_case
            .handle(self::user(), request("39053344705"))
            .await
            .unwrap();
        for document in ["39053344705", "11144477735", "123", ""] {
            for _ in 0..6 {
                let refused = use_case.handle(user, request(document)).await;
                assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
            }
        }
        assert_eq!(store.state().workspaces.len(), 2);
        assert_eq!(store.state().events.len(), 4);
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
    async fn a_member_of_another_account_creates_their_own() {
        let store = Arc::new(InMemoryAccountStore::default());
        let user = user();
        let member = Member::new(MemberData {
            workspace_id: Uuid::now_v7(),
            workspace_kind: WorkspaceKind::Individual,
            user_id: user.user_id,
            role: Role::Broker,
            finance_granted: false,
        });
        store.state().members.push(member.unwrap());

        let created = use_case(&store).handle(user, request("52998224725")).await;

        assert!(created.is_ok());
        assert_eq!(store.state().members.len(), 2);
    }

    #[tokio::test]
    async fn the_fourth_agency_of_the_day_is_refused_before_its_document_is_read() {
        let store = Arc::new(InMemoryAccountStore::default());
        let use_case = use_case_with(&store, true);
        let agency = |document: &str| RegisterWorkspaceRequest {
            kind: "agency".into(),
            document_type: "cnpj".into(),
            ..request(document)
        };
        let owner = user();
        for document in ["11222333000181", "12ABC34501DE35", "11444777000161"] {
            use_case.handle(owner, agency(document)).await.unwrap();
        }

        for document in ["11222333000181", "11444777000161"] {
            assert!(use_case.handle(owner, agency(document)).await.is_ok());
        }
        for document in ["00000000000191", "123", ""] {
            for _ in 0..6 {
                let refused = use_case.handle(owner, agency(document)).await;
                assert!(matches!(
                    refused,
                    Err(UseCaseError::DailyLimitReached { .. })
                ));
            }
        }
        assert_eq!(store.state().workspaces.len(), 3);
        assert!(use_case.handle(owner, request("52998224725")).await.is_ok());
    }

    #[tokio::test]
    async fn the_last_account_allowed_asked_twice_at_once_is_created_once_and_given_to_both() {
        let agency = |document: &str| RegisterWorkspaceRequest {
            kind: "agency".into(),
            document_type: "cnpj".into(),
            ..request(document)
        };
        let ask = async |before: &[&str], other, asked| {
            let store = Arc::new(InMemoryAccountStore::default());
            let owner = user();
            let earlier = use_case_with(&store, true);
            for document in before {
                earlier.handle(owner, agency(document)).await.unwrap();
            }
            let in_between = OtherInBetween {
                store: store.clone(),
                other: Mutex::new(Some((owner, other))),
            };
            let use_case = use_case_over(Arc::new(in_between), true);
            let answer = use_case.handle(owner, asked).await;
            let answer = answer.map(|response| response.data);
            let state = store.state();
            assert_eq!(state.workspaces.len(), before.len() + 1);
            assert_eq!(state.events.len(), 2 * (before.len() + 1));
            (answer, state.workspaces.last().unwrap().clone())
        };
        let two = ["11222333000181", "12ABC34501DE35"];
        let third = "11444777000161";

        let (given, stored) = ask(&two, agency(third), agency(third)).await;
        assert_eq!(given.unwrap(), stored);
        let (given, stored) = ask(&[], request("52998224725"), request("52998224725")).await;
        assert_eq!(given.unwrap(), stored);

        for document in ["00000000000191", "123", ""] {
            let (refused, _) = ask(&two, agency(third), agency(document)).await;
            assert!(matches!(
                refused,
                Err(UseCaseError::DailyLimitReached { .. })
            ));
        }
    }

    #[tokio::test]
    async fn an_agency_is_refused_while_off_and_needs_a_cnpj_when_on() {
        let store = Arc::new(InMemoryAccountStore::default());
        let agency = |document_type: &str, document: &str| RegisterWorkspaceRequest {
            kind: "agency".into(),
            document_type: document_type.into(),
            ..request(document)
        };
        let off = use_case(&store);
        for (document_type, document) in [("cnpj", "11222333000181"), ("cpf", "123"), ("", "")] {
            let refused = off.handle(user(), agency(document_type, document)).await;
            assert!(matches!(refused, Err(UseCaseError::AgencyUnavailable)));
        }
        let unknown = RegisterWorkspaceRequest {
            kind: "team".into(),
            ..request("52998224725")
        };
        let error = off.handle(user(), unknown).await.unwrap_err().body().error;
        assert_eq!(error.field.as_deref(), Some("kind"));

        let on = use_case_with(&store, true);
        let refused = on.handle(user(), agency("cpf", "52998224725")).await;
        let error = refused.unwrap_err().body().error;
        assert_eq!(error.field.as_deref(), Some("document_type"));
        assert!(store.state().workspaces.is_empty());

        let owner = user();
        let created = on.handle(owner, agency("cnpj", "11222333000181")).await;
        let created = created.unwrap().data;
        assert_eq!(created.kind(), WorkspaceKind::Agency);
        let audit = store.state().events[1].payload.clone();
        assert_eq!(audit["changes"]["kind"], "agency");
        let again = on.handle(owner, agency("cnpj", "11.222.333/0001-81")).await;
        assert_eq!(again.unwrap().data, created);
        let individual = RegisterWorkspaceRequest {
            document_type: "cnpj".into(),
            ..request("11222333000181")
        };
        let other_kind = on.handle(owner, individual).await;
        let error = other_kind.unwrap_err().body().error;
        assert_eq!(error.field.as_deref(), Some("document"));
    }
}
