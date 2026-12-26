use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, outbox};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{insert_rule_acceptance, lock_account, lock_person};
use crate::application::repositories::traits::{AcceptedRule, AgencyRuleRepository, RuleRecording};
use crate::enterprise::entities::RuleAcceptance;
use crate::enterprise::value_objects::HoldDays;

pub struct PostgresAgencyRuleRepository {
    pool: PgPool,
}

impl PostgresAgencyRuleRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct AcceptanceRow {
    id: Uuid,
    workspace_id: Uuid,
    member_id: Uuid,
    text_version: i16,
    hold_days: i16,
    accepted_at: OffsetDateTime,
    workspace_name: String,
}

impl TryFrom<AcceptanceRow> for AcceptedRule {
    type Error = UseCaseError;

    fn try_from(row: AcceptanceRow) -> Result<Self, Self::Error> {
        Ok(AcceptedRule {
            workspace_name: row.workspace_name,
            acceptance: RuleAcceptance {
                id: row.id,
                workspace_id: row.workspace_id,
                member_id: row.member_id,
                text_version: row.text_version,
                hold_days: HoldDays::parse(row.hold_days.into())?,
                accepted_at: row.accepted_at,
            },
        })
    }
}

#[async_trait]
impl AgencyRuleRepository for PostgresAgencyRuleRepository {
    async fn update_hold_days(
        &self,
        workspace_id: Uuid,
        before: Option<HoldDays>,
        after: HoldDays,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE auth.workspaces SET hold_days = $3 \
             WHERE id = $1 AND hold_days IS NOT DISTINCT FROM $2 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(before.map(HoldDays::days))
        .bind(after.days())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Ok(false);
        }
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn find_latest(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
    ) -> Result<Option<RuleAcceptance>, UseCaseError> {
        sqlx::query_as::<_, AcceptanceRow>(
            "SELECT a.id, a.workspace_id, a.member_id, a.text_version, a.hold_days, a.accepted_at, \
             a.workspace_name \
             FROM auth.rule_acceptances a \
             WHERE a.workspace_id = $1 AND a.member_id = $2 \
             ORDER BY a.accepted_at DESC, a.id DESC LIMIT 1",
        )
        .bind(workspace_id)
        .bind(member_id)
        .fetch_optional(&self.pool)
        .await?
        .map(|row| AcceptedRule::try_from(row).map(|accepted| accepted.acceptance))
        .transpose()
    }

    async fn record(
        &self,
        acceptance: &RuleAcceptance,
        previous: Option<Uuid>,
        event: &OutboxEvent,
    ) -> Result<RuleRecording, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        if !lock_account(&mut tx, acceptance.workspace_id).await? {
            return Err(UseCaseError::AccountSuspended);
        }
        let user_id: Uuid = sqlx::query_scalar(
            "SELECT user_id FROM auth.members WHERE workspace_id = $1 AND id = $2",
        )
        .bind(acceptance.workspace_id)
        .bind(acceptance.member_id)
        .fetch_one(&mut *tx)
        .await?;
        lock_person(&mut tx, user_id).await?;
        let latest: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM auth.rule_acceptances WHERE workspace_id = $1 AND member_id = $2 \
             ORDER BY accepted_at DESC, id DESC LIMIT 1",
        )
        .bind(acceptance.workspace_id)
        .bind(acceptance.member_id)
        .fetch_optional(&mut *tx)
        .await?;
        if latest != previous {
            return Ok(RuleRecording::AcceptedMeanwhile);
        }
        if !insert_rule_acceptance(&mut tx, acceptance).await? {
            return Ok(RuleRecording::RuleChanged);
        }
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(RuleRecording::Recorded)
    }

    async fn list_of_person(
        &self,
        user_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<AcceptedRule>, u64), UseCaseError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.rule_acceptances a \
             JOIN auth.members m ON m.id = a.member_id WHERE m.user_id = $1",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        let accepted = sqlx::query_as::<_, AcceptanceRow>(
            "SELECT a.id, a.workspace_id, a.member_id, a.text_version, a.hold_days, a.accepted_at, \
             a.workspace_name \
             FROM auth.rule_acceptances a JOIN auth.members m ON m.id = a.member_id \
             WHERE m.user_id = $1 ORDER BY a.accepted_at DESC, a.id DESC LIMIT $2 OFFSET $3",
        )
        .bind(user_id)
        .bind(i64::from(page.per_page))
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect::<Result<_, _>>()?;
        Ok((accepted, u64::try_from(total).unwrap_or_default()))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::{AUDIT_RECORDED, clock};

    use super::*;
    use crate::enterprise::value_objects::Role;
    use crate::test_support::{insert_agency, insert_member, insert_user};

    #[sqlx::test(migrations = "./migrations")]
    async fn one_agency_neither_reads_nor_records_in_another(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let repository = PostgresAgencyRuleRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        let agency = insert_agency(&pool, "11222333000181").await;
        let other = insert_agency(&pool, "12ABC34501DE35").await;
        let member_id = insert_member(&pool, agency, ana, Role::Broker).await;
        let event = || OutboxEvent::new(agency, AUDIT_RECORDED, json!({}));
        let acceptance = |workspace_id, days| RuleAcceptance {
            id: Uuid::now_v7(),
            workspace_id,
            member_id,
            text_version: 1,
            hold_days: HoldDays::parse(days).unwrap(),
            accepted_at: clock::now(),
        };

        assert!(
            repository
                .record(&acceptance(other, 90), None, &event())
                .await
                .is_err()
        );
        let old_number = repository
            .record(&acceptance(agency, 30), None, &event())
            .await;
        assert_eq!(old_number.unwrap(), RuleRecording::RuleChanged);
        let accepted = acceptance(agency, 90);
        let recorded = repository.record(&accepted, None, &event()).await;
        assert_eq!(recorded.unwrap(), RuleRecording::Recorded);
        let twice = repository
            .record(&acceptance(agency, 90), None, &event())
            .await;
        assert_eq!(twice.unwrap(), RuleRecording::AcceptedMeanwhile);

        let latest = repository.find_latest(agency, member_id).await.unwrap();
        assert_eq!(latest.unwrap().id, accepted.id);
        assert!(
            repository
                .find_latest(other, member_id)
                .await
                .unwrap()
                .is_none()
        );
        let page = PageRequest::default();
        assert_eq!(repository.list_of_person(ana, page).await.unwrap().1, 1);
        assert_eq!(repository.list_of_person(bia, page).await.unwrap().1, 0);
        let days = |days| HoldDays::parse(days).unwrap();
        let stale = repository
            .update_hold_days(agency, Some(days(30)), days(10), &event())
            .await;
        assert!(!stale.unwrap());
        let updated = repository
            .update_hold_days(agency, Some(days(90)), days(10), &event())
            .await;
        assert!(updated.unwrap());
        let untouched: i16 =
            sqlx::query_scalar("SELECT hold_days FROM auth.workspaces WHERE id = $1")
                .bind(other)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(untouched, 90);
    }
}
