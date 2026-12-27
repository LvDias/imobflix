use async_trait::async_trait;
use shared_kernel::{UseCaseError, clock};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres_person_event_repository::insert_person_event;
use crate::application::repositories::traits::{ClaimedMorningEmail, MorningEmailRepository};
use crate::enterprise::entities::PersonEvent;

// shortcut: 30 people a day over all accounts, because the free plan of the mail service stops at 100 e-mails and the
// codes of sign-up and recovery share them; raise it when the plan of the mail service allows.
const MOST_IN_A_DAY: i64 = 30;

pub struct PostgresMorningEmailRepository {
    pool: PgPool,
}

impl PostgresMorningEmailRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl MorningEmailRepository for PostgresMorningEmailRepository {
    async fn is_on(&self, user_id: Uuid) -> Result<bool, UseCaseError> {
        let is_on: Option<bool> =
            sqlx::query_scalar("SELECT is_on FROM auth.morning_emails WHERE user_id = $1")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(is_on.unwrap_or_default())
    }

    async fn turn(&self, is_on: bool, event: &PersonEvent) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let changed = if is_on {
            sqlx::query(
                "INSERT INTO auth.morning_emails AS mine \
                 (user_id, is_on, day, email_id, attempts, next_attempt_at, done_at) \
                 VALUES ($1, true, $2, md5($1::text || ' ' || $2::text)::uuid, 0, $3, $3) \
                 ON CONFLICT (user_id) DO UPDATE SET is_on = true, day = excluded.day, \
                 email_id = excluded.email_id, \
                 attempts = CASE WHEN mine.day = excluded.day THEN mine.attempts ELSE 0 END, \
                 next_attempt_at = excluded.next_attempt_at, done_at = excluded.done_at \
                 WHERE NOT mine.is_on",
            )
            .bind(event.user_id)
            .bind(clock::business_date(event.occurred_at))
            .bind(event.occurred_at)
            .execute(&mut *tx)
            .await?
        } else {
            sqlx::query("UPDATE auth.morning_emails SET is_on = false WHERE user_id = $1 AND is_on")
                .bind(event.user_id)
                .execute(&mut *tx)
                .await?
        };
        if changed.rows_affected() > 0 {
            insert_person_event(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn claim(
        &self,
        now: OffsetDateTime,
    ) -> Result<Option<ClaimedMorningEmail>, UseCaseError> {
        // The next attempts come after 5, 10, 20, 40 and then 60 minutes. The id comes from the person and the day, so
        // that a restored copy sends the same one.
        let claimed: Option<(Uuid, Uuid, String, bool)> = sqlx::query_as(
            "UPDATE auth.morning_emails AS mine SET day = $1, done_at = NULL, \
             email_id = md5(mine.user_id::text || ' ' || $1::text)::uuid, \
             attempts = CASE WHEN mine.day = $1 THEN mine.attempts + 1 ELSE 1 END, \
             next_attempt_at = $2 + least(interval '1 hour', interval '5 minutes' * \
             power(2, CASE WHEN mine.day = $1 THEN mine.attempts ELSE 0 END)) \
             FROM auth.users AS person WHERE person.id = mine.user_id AND mine.user_id = \
             (SELECT due.user_id FROM auth.morning_emails AS due \
             JOIN auth.users AS owner ON owner.id = due.user_id \
             WHERE due.is_on AND owner.deleted_at IS NULL AND owner.email_verified_at IS NOT NULL \
             AND ((due.day < $1 AND (SELECT count(*) FROM auth.morning_emails AS taken \
             WHERE taken.day = $1 AND taken.attempts > 0) < $3) \
             OR (due.day = $1 AND due.done_at IS NULL AND due.next_attempt_at <= $2)) \
             ORDER BY due.day, due.next_attempt_at, due.user_id LIMIT 1 FOR UPDATE OF due SKIP LOCKED) \
             RETURNING mine.user_id, mine.email_id, person.email, \
             mine.attempts = 1 AND (SELECT count(*) FROM auth.morning_emails AS taken \
             WHERE taken.day = $1 AND taken.attempts > 0) + 1 >= $3",
        )
        .bind(clock::business_date(now))
        .bind(now)
        .bind(MOST_IN_A_DAY)
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed.map(|(user_id, email_id, to, is_last)| {
            if is_last {
                tracing::warn!(
                    most = MOST_IN_A_DAY,
                    "the morning e-mails of today reached their ceiling, nobody else gets one"
                );
            }
            ClaimedMorningEmail {
                user_id,
                email_id,
                to,
            }
        }))
    }

    async fn finish(
        &self,
        claimed: &ClaimedMorningEmail,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE auth.morning_emails SET done_at = $3 WHERE user_id = $1 AND email_id = $2",
        )
        .bind(claimed.user_id)
        .bind(claimed.email_id)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;
    use time::macros::datetime;

    use super::*;
    use crate::enterprise::entities::PersonEventKind;
    use crate::infra::gateways::stub::captured_logs;
    use crate::test_support::{insert_unverified_user, insert_user};

    const YESTERDAY: OffsetDateTime = datetime!(2026-01-14 15:00 UTC);
    const SEVEN: OffsetDateTime = datetime!(2026-01-15 10:00 UTC);

    async fn turn(
        repository: &PostgresMorningEmailRepository,
        user_id: Uuid,
        is_on: bool,
        at: OffsetDateTime,
    ) {
        let kind = match is_on {
            true => PersonEventKind::MorningEmailTurnedOn,
            false => PersonEventKind::MorningEmailTurnedOff,
        };
        let event = PersonEvent::new(kind, user_id, None, at);
        repository.turn(is_on, &event).await.unwrap();
    }

    async fn events(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.person_events")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_day_has_one_id_and_is_claimed_by_one_routine_at_a_time(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let repository = PostgresMorningEmailRepository::new(pool.clone());
        turn(&repository, ana, true, YESTERDAY).await;

        let (one, other) = tokio::join!(repository.claim(SEVEN), repository.claim(SEVEN));
        let claimed: Vec<_> = [one.unwrap(), other.unwrap()]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(claimed.len(), 1, "two routines at once");
        let claimed = &claimed[0];
        assert_eq!(
            (claimed.user_id, claimed.to.as_str()),
            (ana, "ana@example.com")
        );

        let mut at = SEVEN;
        for minutes in [5, 10, 20, 40, 60, 60] {
            let wait = Duration::minutes(minutes);
            let before = repository.claim(at + wait - Duration::SECOND).await;
            assert_eq!(before.unwrap(), None, "{minutes}");
            at += wait;
            let again = repository.claim(at).await.unwrap();
            assert_eq!(again.as_ref(), Some(claimed), "{minutes}");
        }

        repository.finish(claimed, at).await.unwrap();
        let end_of_the_day = datetime!(2026-01-16 02:59 UTC);
        assert_eq!(repository.claim(end_of_the_day).await.unwrap(), None);
        let next = repository.claim(SEVEN + Duration::DAY).await.unwrap();
        assert_ne!(next.unwrap().email_id, claimed.email_id);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_first_one_is_of_the_next_day_and_off_and_on_gives_no_second_one(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let repository = PostgresMorningEmailRepository::new(pool.clone());
        turn(&repository, ana, false, YESTERDAY).await;
        assert_eq!(events(&pool).await, 0, "it was off already");

        turn(&repository, ana, true, SEVEN).await;
        turn(&repository, ana, true, SEVEN).await;
        assert_eq!(events(&pool).await, 1);
        assert!(repository.is_on(ana).await.unwrap());
        assert_eq!(repository.claim(SEVEN).await.unwrap(), None);

        let tomorrow = SEVEN + Duration::DAY;
        let sent = repository.claim(tomorrow).await.unwrap().unwrap();
        repository.finish(&sent, tomorrow).await.unwrap();
        turn(&repository, ana, false, tomorrow).await;
        assert!(!repository.is_on(ana).await.unwrap());
        turn(&repository, ana, true, tomorrow).await;
        let later = tomorrow + Duration::hours(2);
        assert_eq!(repository.claim(later).await.unwrap(), None);
        assert_eq!(events(&pool).await, 3);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_copy_that_is_back_gives_the_same_id_for_the_same_day(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let repository = PostgresMorningEmailRepository::new(pool.clone());
        let mut ids = Vec::new();
        for _ in 0..2 {
            sqlx::query("DELETE FROM auth.morning_emails")
                .execute(&pool)
                .await
                .unwrap();
            turn(&repository, ana, true, YESTERDAY).await;
            ids.push(repository.claim(SEVEN).await.unwrap().unwrap().email_id);
        }
        assert_eq!(ids[0], ids[1]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn over_the_ceiling_the_others_wait_for_the_next_day_and_come_first(pool: PgPool) {
        let repository = PostgresMorningEmailRepository::new(pool.clone());
        for number in 0..=MOST_IN_A_DAY {
            let email = format!("person{number}@example.com");
            let person = insert_user(&pool, &email, &format!("629000000{number:02}")).await;
            turn(&repository, person, true, YESTERDAY).await;
        }

        let (claimed, logs) = captured_logs(async {
            let mut claimed = Vec::new();
            while let Some(one) = repository.claim(SEVEN).await.unwrap() {
                claimed.push(one);
            }
            claimed
        })
        .await;
        assert_eq!(claimed.len(), 30);
        assert_eq!(logs.matches("reached their ceiling").count(), 1, "{logs}");

        // Off and on again gives no place back, and who was claimed still has the next attempts.
        let first = &claimed[0];
        repository.finish(first, SEVEN).await.unwrap();
        turn(&repository, first.user_id, false, SEVEN).await;
        turn(&repository, first.user_id, true, SEVEN).await;
        let later = SEVEN + Duration::minutes(5);
        let again = repository.claim(later).await.unwrap().unwrap();
        assert!(claimed[1..].contains(&again));
        for _ in 2..claimed.len() {
            assert!(repository.claim(later).await.unwrap().is_some());
        }
        assert_eq!(repository.claim(later).await.unwrap(), None);

        let next = repository.claim(SEVEN + Duration::DAY).await.unwrap();
        let next = next.unwrap().user_id;
        assert!(claimed.iter().all(|one| one.user_id != next));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn it_is_off_without_a_choice_an_address_or_a_person(pool: PgPool) {
        let repository = PostgresMorningEmailRepository::new(pool.clone());
        insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        let gone = insert_user(&pool, "caio@example.com", "62900000003").await;
        let unverified = insert_unverified_user(&pool, "davi@example.com", "62900000004").await;
        for person in [bia, gone, unverified] {
            turn(&repository, person, true, YESTERDAY).await;
        }
        turn(&repository, bia, false, YESTERDAY).await;
        sqlx::query("UPDATE auth.users SET deleted_at = now() WHERE id = $1")
            .bind(gone)
            .execute(&pool)
            .await
            .unwrap();

        assert_eq!(repository.claim(SEVEN).await.unwrap(), None);
    }
}
