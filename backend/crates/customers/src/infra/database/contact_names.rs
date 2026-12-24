use shared_kernel::{Actor, UseCaseError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::contacts::{self, STILL_STORED};
use super::scope::sees_contact;
use crate::application::scope::Scope;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct NamedContact {
    pub id: Uuid,
    pub name: String,
    pub whatsapp: String,
    pub is_removed: bool,
}

/// By name. A removed one comes too, but never an anonymized or a merged one.
pub async fn contact_names(
    pool: &PgPool,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<Vec<NamedContact>, UseCaseError> {
    actor.require("customer:read")?;
    let scope = Scope::from(actor);
    let sees = sees_contact("contacts", 3);
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT id, name, whatsapp, deleted_at IS NOT NULL AS is_removed FROM customers.contacts \
         WHERE workspace_id = $1 AND id = ANY ($2) AND {STILL_STORED} AND {sees} ORDER BY name_key, id"
    )))
    .bind(scope.workspace_id())
    .bind(ids)
    .bind(scope.only_member())
    .fetch_all(pool)
    .await?)
}

/// Until the transaction ends, none of them can be removed, merged or anonymized. `NotFound` when
/// one already was, or is not a customer the actor sees.
pub async fn hold_contacts(
    conn: &mut PgConnection,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<(), UseCaseError> {
    contacts::hold(conn, Scope::from(actor), ids).await
}
