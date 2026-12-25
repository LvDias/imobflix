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
    pub is_seen: bool,
}

/// By name. A removed one comes too, but never an anonymized or a merged one.
pub async fn contact_names(
    pool: &PgPool,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<Vec<NamedContact>, UseCaseError> {
    names(pool, actor, ids, false).await
}

/// As `contact_names`, for the people of a record that the actor reads whole: in an agency, also the
/// customers of another broker, whose id the caller never answers. Who left with a broker is not here.
pub async fn contact_names_in_record(
    pool: &PgPool,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<Vec<NamedContact>, UseCaseError> {
    names(pool, actor, ids, actor.agency_member_id().is_some()).await
}

async fn names(
    pool: &PgPool,
    actor: &Actor,
    ids: &[Uuid],
    has_unseen: bool,
) -> Result<Vec<NamedContact>, UseCaseError> {
    actor.require("customer:read")?;
    let scope = Scope::from(actor);
    let sees = sees_contact("contacts", 3);
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT id, name, whatsapp, deleted_at IS NOT NULL AS is_removed, \
         coalesce({sees}, FALSE) AS is_seen FROM customers.contacts \
         WHERE workspace_id = $1 AND id = ANY ($2) AND {STILL_STORED} \
         AND ({sees} OR ($4 AND transferred_at IS NULL)) ORDER BY name_key, id"
    )))
    .bind(scope.workspace_id())
    .bind(ids)
    .bind(scope.only_member())
    .bind(has_unseen)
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

const ASKED_TO_BE_ERASED: &str = "Há um pedido aberto para apagar os dados deste cliente. Só o titular ou um administrador que não trouxe o cliente pode registrar esta locação.";

/// As `hold_contacts`, for who enters a rental. It keeps their data, so while a request to erase is open
/// only an owner or an admin who did not bring the customer adds them. Whoever opens a request waits for
/// these same customers.
pub async fn hold_for_rental(
    conn: &mut PgConnection,
    actor: &Actor,
    ids: &[Uuid],
) -> Result<(), UseCaseError> {
    hold_contacts(conn, actor, ids).await?;
    let member = Scope::from(actor).agency_member();
    let manager_id = member.filter(|who| who.is_manager).map(|who| who.id);
    let is_refused: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.erasure_requests WHERE workspace_id = $1 \
         AND contact_id = ANY ($2) AND status = 'open' AND ($3::uuid IS NULL OR broker_member_id = $3))",
    )
    .bind(actor.workspace_id())
    .bind(ids)
    .bind(manager_id)
    .fetch_one(conn)
    .await?;
    if is_refused {
        return Err(UseCaseError::Refused(ASKED_TO_BE_ERASED.into()));
    }
    Ok(())
}
