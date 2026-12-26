use async_trait::async_trait;
use shared_kernel::{UseCaseError, clock};
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::repositories::traits::SpendRepository;
use crate::enterprise::entities::{Ceilings, ModelCall, Reached, Spent, Usage};

pub struct PostgresSpendRepository {
    pool: PgPool,
}

impl PostgresSpendRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SpendRepository for PostgresSpendRepository {
    async fn reserve(
        &self,
        call: &ModelCall,
        ceilings: &Ceilings,
    ) -> Result<Option<Reached>, UseCaseError> {
        let business_day = clock::business_date(call.started_at);
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET LOCAL lock_timeout = '2s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('assistant.model_calls', 0))")
            .execute(&mut *tx)
            .await?;
        let (everyone, account, person, questions_today) = sqlx::query_as(
            "SELECT coalesce(sum(cost), 0)::bigint, \
             coalesce(sum(cost) FILTER (WHERE workspace_id = $2), 0)::bigint, \
             coalesce(sum(cost) FILTER (WHERE user_id = $3), 0)::bigint, \
             count(DISTINCT answer_id) FILTER \
             (WHERE user_id = $3 AND business_day = $1::date AND answer_id <> $4) \
             FROM (SELECT workspace_id, user_id, answer_id, business_day, \
             coalesce(charged_micros, reserved_micros) AS cost FROM assistant.model_calls \
             WHERE business_day >= date_trunc('month', $1::date::timestamp)::date \
             AND business_day < (date_trunc('month', $1::date::timestamp) + interval '1 month')::date \
             ) AS calls",
        )
        .bind(business_day)
        .bind(call.workspace_id)
        .bind(call.user_id)
        .bind(call.answer_id)
        .fetch_one(&mut *tx)
        .await?;
        let spent = Spent {
            everyone,
            account,
            person,
            questions_today,
        };
        let reached = ceilings.reached(&spent, call.reserved);
        if reached.is_some() {
            return Ok(reached);
        }
        sqlx::query(
            "INSERT INTO assistant.model_calls (id, workspace_id, user_id, answer_id, model, \
             business_day, reserved_micros, started_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(call.id)
        .bind(call.workspace_id)
        .bind(call.user_id)
        .bind(call.answer_id)
        .bind(call.model)
        .bind(business_day)
        .bind(call.reserved)
        .bind(call.started_at)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(None)
    }

    async fn settle(
        &self,
        call: &ModelCall,
        charged: i64,
        usage: Option<Usage>,
        settled_at: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE assistant.model_calls SET charged_micros = $3, input_tokens = $4, \
             cache_write_tokens = $5, cache_read_tokens = $6, output_tokens = $7, settled_at = $8 \
             WHERE workspace_id = $1 AND id = $2 AND settled_at IS NULL",
        )
        .bind(call.workspace_id)
        .bind(call.id)
        .bind(charged)
        .bind(usage.map(|usage| usage.input))
        .bind(usage.map(|usage| usage.cache_write))
        .bind(usage.map(|usage| usage.cache_read))
        .bind(usage.and_then(|usage| usage.output))
        .bind(settled_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn charged_for(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
        answer_id: Uuid,
        since: Date,
    ) -> Result<Vec<Option<i64>>, UseCaseError> {
        let charged = sqlx::query_scalar(
            "SELECT charged_micros FROM assistant.model_calls WHERE business_day >= $1 \
             AND workspace_id = $2 AND user_id = $3 AND answer_id = $4",
        )
        .bind(since)
        .bind(workspace_id)
        .bind(user_id)
        .bind(answer_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(charged)
    }

    async fn account_spend(&self, workspace_id: Uuid, day: Date) -> Result<i64, UseCaseError> {
        let spent = sqlx::query_scalar(
            "SELECT coalesce(sum(coalesce(charged_micros, reserved_micros)), 0)::bigint \
             FROM assistant.model_calls WHERE workspace_id = $1 \
             AND business_day >= date_trunc('month', $2::date::timestamp)::date \
             AND business_day < (date_trunc('month', $2::date::timestamp) + interval '1 month')::date",
        )
        .bind(workspace_id)
        .bind(day)
        .fetch_one(&self.pool)
        .await?;
        Ok(spent)
    }

    async fn total_spend(&self, day: Date) -> Result<i64, UseCaseError> {
        let spent = sqlx::query_scalar(
            "SELECT coalesce(sum(coalesce(charged_micros, reserved_micros)), 0)::bigint \
             FROM assistant.model_calls \
             WHERE business_day >= date_trunc('month', $1::date::timestamp)::date \
             AND business_day < (date_trunc('month', $1::date::timestamp) + interval '1 month')::date",
        )
        .bind(day)
        .fetch_one(&self.pool)
        .await?;
        Ok(spent)
    }

    async fn is_warned(&self, month: Date) -> Result<bool, UseCaseError> {
        let warned = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM assistant.spend_warnings WHERE month = $1)",
        )
        .bind(month)
        .fetch_one(&self.pool)
        .await?;
        Ok(warned)
    }

    async fn store_warning(
        &self,
        month: Date,
        warned_at: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query(
            "INSERT INTO assistant.spend_warnings (month, warned_at) VALUES ($1, $2) \
             ON CONFLICT DO NOTHING",
        )
        .bind(month)
        .bind(warned_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn forget_logins(&self, first_kept: Date) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE assistant.model_calls SET user_id = NULL \
             WHERE business_day < $1 AND user_id IS NOT NULL",
        )
        .bind(first_kept)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use time::macros::{date, datetime};

    use super::*;

    const NOON: OffsetDateTime = datetime!(2026-12-23 15:00 UTC);

    fn call(workspace_id: Uuid, user_id: Uuid, started_at: OffsetDateTime) -> ModelCall {
        ModelCall {
            id: Uuid::now_v7(),
            workspace_id,
            user_id,
            answer_id: Uuid::now_v7(),
            model: "invented-model",
            reserved: 10,
            started_at,
        }
    }

    async fn repository(pool: &PgPool) -> Arc<PostgresSpendRepository> {
        crate::migrate(pool).await.unwrap();
        Arc::new(PostgresSpendRepository::new(pool.clone()))
    }

    async fn reserve_together(
        repository: &Arc<PostgresSpendRepository>,
        calls: Vec<ModelCall>,
        ceilings: Ceilings,
    ) -> Vec<Option<Reached>> {
        let calls = calls.into_iter().map(|call| {
            let repository = repository.clone();
            tokio::spawn(async move { repository.reserve(&call, &ceilings).await.unwrap() })
        });
        let mut answers = Vec::new();
        for asked in calls.collect::<Vec<_>>() {
            answers.push(asked.await.unwrap());
        }
        answers
    }

    #[sqlx::test(migrations = false)]
    async fn calls_at_the_same_time_never_pass_a_ceiling(pool: PgPool) {
        let repository = repository(&pool).await;
        let (ana, bia) = (Uuid::now_v7(), Uuid::now_v7());
        let ceilings = Ceilings {
            everyone: 100,
            account: 55,
        };
        let one_account: Vec<_> = (0..20).map(|_| call(ana, Uuid::now_v7(), NOON)).collect();
        let answers = reserve_together(&repository, one_account, ceilings).await;
        let passed = |answers: &[Option<Reached>]| answers.iter().flatten().count();
        assert_eq!(answers.len() - passed(&answers), 5);
        assert!(answers.contains(&Some(Reached::Account)));

        let person = Uuid::now_v7();
        let ceilings = Ceilings {
            everyone: 1_000,
            account: 55,
        };
        let one_person: Vec<_> = (0..20)
            .map(|_| call(Uuid::now_v7(), person, NOON))
            .collect();
        let answers = reserve_together(&repository, one_person, ceilings).await;
        assert_eq!(answers.len() - passed(&answers), 5);
        assert!(answers.contains(&Some(Reached::Person)));

        let ceilings = Ceilings {
            everyone: 145,
            account: 55,
        };
        let everyone: Vec<_> = (0..20)
            .map(|_| call(Uuid::now_v7(), Uuid::now_v7(), NOON))
            .collect();
        let answers = reserve_together(&repository, everyone, ceilings).await;
        assert_eq!(answers.len() - passed(&answers), 4);
        assert!(answers.contains(&Some(Reached::Everyone)));
        let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM assistant.model_calls")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(stored, 14);
        assert_eq!(
            repository
                .reserve(&call(bia, person, NOON), &Ceilings::ROOMY)
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn a_person_asks_30_questions_a_day_in_all_their_accounts(pool: PgPool) {
        let repository = repository(&pool).await;
        let (accounts, person) = ([Uuid::now_v7(), Uuid::now_v7()], Uuid::now_v7());
        let questions: Vec<_> = (0..40)
            .map(|index| call(accounts[index % 2], person, NOON))
            .collect();
        let answers = reserve_together(&repository, questions.clone(), Ceilings::ROOMY).await;
        let refused = answers.iter().flatten().count();
        assert_eq!(refused, 10);
        assert!(answers.iter().flatten().all(|limit| *limit == Reached::Day));

        let accepted = answers.iter().position(Option::is_none).unwrap();
        let next_step = ModelCall {
            id: Uuid::now_v7(),
            ..questions[accepted].clone()
        };
        let asked = repository
            .reserve(&next_step, &Ceilings::ROOMY)
            .await
            .unwrap();
        assert_eq!(asked, None);

        let last_minute = call(accounts[0], person, datetime!(2026-12-24 02:59:59 UTC));
        let asked = repository
            .reserve(&last_minute, &Ceilings::ROOMY)
            .await
            .unwrap();
        assert_eq!(asked, Some(Reached::Day));
        let tomorrow = call(accounts[0], person, datetime!(2026-12-24 03:00 UTC));
        assert_eq!(
            repository
                .reserve(&tomorrow, &Ceilings::ROOMY)
                .await
                .unwrap(),
            None
        );
    }

    #[sqlx::test(migrations = false)]
    async fn it_settles_once_in_the_month_of_the_reserve(pool: PgPool) {
        let repository = repository(&pool).await;
        let (account, person) = (Uuid::now_v7(), Uuid::now_v7());
        let ceilings = Ceilings {
            everyone: 12,
            account: 12,
        };
        let december = datetime!(2027-01-01 02:59 UTC);
        let january = datetime!(2027-01-01 03:00 UTC);
        let first = call(account, person, december);
        assert_eq!(repository.reserve(&first, &ceilings).await.unwrap(), None);
        let refused = call(account, person, december);
        let refused = repository.reserve(&refused, &ceilings).await.unwrap();
        assert_eq!(refused, Some(Reached::Everyone));

        let usage = Usage {
            input: 1,
            cache_write: 2,
            cache_read: 3,
            output: Some(4),
        };
        for (charged, usage) in [(2, Some(usage)), (9, None)] {
            repository
                .settle(&first, charged, usage, january)
                .await
                .unwrap();
        }
        let settled: (i64, i64, i64, i64, i64, OffsetDateTime) = sqlx::query_as(
            "SELECT charged_micros, input_tokens, cache_write_tokens, cache_read_tokens, \
             output_tokens, settled_at FROM assistant.model_calls",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(settled, (2, 1, 2, 3, 4, january));

        let second = call(account, person, december);
        assert_eq!(repository.reserve(&second, &ceilings).await.unwrap(), None);
        let turned = call(account, person, january);
        assert_eq!(repository.reserve(&turned, &ceilings).await.unwrap(), None);
    }

    #[sqlx::test(migrations = false)]
    async fn the_spend_of_an_account_adds_only_its_own_calls_of_the_month(pool: PgPool) {
        let repository = repository(&pool).await;
        let ([ana, bia], person) = ([Uuid::now_v7(), Uuid::now_v7()], Uuid::now_v7());
        let january = datetime!(2027-01-01 03:00 UTC);
        let settled = call(ana, person, NOON);
        for call in [
            settled.clone(),
            call(ana, Uuid::now_v7(), NOON),
            call(ana, person, january),
            call(bia, person, NOON),
        ] {
            let reached = repository.reserve(&call, &Ceilings::ROOMY).await.unwrap();
            assert_eq!(reached, None);
        }
        repository.settle(&settled, 3, None, NOON).await.unwrap();
        for (account, day, expected) in [
            (ana, date!(2026 - 12 - 01), 13),
            (ana, date!(2026 - 12 - 31), 13),
            (ana, date!(2027 - 01 - 01), 10),
            (bia, date!(2026 - 12 - 23), 10),
            (bia, date!(2027 - 01 - 01), 0),
            (Uuid::now_v7(), date!(2026 - 12 - 23), 0),
        ] {
            let spent = repository.account_spend(account, day).await.unwrap();
            assert_eq!(spent, expected, "{day}");
        }
        for (day, expected) in [(date!(2026 - 12 - 31), 23), (date!(2027 - 01 - 01), 10)] {
            assert_eq!(repository.total_spend(day).await.unwrap(), expected);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_warning_is_of_one_month(pool: PgPool) {
        let repository = repository(&pool).await;
        let [december, january] = [date!(2026 - 12 - 01), date!(2027 - 01 - 01)];
        assert!(!repository.is_warned(december).await.unwrap());
        for _ in 0..2 {
            repository.store_warning(december, NOON).await.unwrap();
        }
        assert!(repository.is_warned(december).await.unwrap());
        assert!(!repository.is_warned(january).await.unwrap());
    }

    #[sqlx::test(migrations = false)]
    async fn forgetting_the_logins_of_old_months_keeps_the_amounts(pool: PgPool) {
        let repository = repository(&pool).await;
        let person = Uuid::now_v7();
        let old = call(Uuid::now_v7(), person, datetime!(2027-01-01 02:59 UTC));
        let kept = call(Uuid::now_v7(), person, datetime!(2027-01-01 03:00 UTC));
        for call in [&old, &kept] {
            let reached = repository.reserve(call, &Ceilings::ROOMY).await.unwrap();
            assert_eq!(reached, None);
            repository.settle(call, 7, None, NOON).await.unwrap();
        }
        for _ in 0..2 {
            repository
                .forget_logins(date!(2027 - 01 - 01))
                .await
                .unwrap();
        }
        let rows: Vec<(Uuid, Option<Uuid>, i64, i64)> = sqlx::query_as(
            "SELECT workspace_id, user_id, reserved_micros, charged_micros \
             FROM assistant.model_calls ORDER BY business_day",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let expected = [
            (old.workspace_id, None, 10, 7),
            (kept.workspace_id, Some(person), 10, 7),
        ];
        assert_eq!(rows, expected);
    }

    #[sqlx::test(migrations = false)]
    async fn without_the_lock_in_time_it_reserves_nothing(pool: PgPool) {
        let repository = repository(&pool).await;
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('assistant.model_calls', 0))")
            .execute(&mut *held)
            .await
            .unwrap();
        let waiting = call(Uuid::now_v7(), Uuid::now_v7(), NOON);
        assert!(
            repository
                .reserve(&waiting, &Ceilings::ROOMY)
                .await
                .is_err()
        );
        held.rollback().await.unwrap();
        assert_eq!(
            repository
                .reserve(&waiting, &Ceilings::ROOMY)
                .await
                .unwrap(),
            None
        );
    }
}
