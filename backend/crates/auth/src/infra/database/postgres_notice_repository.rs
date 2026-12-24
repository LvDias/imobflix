use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{ClaimedNotice, DepartureNames, NoticeRepository};
use crate::enterprise::entities::{EndedMembership, Notice, NoticeKind};

pub struct PostgresNoticeRepository {
    pool: PgPool,
}

impl PostgresNoticeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct NoticeRow {
    id: Uuid,
    user_id: Uuid,
    kind: String,
    recipient: String,
    occurred_at: OffsetDateTime,
    attempts: i32,
    signs_in: bool,
    departure_id: Option<Uuid>,
    left_member_id: Option<Uuid>,
    ended_by_member_id: Option<Uuid>,
}

impl NoticeRow {
    fn departure(&self) -> Option<EndedMembership> {
        Some(EndedMembership {
            departure_id: self.departure_id?,
            member_id: self.left_member_id?,
            ended_by_member_id: self.ended_by_member_id?,
        })
    }
}

/// Who left never learns a name the agency took later: they read the one of the rule they accepted last,
/// as on the page of the departure.
async fn names_of(
    conn: &mut PgConnection,
    departure: EndedMembership,
    is_for_the_agency: bool,
) -> Result<Option<DepartureNames>, UseCaseError> {
    let names: Option<(String, String, String)> = sqlx::query_as(
        "SELECT CASE WHEN $3 THEN w.name ELSE coalesce((SELECT a.workspace_name \
         FROM auth.rule_acceptances a WHERE a.workspace_id = m.workspace_id AND a.member_id = m.id \
         ORDER BY a.accepted_at DESC, a.id DESC LIMIT 1), 'uma imobiliária') END, \
         who.name, ended_by.name FROM auth.members m \
         JOIN auth.workspaces w ON w.id = m.workspace_id \
         JOIN auth.users who ON who.id = m.user_id \
         JOIN auth.members author ON author.workspace_id = m.workspace_id AND author.id = $2 \
         JOIN auth.users ended_by ON ended_by.id = author.user_id \
         WHERE m.id = $1",
    )
    .bind(departure.member_id)
    .bind(departure.ended_by_member_id)
    .bind(is_for_the_agency)
    .fetch_optional(conn)
    .await?;
    Ok(
        names.map(|(agency, who_left, who_ended_it)| DepartureNames {
            agency,
            who_left,
            who_ended_it,
        }),
    )
}

pub(super) async fn insert_notice(
    conn: &mut PgConnection,
    notice: &Notice,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO auth.notices (id, user_id, kind, recipient, occurred_at, next_attempt_at, \
         departure_id, left_member_id, ended_by_member_id) \
         VALUES ($1, $2, $3, $4, $5, $5, $6, $7, $8)",
    )
    .bind(notice.id)
    .bind(notice.user_id)
    .bind(notice.kind.as_str())
    .bind(&notice.recipient)
    .bind(notice.occurred_at)
    .bind(notice.departure.map(|departure| departure.departure_id))
    .bind(notice.departure.map(|departure| departure.member_id))
    .bind(
        notice
            .departure
            .map(|departure| departure.ended_by_member_id),
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[async_trait]
impl NoticeRepository for PostgresNoticeRepository {
    async fn save(&self, notice: &Notice) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        insert_notice(&mut conn, notice).await
    }

    async fn claim_due(&self, now: OffsetDateTime) -> Result<Option<ClaimedNotice>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let row: Option<NoticeRow> = sqlx::query_as(
            "UPDATE auth.notices SET attempts = attempts + 1 WHERE id = \
             (SELECT id FROM auth.notices WHERE next_attempt_at <= $1 \
             ORDER BY next_attempt_at, id LIMIT 1 FOR UPDATE SKIP LOCKED) \
             RETURNING id, user_id, kind, recipient, occurred_at, attempts, \
             EXISTS (SELECT 1 FROM auth.users u \
                 WHERE u.id = user_id AND lower(u.email) = lower(recipient)) AS signs_in, \
             departure_id, left_member_id, ended_by_member_id",
        )
        .bind(now)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        sqlx::query("UPDATE auth.notices SET next_attempt_at = $2 WHERE id = $1")
            .bind(row.id)
            .bind(now + Notice::retry_delay(row.attempts))
            .execute(&mut *tx)
            .await?;
        let departure = row.departure();
        let names = match departure {
            Some(departure) => {
                names_of(
                    &mut tx,
                    departure,
                    row.kind == NoticeKind::MemberLeft.as_str(),
                )
                .await?
            }
            None => None,
        };
        tx.commit().await?;
        Ok(Some(ClaimedNotice {
            attempts: row.attempts,
            signs_in: row.signs_in,
            names,
            notice: Notice {
                id: row.id,
                user_id: row.user_id,
                kind: NoticeKind::parse(&row.kind)?,
                recipient: row.recipient,
                occurred_at: row.occurred_at,
                departure,
            },
        }))
    }

    async fn delete(&self, id: Uuid) -> Result<(), UseCaseError> {
        sqlx::query("DELETE FROM auth.notices WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::Duration;

    use super::*;
    use crate::application::repositories::traits::UserRepository;
    use crate::infra::database::PostgresUserRepository;
    use crate::test_support::insert_user;

    #[sqlx::test(migrations = "./migrations")]
    async fn a_claimed_notice_is_hidden_until_its_retry_and_belongs_to_its_user(pool: PgPool) {
        let repository = PostgresNoticeRepository::new(pool.clone());
        let users = PostgresUserRepository::new(pool.clone());
        let now = clock::now();
        let mut saved = Vec::new();
        for (email, phone, kind) in [
            (
                "ana@example.com",
                "62900000001",
                NoticeKind::PasswordChanged,
            ),
            ("bia@example.com", "62900000002", NoticeKind::EmailChanged),
        ] {
            let id = insert_user(&pool, email, phone).await;
            let user = users.find_by_id(id).await.unwrap().unwrap();
            let notice = Notice::new(&user, kind, now);
            repository.save(&notice).await.unwrap();
            saved.push(notice);
        }

        for expected in &saved {
            let claimed = repository.claim_due(now).await.unwrap().unwrap();
            assert!(claimed.notice == *expected);
            assert_eq!(claimed.attempts, 1);
        }
        assert!(repository.claim_due(now).await.unwrap().is_none());

        repository.delete(saved[0].id).await.unwrap();
        let later = now + Duration::MINUTE;
        let again = repository.claim_due(later).await.unwrap().unwrap();
        assert!(again.notice == saved[1]);
        assert_eq!(again.attempts, 2);
        assert!(repository.claim_due(later).await.unwrap().is_none());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn every_kind_of_notice_can_be_saved(pool: PgPool) {
        let id = insert_user(&pool, "ana@example.com", "62900000001").await;
        let users = PostgresUserRepository::new(pool.clone());
        let user = users.find_by_id(id).await.unwrap().unwrap();
        let repository = PostgresNoticeRepository::new(pool.clone());
        for kind in NoticeKind::ALL {
            let mut notice = Notice::new(&user, kind, clock::now());
            notice.departure = matches!(
                kind,
                NoticeKind::LeftAgency | NoticeKind::RemovedFromAgency | NoticeKind::MemberLeft
            )
            .then(|| EndedMembership {
                departure_id: Uuid::now_v7(),
                member_id: Uuid::now_v7(),
                ended_by_member_id: Uuid::now_v7(),
            });
            if let Err(error) = repository.save(&notice).await {
                panic!("{}: {error}", kind.as_str());
            }
        }

        let saved: Vec<String> = sqlx::query_scalar("SELECT kind FROM auth.notices ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(saved, NoticeKind::ALL.map(NoticeKind::as_str));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn two_workers_never_claim_the_same_notice(pool: PgPool) {
        let id = insert_user(&pool, "ana@example.com", "62900000001").await;
        let users = PostgresUserRepository::new(pool.clone());
        let user = users.find_by_id(id).await.unwrap().unwrap();
        let now = clock::now();
        let repository = PostgresNoticeRepository::new(pool);
        for _ in 0..2 {
            let notice = Notice::new(&user, NoticeKind::PhoneChanged, now);
            repository.save(&notice).await.unwrap();
        }

        let (first, second, third) = tokio::join!(
            repository.claim_due(now),
            repository.claim_due(now),
            repository.claim_due(now)
        );

        let claimed: std::collections::HashSet<Uuid> = [first, second, third]
            .into_iter()
            .filter_map(|claimed| claimed.unwrap())
            .map(|claimed| claimed.notice.id)
            .collect();
        assert_eq!(claimed.len(), 2);
    }
}
