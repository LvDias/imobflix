use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Actor, UseCaseError};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::property_row::listing;
use crate::application::scope::{HeldListing, Scope, Writer};

/// Who writes in an agency, who are members in another module.
#[async_trait]
pub trait MemberLock: Send + Sync {
    /// Shares the lock of the membership (ADR 0003), and the one of who receives something, by id. Refuses who
    /// left, and who lost a permission of the actor. Answers what `receiver` may do now, or nothing when they
    /// are not in the account.
    async fn hold(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        receiver: Option<Uuid>,
    ) -> Result<Option<Actor>, UseCaseError>;
}

/// Where a write of a person starts (ADR 0004). In an individual account it only starts a transaction.
#[derive(Clone)]
pub struct WriteDoor {
    pub pool: PgPool,
    member_lock: Option<Arc<dyn MemberLock>>,
}

/// For who does not write as a member of an agency: a job, or a test of an individual account.
impl From<PgPool> for WriteDoor {
    fn from(pool: PgPool) -> Self {
        Self {
            pool,
            member_lock: None,
        }
    }
}

impl WriteDoor {
    pub fn new(pool: PgPool, member_lock: Arc<dyn MemberLock>) -> Self {
        Self {
            pool,
            member_lock: Some(member_lock),
        }
    }

    pub async fn open(
        &self,
        actor: &Actor,
    ) -> Result<Transaction<'static, Postgres>, UseCaseError> {
        Ok(self.open_to(actor, None).await?.0)
    }

    /// The same, for what `receiver` receives.
    pub async fn open_to(
        &self,
        actor: &Actor,
        receiver: Option<Uuid>,
    ) -> Result<(Transaction<'static, Postgres>, Option<Actor>), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let mut receiving = None;
        if actor.agency_member_id().is_some() {
            let Some(member_lock) = &self.member_lock else {
                let message = "an agency wrote without the lock of its members";
                return Err(UseCaseError::Internal(message.into()));
            };
            sqlx::query("SET LOCAL lock_timeout = '5s'")
                .execute(&mut *tx)
                .await?;
            receiving = member_lock.hold(&mut tx, actor, receiver).await?;
        }
        Ok((tx, receiving))
    }
}

const STILL_CAPTURES: &str = "Esta pessoa ainda cuida de imóveis próprios nesta conta. Ela precisa passá-los \
     para a imobiliária ou removê-los antes de mudar de função.";

/// Nobody else could remove these or give them to another one. The caller holds the membership alone, so none
/// is being registered. A removed one stays removed until the person captures again.
pub async fn refuse_own_properties(
    conn: &mut PgConnection,
    after: &Actor,
) -> Result<(), UseCaseError> {
    let Some(member_id) = after.agency_member_id() else {
        return Ok(());
    };
    if Scope::from(after).captor_id().is_some() {
        return Ok(());
    }
    let captures: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.properties WHERE workspace_id = $1 \
         AND belongs_to = 'captor' AND captor_member_id = $2 AND deleted_at IS NULL)",
    )
    .bind(after.workspace_id())
    .bind(member_id)
    .fetch_one(conn)
    .await?;
    match captures {
        true => Err(UseCaseError::Refused(STILL_CAPTURES.into())),
        false => Ok(()),
    }
}

pub struct HeldProperty {
    pub photos_version: i64,
    /// Removed, or without the data of its owner.
    pub is_closed: bool,
}

#[derive(sqlx::FromRow)]
struct HeldRow {
    photos_version: i64,
    belongs_to: Option<String>,
    captor_member_id: Option<Uuid>,
    is_removed: bool,
    is_anonymized: bool,
    is_leaving: bool,
}

/// Every write of a person waits here, and so do the removal of the property and the anonymization of an
/// owner. The scope is asked about the locked row, before anything is said of it.
pub async fn lock_property(
    conn: &mut PgConnection,
    writer: &Writer<'_>,
    property_id: Uuid,
) -> Result<HeldProperty, UseCaseError> {
    let row: Option<HeldRow> = sqlx::query_as(
        "SELECT photos_version, belongs_to, captor_member_id, deleted_at IS NOT NULL AS is_removed, \
         anonymized_at IS NOT NULL AS is_anonymized, leaving_since IS NOT NULL AS is_leaving \
         FROM properties.properties \
         WHERE workspace_id = $1 AND id = $2 AND transferred_at IS NULL FOR UPDATE",
    )
    .bind(writer.actor.workspace_id())
    .bind(property_id)
    .fetch_optional(conn)
    .await?;
    let row = row.ok_or(UseCaseError::NotFound("property"))?;
    let held = listing(row.belongs_to, row.captor_member_id)?;
    writer.check(HeldListing {
        listing: held.as_ref(),
        is_removed: row.is_removed,
        is_anonymized: row.is_anonymized,
        is_leaving: row.is_leaving,
    })?;
    Ok(HeldProperty {
        photos_version: row.photos_version,
        is_closed: row.is_removed || row.is_anonymized,
    })
}

/// Before a write that locks the property by itself, and that alone does not see who its captor is.
pub async fn lock_in_agency(
    conn: &mut PgConnection,
    writer: &Writer<'_>,
    property_id: Uuid,
) -> Result<(), UseCaseError> {
    if writer.actor.agency_member_id().is_some() {
        lock_property(conn, writer, property_id).await?;
    }
    Ok(())
}
