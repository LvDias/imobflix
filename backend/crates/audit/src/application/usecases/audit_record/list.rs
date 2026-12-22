use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};

use crate::application::repositories::traits::{AuditRecordFilter, AuditRecordRepository};
use crate::application::usecases::audit_record::get::{READ_FINANCE_PERMISSION, READ_PERMISSION};
use crate::enterprise::entities::AuditRecord;

const MAX_ENTITY_LENGTH: usize = 64;

pub struct ListAuditRecordsRequest {
    pub filter: AuditRecordFilter,
    pub page: PageRequest,
}

pub struct ListAuditRecordsResponse {
    pub data: Vec<AuditRecord>,
    pub meta: PageMeta,
}

pub struct ListAuditRecordsUseCase {
    audit_record_repository: Arc<dyn AuditRecordRepository>,
}

impl ListAuditRecordsUseCase {
    pub fn new(audit_record_repository: Arc<dyn AuditRecordRepository>) -> Self {
        Self {
            audit_record_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListAuditRecordsRequest,
    ) -> Result<ListAuditRecordsResponse, UseCaseError> {
        actor.require(READ_PERMISSION)?;
        if let Some(entity) = &request.filter.entity
            && entity.chars().count() > MAX_ENTITY_LENGTH
        {
            return Err(UseCaseError::validation(
                "entity",
                "A entidade deve ter no máximo 64 caracteres.",
            ));
        }

        let (data, total) = self
            .audit_record_repository
            .list(
                actor.workspace_id(),
                &request.filter,
                actor.require(READ_FINANCE_PERMISSION).is_ok(),
                request.page,
            )
            .await?;

        Ok(ListAuditRecordsResponse {
            data,
            meta: request.page.meta(total),
        })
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
    use time::Duration;
    use uuid::Uuid;

    #[tokio::test]
    async fn lists_newest_first_filtered_and_paginated_within_the_workspace() {
        let repository = Arc::new(InMemoryAuditRecordRepository::default());
        let workspace_id = Uuid::now_v7();
        let now = clock::now();
        let older =
            AuditRecord::new(data(workspace_id, "property", now - Duration::minutes(5))).unwrap();
        let newer = AuditRecord::new(data(workspace_id, "property", now)).unwrap();
        let other_entity = AuditRecord::new(data(workspace_id, "customer", now)).unwrap();
        let other_workspace_id = Uuid::now_v7();
        let other_workspace = AuditRecord::new(data(other_workspace_id, "property", now)).unwrap();
        for record in [&older, &newer, &other_entity] {
            repository.insert(record).await.unwrap();
        }
        repository.insert(&other_workspace).await.unwrap();
        let use_case = ListAuditRecordsUseCase::new(repository);

        let response = use_case
            .handle(
                &reader(workspace_id),
                ListAuditRecordsRequest {
                    filter: AuditRecordFilter {
                        entity: Some("property".into()),
                        entity_id: None,
                    },
                    page: PageRequest::new(Some(1), Some(1)).unwrap(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, vec![newer]);
        assert_eq!(
            response.meta,
            PageMeta {
                page: 1,
                per_page: 1,
                total: 2
            }
        );
    }

    #[tokio::test]
    async fn filters_by_entity_id() {
        let repository = Arc::new(InMemoryAuditRecordRepository::default());
        let workspace_id = Uuid::now_v7();
        let target = AuditRecord::new(data(workspace_id, "property", clock::now())).unwrap();
        let other = AuditRecord::new(data(workspace_id, "property", clock::now())).unwrap();
        repository.insert(&target).await.unwrap();
        repository.insert(&other).await.unwrap();
        let use_case = ListAuditRecordsUseCase::new(repository);

        let response = use_case
            .handle(
                &reader(workspace_id),
                ListAuditRecordsRequest {
                    filter: AuditRecordFilter {
                        entity: None,
                        entity_id: Some(target.entity_id()),
                    },
                    page: PageRequest::default(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data, vec![target]);
    }

    #[tokio::test]
    async fn rejects_entity_above_64_chars_with_422() {
        let use_case =
            ListAuditRecordsUseCase::new(Arc::new(InMemoryAuditRecordRepository::default()));
        let actor = reader(Uuid::now_v7());
        let request = |length| ListAuditRecordsRequest {
            filter: AuditRecordFilter {
                entity: Some("é".repeat(length)),
                entity_id: None,
            },
            page: PageRequest::default(),
        };

        assert!(use_case.handle(&actor, request(64)).await.is_ok());
        let error = use_case.handle(&actor, request(65)).await.err().unwrap();

        assert_eq!(error.status().as_u16(), 422);
        assert_eq!(error.body().error.field.as_deref(), Some("entity"));
    }

    #[tokio::test]
    async fn rejects_actor_without_permission_with_403() {
        let use_case =
            ListAuditRecordsUseCase::new(Arc::new(InMemoryAuditRecordRepository::default()));

        let error = use_case
            .handle(
                &nobody(Uuid::now_v7()),
                ListAuditRecordsRequest {
                    filter: AuditRecordFilter::default(),
                    page: PageRequest::default(),
                },
            )
            .await
            .err()
            .unwrap();

        assert_eq!(error.status().as_u16(), 403);
    }

    #[tokio::test]
    async fn finance_records_leave_the_list_and_its_total_without_finance_manage() {
        let repository = Arc::new(InMemoryAuditRecordRepository::default());
        let workspace_id = Uuid::now_v7();
        for entity in ["property", "finance.entry"] {
            let record = AuditRecord::new(data(workspace_id, entity, clock::now())).unwrap();
            repository.insert(&record).await.unwrap();
        }
        let use_case = ListAuditRecordsUseCase::new(repository);

        for (actor, total) in [(reader(workspace_id), 1), (finance_reader(workspace_id), 2)] {
            let response = use_case
                .handle(
                    &actor,
                    ListAuditRecordsRequest {
                        filter: AuditRecordFilter::default(),
                        page: PageRequest::default(),
                    },
                )
                .await
                .unwrap();
            assert_eq!(response.meta.total, total);
            assert_eq!(response.data.len() as u64, total);
        }
    }
}
