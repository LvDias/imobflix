use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::ports::SiteLeadEmail;
use crate::application::repositories::traits::SiteLeadNoticeRepository;

/// `waiting_since` before `last_sent_at` is what that attempt is telling. A lead that arrives after it needs another
/// e-mail, so it takes its place, also when its transaction began first.
pub async fn mark(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.site_lead_notices AS notice (workspace_id, waiting_since) VALUES ($1, $2) \
         ON CONFLICT (workspace_id) DO UPDATE \
         SET waiting_since = greatest($2, notice.last_sent_at + interval '1 microsecond') \
         WHERE notice.waiting_since IS NULL OR notice.waiting_since <= notice.last_sent_at",
    )
    .bind(workspace_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

pub struct PostgresSiteLeadNoticeRepository {
    pool: PgPool,
}

impl PostgresSiteLeadNoticeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SiteLeadNoticeRepository for PostgresSiteLeadNoticeRepository {
    async fn claim(
        &self,
        quiet_since: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<Vec<SiteLeadEmail>, UseCaseError> {
        let claimed: Vec<(Uuid, OffsetDateTime)> = sqlx::query_as(
            "UPDATE customers.site_lead_notices SET last_sent_at = greatest($2, waiting_since) \
             WHERE waiting_since IS NOT NULL AND (last_sent_at IS NULL OR last_sent_at <= $1) \
             RETURNING workspace_id, waiting_since",
        )
        .bind(quiet_since)
        .bind(now)
        .fetch_all(&self.pool)
        .await?;
        Ok(claimed
            .into_iter()
            .map(|(workspace_id, waiting_since)| SiteLeadEmail {
                workspace_id,
                waiting_since,
            })
            .collect())
    }

    async fn told(&self, email: &SiteLeadEmail) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE customers.site_lead_notices SET waiting_since = NULL \
             WHERE workspace_id = $1 AND waiting_since = $2",
        )
        .bind(email.workspace_id)
        .bind(email.waiting_since)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
