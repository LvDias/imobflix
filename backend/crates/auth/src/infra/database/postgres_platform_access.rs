use async_trait::async_trait;
use shared_kernel::{SignedInUser, UseCaseError, clock};
use sqlx::PgPool;
use time::OffsetDateTime;

use crate::application::ports::PlatformAccess;
use crate::application::repositories::traits::platform_entry_repository::PlatformStanding;

pub struct PostgresPlatformAccess {
    pool: PgPool,
}

impl PostgresPlatformAccess {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// All that opens the area, in one reading. None: not of the team. An entry from before the person was added, or
/// before the two steps of now, opens nothing: somebody removed and put back enters again. Nor does one from
/// before a new password, in the session that changed it, which is the only one that goes on.
pub(super) async fn standing(
    pool: &PgPool,
    user: &SignedInUser,
    now: OffsetDateTime,
) -> Result<Option<PlatformStanding>, UseCaseError> {
    let found: Option<(bool, Option<OffsetDateTime>)> = sqlx::query_as(
        "SELECT t.id IS NOT NULL, (SELECT max(e.expires_at) FROM auth.platform_entries e \
         WHERE e.session_id = $2 AND e.user_id = m.user_id AND e.expires_at > $3 \
         AND e.entered_at >= m.added_at AND e.entered_at >= t.enabled_at \
         AND NOT EXISTS (SELECT FROM auth.person_events p WHERE p.user_id = m.user_id \
         AND p.event = 'password_changed' AND p.occurred_at >= e.entered_at)) \
         FROM auth.platform_members m JOIN auth.users u ON u.id = m.user_id \
         LEFT JOIN auth.two_factors t ON t.user_id = m.user_id AND t.id = m.two_factor_id AND t.enabled_at IS NOT NULL \
         WHERE m.user_id = $1 AND m.removed_at IS NULL AND u.deleted_at IS NULL \
         AND u.email_verified_at IS NOT NULL AND u.phone_verified_at IS NOT NULL",
    )
    .bind(user.user_id)
    .bind(user.session_id)
    .bind(now)
    .fetch_optional(pool)
    .await?;
    Ok(
        found.map(|(has_two_factor, entered_until)| PlatformStanding {
            has_two_factor,
            entered_until,
        }),
    )
}

#[async_trait]
impl PlatformAccess for PostgresPlatformAccess {
    async fn is_member(&self, user: &SignedInUser) -> Result<bool, UseCaseError> {
        Ok(standing(&self.pool, user, clock::now()).await?.is_some())
    }

    async fn require(&self, user: &SignedInUser) -> Result<(), UseCaseError> {
        match standing(&self.pool, user, clock::now()).await? {
            None => Err(UseCaseError::NotFound("route")),
            Some(found) if !found.has_two_factor => Err(UseCaseError::TwoFactorRequired),
            Some(found) if found.entered_until.is_none() => {
                Err(UseCaseError::PlatformEntryRequired)
            }
            Some(_) => Ok(()),
        }
    }
}
