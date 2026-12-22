use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::AuditRecordRepository;
use crate::enterprise::entities::AuditRecord;

pub const READ_PERMISSION: &str = "audit:read";
pub const READ_FINANCE_PERMISSION: &str = "finance:manage";

pub struct GetAuditRecordRequest {
    pub id: Uuid,
}

pub struct GetAuditRecordResponse {
    pub data: AuditRecord,
}

pub struct GetAuditRecordUseCase {
    audit_record_repository: Arc<dyn AuditRecordRepository>,
}

impl GetAuditRecordUseCase {
    pub fn new(audit_record_repository: Arc<dyn AuditRecordRepository>) -> Self {
        Self {
            audit_record_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetAuditRecordRequest,
    ) -> Result<GetAuditRecordResponse, UseCaseError> {
        actor.require(READ_PERMISSION)?;

        let record = self
            .audit_record_repository
            .find_by_id(actor.workspace_id(), request.id)
            .await?
            .filter(|record| !record.is_finance() || actor.require(READ_FINANCE_PERMISSION).is_ok())
            .ok_or(UseCaseError::NotFound("audit_record"))?;

        Ok(GetAuditRecordResponse { data: record })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemoryAuditRecordRepository;
    use crate::application::usecases::audit_record::test_support::{
        data, finance_reader, nobody, reader,
    };
    use shared_kernel::clock;

    async fn seeded(workspace_id: Uuid) -> (GetAuditRecordUseCase, AuditRecord) {
        let repository = Arc::new(InMemoryAuditRecordRepository::default());
        let record = AuditRecord::new(data(workspace_id, "property", clock::now())).unwrap();
        repository.insert(&record).await.unwrap();
        (GetAuditRecordUseCase::new(repository), record)
    }

    #[tokio::test]
    async fn returns_the_record_of_the_actor_workspace() {
        let workspace_id = Uuid::now_v7();
        let (use_case, record) = seeded(workspace_id).await;

        let response = use_case
            .handle(
                &reader(workspace_id),
                GetAuditRecordRequest { id: record.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data, record);
    }

    #[tokio::test]
    async fn returns_404_for_another_workspace_record() {
        let (use_case, record) = seeded(Uuid::now_v7()).await;

        let error = use_case
            .handle(
                &reader(Uuid::now_v7()),
                GetAuditRecordRequest { id: record.id() },
            )
            .await
            .err()
            .unwrap();

        assert_eq!(error.status().as_u16(), 404);
    }

    #[tokio::test]
    async fn rejects_actor_without_permission_with_403() {
        let workspace_id = Uuid::now_v7();
        let (use_case, record) = seeded(workspace_id).await;

        let error = use_case
            .handle(
                &nobody(workspace_id),
                GetAuditRecordRequest { id: record.id() },
            )
            .await
            .err()
            .unwrap();

        assert_eq!(error.status().as_u16(), 403);
    }

    #[tokio::test]
    async fn a_finance_record_is_404_without_finance_manage() {
        let workspace_id = Uuid::now_v7();
        let repository = Arc::new(InMemoryAuditRecordRepository::default());
        let record = AuditRecord::new(data(workspace_id, "finance.entry", clock::now())).unwrap();
        repository.insert(&record).await.unwrap();
        let use_case = GetAuditRecordUseCase::new(repository);
        let request = || GetAuditRecordRequest { id: record.id() };

        let hidden = use_case.handle(&reader(workspace_id), request()).await;
        let opened = use_case
            .handle(&finance_reader(workspace_id), request())
            .await;

        assert_eq!(hidden.err().unwrap().status().as_u16(), 404);
        assert_eq!(opened.unwrap().data, record);
    }
}
