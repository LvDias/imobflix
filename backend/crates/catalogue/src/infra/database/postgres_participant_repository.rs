use std::collections::BTreeSet;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::{Participant, ParticipantRepository};

pub struct PostgresParticipantRepository {
    pool: PgPool,
}

impl PostgresParticipantRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ParticipantRow {
    workspace_id: Uuid,
    partner_whatsapp: String,
    rules_version: i16,
    version: i64,
}

#[async_trait]
impl ParticipantRepository for PostgresParticipantRepository {
    async fn find(&self, workspace_id: Uuid) -> Result<Option<Participant>, UseCaseError> {
        let row: Option<ParticipantRow> = sqlx::query_as(
            "SELECT workspace_id, partner_whatsapp, rules_version, version \
             FROM catalogue.participants WHERE workspace_id = $1",
        )
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| Participant {
            workspace_id: row.workspace_id,
            partner_whatsapp: row.partner_whatsapp,
            rules_version: row.rules_version,
            version: row.version,
        }))
    }

    async fn accepted(
        &self,
        workspace_ids: &[Uuid],
        rules_version: i16,
    ) -> Result<BTreeSet<Uuid>, UseCaseError> {
        let accepted: Vec<Uuid> = sqlx::query_scalar(
            "SELECT workspace_id FROM catalogue.participants \
             WHERE workspace_id = ANY ($1) AND rules_version = $2",
        )
        .bind(workspace_ids)
        .bind(rules_version)
        .fetch_all(&self.pool)
        .await?;
        Ok(accepted.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[sqlx::test(migrations = false)]
    async fn an_account_reads_only_its_own_participation(pool: PgPool) {
        crate::migrate(&pool).await.unwrap();
        let [ana, bia, caio] = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        for (account, whatsapp) in [(ana, "+5562900000001"), (bia, "+5562900000002")] {
            sqlx::query(
                "INSERT INTO catalogue.participants VALUES ($1, $2, 1, now(), gen_random_uuid(), 3)",
            )
            .bind(account)
            .bind(whatsapp)
            .execute(&pool)
            .await
            .unwrap();
        }
        let repository = PostgresParticipantRepository::new(pool);
        let expected = Participant {
            workspace_id: ana,
            partner_whatsapp: "+5562900000001".into(),
            rules_version: 1,
            version: 3,
        };
        assert_eq!(repository.find(ana).await.unwrap(), Some(expected));
        assert_eq!(repository.find(caio).await.unwrap(), None);
        assert_eq!(
            repository.accepted(&[ana, caio], 1).await.unwrap(),
            BTreeSet::from([ana])
        );
        assert!(repository.accepted(&[ana], 2).await.unwrap().is_empty());
    }
}
