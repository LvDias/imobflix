use std::collections::BTreeSet;

use async_trait::async_trait;
use shared_kernel::{UseCaseError, clock};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use crate::application::repositories::traits::CountingRepository;
use crate::application::switches::ReadingLimits;
use crate::application::usecases::counting::{
    Counted, DAYS, Full, Numbers, reaches_warning, wait_until,
};

const SHOWINGS_DAYS: i32 = 31;
const READINGS_DAYS: i32 = 90;

/// A table with one row for each account, offer and day.
#[derive(Clone, Copy)]
struct Kept {
    table: &'static str,
    day: &'static str,
    /// Of the day and of the 30 days, in the log.
    names: [&'static str; 2],
}

const SHOWN: Kept = Kept {
    table: "catalogue.showings",
    day: "shown_on",
    names: ["shown_per_day", "shown_per_30_days"],
};
const OPENED: Kept = Kept {
    table: "catalogue.readings",
    day: "read_on",
    names: ["opened_per_day", "opened_per_30_days"],
};

pub struct PostgresCountingRepository {
    pool: PgPool,
}

impl PostgresCountingRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn has(
        &self,
        Kept { table, day, .. }: Kept,
        workspace_id: Uuid,
        offer_id: Uuid,
        since: Date,
    ) -> Result<bool, UseCaseError> {
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM {table} WHERE workspace_id = $1 AND offer_id = $2 AND {day} >= $3)"
        );
        let found = sqlx::query_scalar(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(offer_id)
            .bind(since)
            .fetch_one(&self.pool)
            .await?;
        Ok(found)
    }
}

/// Without it, two requests of one account at the same instant would each see room for itself.
async fn lock(conn: &mut PgConnection, workspace_id: Uuid) -> Result<(), UseCaseError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('catalogue.counts:' || $1, 0))")
        .bind(workspace_id.to_string())
        .execute(conn)
        .await?;
    Ok(())
}

/// Refuses what would pass a number. `offer_ids` has no repetition.
async fn admit(
    conn: &mut PgConnection,
    Kept { table, day, .. }: Kept,
    (workspace_id, offer_ids): (Uuid, &[Uuid]),
    numbers: Numbers,
    now: OffsetDateTime,
) -> Result<Counted, UseCaseError> {
    let today = clock::business_date(now);
    let sql = format!(
        "SELECT count(*) FILTER (WHERE {day} = $3), count(DISTINCT offer_id), \
         count(*) FILTER (WHERE {day} = $3 AND offer_id = ANY ($2)), \
         count(DISTINCT offer_id) FILTER (WHERE offer_id = ANY ($2)) \
         FROM {table} WHERE workspace_id = $1 AND {day} > $3::date - $4::int"
    );
    let (seen_today, lately, again_today, again_lately): (i64, i64, i64, i64) =
        sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(offer_ids)
            .bind(today)
            .bind(DAYS)
            .fetch_one(&mut *conn)
            .await?;
    let asked = offer_ids.len() as i64;
    let counted = Counted {
        today: seen_today,
        lately,
        new_today: asked - again_today,
        new_lately: asked - again_lately,
    };
    let opens_on = match counted.refusal(numbers) {
        None => return Ok(counted),
        Some(Full::Day) => today + Duration::DAY,
        Some(Full::Days { leaving }) => {
            // The ones asked for again make no room: they would come back with this page.
            let sql = format!(
                "SELECT max({day}) + $3::int FROM {table} \
                 WHERE workspace_id = $1 AND {day} > $4::date - $3::int AND offer_id <> ALL ($2) \
                 GROUP BY offer_id ORDER BY 1 LIMIT 1 OFFSET $5"
            );
            let freed: Option<Date> = sqlx::query_scalar(AssertSqlSafe(sql))
                .bind(workspace_id)
                .bind(offer_ids)
                .bind(DAYS)
                .bind(today)
                .bind(leaving - 1)
                .fetch_optional(&mut *conn)
                .await?;
            freed.unwrap_or(today + Duration::days(DAYS.into()))
        }
    };
    Err(UseCaseError::DailyLimitReached {
        retry_after: wait_until(opens_on, now),
    })
}

/// Criterion 33. Never who, nor what was looked for.
fn warn(workspace_id: Uuid, number: &str, total: i64) {
    tracing::warn!(account = %workspace_id, number, total, "an account is near a number of the catalogue");
}

fn warn_of(kept: Kept, workspace_id: Uuid, counted: Counted, numbers: Numbers) {
    let totals = [
        counted.today + counted.new_today,
        counted.lately + counted.new_lately,
    ];
    let each = counted.warnings(numbers).into_iter().zip(kept.names);
    for ((is_near, name), total) in each.zip(totals) {
        if is_near {
            warn(workspace_id, name, total);
        }
    }
}

#[async_trait]
impl CountingRepository for PostgresCountingRepository {
    async fn count_page(
        &self,
        workspace_id: Uuid,
        offer_ids: &[Uuid],
        limits: &ReadingLimits,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let today = clock::business_date(now);
        let offer_ids: BTreeSet<Uuid> = offer_ids.iter().copied().collect();
        let offer_ids: Vec<Uuid> = offer_ids.into_iter().collect();
        let numbers = Numbers {
            per_day: limits.shown_per_day,
            per_30_days: limits.shown_per_30_days,
        };
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, workspace_id).await?;
        let of_page = (workspace_id, &offer_ids[..]);
        let counted = admit(&mut tx, SHOWN, of_page, numbers, now).await?;
        let pages: i32 = sqlx::query_scalar(
            "INSERT INTO catalogue.daily_totals AS t (workspace_id, day, pages, shown, opened) \
             VALUES ($1, $2, 1, $3::bigint::int, 0) \
             ON CONFLICT (workspace_id, day) DO UPDATE SET pages = t.pages + 1, shown = EXCLUDED.shown \
             RETURNING t.pages",
        )
        .bind(workspace_id)
        .bind(today)
        .bind(counted.today + counted.new_today)
        .fetch_one(&mut *tx)
        .await?;
        let pages = i64::from(pages);
        if pages > i64::from(limits.pages_per_day) {
            return Err(UseCaseError::DailyLimitReached {
                retry_after: wait_until(today + Duration::DAY, now),
            });
        }
        sqlx::query(
            "INSERT INTO catalogue.showings (workspace_id, offer_id, shown_on) \
             SELECT $1, unnest($2::uuid[]), $3 ON CONFLICT DO NOTHING",
        )
        .bind(workspace_id)
        .bind(&offer_ids)
        .bind(today)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        if reaches_warning(pages - 1, pages, limits.pages_per_day) {
            warn(workspace_id, "pages_per_day", pages);
        }
        warn_of(SHOWN, workspace_id, counted, numbers);
        Ok(())
    }

    async fn count_opening(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
        offer_id: Uuid,
        limits: &ReadingLimits,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let today = clock::business_date(now);
        let numbers = Numbers {
            per_day: limits.opened_per_day,
            per_30_days: limits.opened_per_30_days,
        };
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, workspace_id).await?;
        let opened = (workspace_id, &[offer_id][..]);
        let counted = admit(&mut tx, OPENED, opened, numbers, now).await?;
        if counted.new_today == 0 {
            return Ok(());
        }
        sqlx::query(
            "INSERT INTO catalogue.readings (workspace_id, offer_id, read_on, member_id, first_read_at) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(workspace_id)
        .bind(offer_id)
        .bind(today)
        .bind(member_id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO catalogue.daily_totals (workspace_id, day, pages, shown, opened) \
             VALUES ($1, $2, 0, 0, $3::bigint::int) \
             ON CONFLICT (workspace_id, day) DO UPDATE SET opened = EXCLUDED.opened",
        )
        .bind(workspace_id)
        .bind(today)
        .bind(counted.today + 1)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        warn_of(OPENED, workspace_id, counted, numbers);
        Ok(())
    }

    async fn was_shown(
        &self,
        workspace_id: Uuid,
        offer_id: Uuid,
        since: Date,
    ) -> Result<bool, UseCaseError> {
        self.has(SHOWN, workspace_id, offer_id, since).await
    }

    async fn was_opened(
        &self,
        workspace_id: Uuid,
        offer_id: Uuid,
        since: Date,
    ) -> Result<bool, UseCaseError> {
        self.has(OPENED, workspace_id, offer_id, since).await
    }

    async fn erase_old(&self, today: Date) -> Result<(), UseCaseError> {
        for (sql, days) in [
            (
                "DELETE FROM catalogue.showings WHERE shown_on <= $1::date - $2::int",
                SHOWINGS_DAYS,
            ),
            (
                "DELETE FROM catalogue.readings WHERE read_on <= $1::date - $2::int",
                READINGS_DAYS,
            ),
            (
                "DELETE FROM catalogue.daily_totals WHERE day <= $1::date - $2::int",
                READINGS_DAYS,
            ),
        ] {
            let erased = sqlx::query(sql).bind(today).bind(days);
            erased.execute(&self.pool).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    const NOON: OffsetDateTime = datetime!(2027-01-10 15:00 UTC);

    fn limits() -> ReadingLimits {
        ReadingLimits {
            pages_per_day: 5,
            shown_per_day: 3,
            shown_per_30_days: 5,
            opened_per_day: 2,
            opened_per_30_days: 3,
        }
    }

    fn ids(count: usize) -> Vec<Uuid> {
        (0..count).map(|_| Uuid::now_v7()).collect()
    }

    async fn repository(pool: &PgPool) -> PostgresCountingRepository {
        crate::migrate(pool).await.unwrap();
        PostgresCountingRepository::new(pool.clone())
    }

    async fn totals(pool: &PgPool, workspace_id: Uuid) -> Vec<(i32, i32, i32)> {
        sqlx::query_as(
            "SELECT pages, shown, opened FROM catalogue.daily_totals WHERE workspace_id = $1 ORDER BY day",
        )
        .bind(workspace_id)
        .fetch_all(pool)
        .await
        .unwrap()
    }

    fn wait(refused: Result<(), UseCaseError>) -> Duration {
        match refused {
            Err(UseCaseError::DailyLimitReached { retry_after }) => retry_after,
            other => panic!("{other:?}"),
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_page_past_a_number_is_refused_whole_and_the_same_one_again_is_not(pool: PgPool) {
        let repository = repository(&pool).await;
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let offers = ids(6);
        let page = async |account: Uuid, shown: &[Uuid], now: OffsetDateTime| {
            let limits = limits();
            repository.count_page(account, shown, &limits, now).await
        };
        page(ana, &offers[..2], NOON).await.unwrap();
        // One of the two fits, and neither enters.
        let refused = page(ana, &offers[2..4], NOON).await;
        assert_eq!(wait(refused), Duration::hours(12));
        assert_eq!(totals(&pool, ana).await, [(1, 2, 0)]);
        page(ana, &offers[..3], NOON).await.unwrap();
        page(ana, &offers[..3], NOON).await.unwrap();
        assert_eq!(totals(&pool, ana).await, [(3, 3, 0)]);
        page(bia, &offers[3..6], NOON).await.unwrap();

        // The day starts again and the 30 days go on: the first two only leave on the 9th of February.
        page(ana, &offers[2..5], NOON + Duration::DAY)
            .await
            .unwrap();
        let refused = page(ana, &offers[5..], NOON + Duration::days(2)).await;
        assert_eq!(wait(refused), Duration::hours(27 * 24 + 12));
        let freed = NOON + Duration::days(30);
        page(ana, &offers[5..], freed).await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn the_pages_of_the_day_end_also_without_anything_new(pool: PgPool) {
        let repository = repository(&pool).await;
        let (ana, limits) = (Uuid::now_v7(), limits());
        for _ in 0..5 {
            let counted = repository.count_page(ana, &[], &limits, NOON);
            counted.await.unwrap();
        }
        let refused = repository.count_page(ana, &[], &limits, NOON).await;
        assert_eq!(wait(refused), Duration::hours(12));
        assert_eq!(totals(&pool, ana).await, [(5, 0, 0)]);
    }

    #[sqlx::test(migrations = false)]
    async fn requests_at_the_same_instant_never_pass_the_number_together(pool: PgPool) {
        let repository = repository(&pool).await;
        let (ana, member, limits) = (Uuid::now_v7(), Uuid::now_v7(), limits());
        let offers = ids(4);
        let open = |at: usize| repository.count_opening(ana, member, offers[at], &limits, NOON);
        let opened = tokio::join!(open(0), open(1), open(2), open(3));
        let opened = [opened.0, opened.1, opened.2, opened.3];
        assert_eq!(opened.iter().filter(|one| one.is_ok()).count(), 2);

        let show = |at: usize| repository.count_page(ana, &offers[at..=at], &limits, NOON);
        let shown = tokio::join!(show(0), show(1), show(2), show(3));
        let shown = [shown.0, shown.1, shown.2, shown.3];
        assert_eq!(shown.iter().filter(|one| one.is_ok()).count(), 3);
        assert_eq!(totals(&pool, ana).await, [(3, 3, 2)]);
    }

    #[sqlx::test(migrations = false)]
    async fn an_opening_repeated_after_a_lost_answer_counts_once(pool: PgPool) {
        let repository = repository(&pool).await;
        let (ana, member) = (Uuid::now_v7(), Uuid::now_v7());
        let offers = ids(4);
        let open = async |at: usize, now: OffsetDateTime| {
            let limits = limits();
            repository
                .count_opening(ana, member, offers[at], &limits, now)
                .await
        };
        for at in [0, 0, 1, 0] {
            open(at, NOON).await.unwrap();
        }
        assert_eq!(wait(open(2, NOON).await), Duration::hours(12));
        open(0, NOON).await.unwrap();
        assert_eq!(totals(&pool, ana).await, [(0, 0, 2)]);

        let today = clock::business_date(NOON);
        let [first, third] = [offers[0], offers[2]];
        assert!(repository.was_opened(ana, first, today).await.unwrap());
        let [before, after] = [today - Duration::DAY, today + Duration::DAY];
        assert!(repository.was_opened(ana, first, before).await.unwrap());
        assert!(!repository.was_opened(ana, first, after).await.unwrap());
        assert!(!repository.was_opened(ana, third, today).await.unwrap());
        assert!(!repository.was_opened(member, first, today).await.unwrap());
        assert!(!repository.was_shown(ana, first, today).await.unwrap());

        let midnight = datetime!(2027-01-11 03:00 UTC);
        let refused = open(2, midnight - Duration::MINUTE).await;
        assert_eq!(wait(refused), Duration::MINUTE);
        open(2, midnight).await.unwrap();
        assert_eq!(wait(open(3, midnight).await), Duration::days(29));
        open(1, midnight).await.unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn the_cleanup_keeps_the_days_of_each_table(pool: PgPool) {
        let repository = repository(&pool).await;
        let ana = Uuid::now_v7();
        let today = clock::business_date(NOON);
        for days in [0, 30, 31, 89, 90] {
            let day = today - Duration::days(days);
            for sql in [
                "INSERT INTO catalogue.showings VALUES ($1, $1, $2)",
                "INSERT INTO catalogue.readings VALUES ($1, $1, $2, $1, now())",
                "INSERT INTO catalogue.daily_totals VALUES ($1, $2, 1, 1, 1)",
            ] {
                let row = sqlx::query(sql).bind(ana).bind(day);
                row.execute(&pool).await.unwrap();
            }
        }
        repository.erase_old(today).await.unwrap();
        let left: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM catalogue.showings), (SELECT count(*) FROM catalogue.readings), \
             (SELECT count(*) FROM catalogue.daily_totals)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(left, (2, 4, 4));
    }
}
