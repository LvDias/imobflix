use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::PgPool;
use time::OffsetDateTime;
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

    async fn whatsapps(
        &self,
        workspace_ids: &[Uuid],
    ) -> Result<BTreeMap<Uuid, String>, UseCaseError> {
        if workspace_ids.is_empty() {
            return Ok(BTreeMap::new());
        }
        let found: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT workspace_id, partner_whatsapp FROM catalogue.participants WHERE workspace_id = ANY ($1)",
        )
        .bind(workspace_ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(found.into_iter().collect())
    }

    async fn accepted(
        &self,
        workspace_ids: &[Uuid],
        rules_version: i16,
    ) -> Result<BTreeSet<Uuid>, UseCaseError> {
        if workspace_ids.is_empty() {
            return Ok(BTreeSet::new());
        }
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

    async fn save(
        &self,
        participant: &Participant,
        member_id: Uuid,
        now: OffsetDateTime,
        audit: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let sql = if participant.version == 1 {
            "INSERT INTO catalogue.participants (workspace_id, partner_whatsapp, rules_version, rules_accepted_at, \
             rules_accepted_by_member_id, version) VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING"
        } else {
            "UPDATE catalogue.participants SET partner_whatsapp = $2, rules_version = $3, version = $6, \
             rules_accepted_at = CASE WHEN rules_version = $3 THEN rules_accepted_at ELSE $4 END, \
             rules_accepted_by_member_id = CASE WHEN rules_version = $3 THEN rules_accepted_by_member_id ELSE $5 END \
             WHERE workspace_id = $1 AND version = $6 - 1"
        };
        let mut tx = self.pool.begin().await?;
        let saved = sqlx::query(sql)
            .bind(participant.workspace_id)
            .bind(&participant.partner_whatsapp)
            .bind(participant.rules_version)
            .bind(now)
            .bind(member_id)
            .bind(participant.version)
            .execute(&mut *tx)
            .await?;
        if saved.rows_affected() == 0 {
            return Ok(false);
        }
        outbox::publish(&mut tx, audit).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;
    use time::macros::datetime;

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

    #[sqlx::test(migrations = false)]
    async fn only_other_rules_change_who_accepted_them_and_when(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        crate::migrate(&pool).await.unwrap();
        let repository = PostgresParticipantRepository::new(pool.clone());
        let [ana, first, second] = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        let start = datetime!(2027-01-10 15:00 UTC);
        let later = start + Duration::DAY;
        for (version, whatsapp, rules, member, now, expected) in [
            (1, "+5562900000001", 1, first, start, (start, first)),
            (2, "+5562900000002", 1, second, later, (start, first)),
            (3, "+5562900000002", 2, second, later, (later, second)),
        ] {
            let participant = Participant {
                workspace_id: ana,
                partner_whatsapp: whatsapp.into(),
                rules_version: rules,
                version,
            };
            let audit = OutboxEvent::new(ana, "audit.recorded", serde_json::json!({}));
            let saved = repository.save(&participant, member, now, &audit).await;
            assert!(saved.unwrap());
            assert_eq!(repository.find(ana).await.unwrap(), Some(participant));
            let accepted: (OffsetDateTime, Uuid) = sqlx::query_as(
                "SELECT rules_accepted_at, rules_accepted_by_member_id FROM catalogue.participants",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(accepted, expected, "{version}");
        }
    }
}
