use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use uuid::Uuid;

use super::scope::{sees_contact, sees_deal};
use super::{contacts, deals};
use crate::application::scope::Scope;

pub const LIVE: &str = "(CASE WHEN t.deal_id IS NULL \
     THEN EXISTS (SELECT 1 FROM customers.contacts c \
          WHERE c.workspace_id = t.workspace_id AND c.id = t.contact_id AND c.deleted_at IS NULL) \
     ELSE EXISTS (SELECT 1 FROM customers.deals d \
          WHERE d.workspace_id = t.workspace_id AND d.id = t.deal_id AND d.deleted_at IS NULL) END)";

pub fn visible(member: u8, user: u8) -> String {
    let (contact, deal) = (sees_contact("c", member), sees_deal("d", user));
    format!(
        "(CASE WHEN t.deal_id IS NULL \
         THEN EXISTS (SELECT 1 FROM customers.contacts c WHERE c.workspace_id = t.workspace_id \
              AND c.id = t.contact_id AND c.deleted_at IS NULL AND {contact}) \
         ELSE EXISTS (SELECT 1 FROM customers.deals d WHERE d.workspace_id = t.workspace_id \
              AND d.id = t.deal_id AND d.deleted_at IS NULL AND {deal}) END)"
    )
}

pub async fn hold(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Option<Uuid>,
    deal_id: Option<Uuid>,
) -> Result<(), UseCaseError> {
    if let Some(contact_id) = contact_id {
        let scope = scope_of_contact(conn, scope, contact_id, deal_id).await?;
        contacts::hold(conn, scope, &[contact_id])
            .await
            .map_err(gone("contact_id", "Este cliente não está mais cadastrado."))?;
    }
    if let Some(deal_id) = deal_id {
        deals::hold(conn, scope, deal_id)
            .await
            .map_err(gone("deal_id", "Este negócio não existe mais."))?;
    }
    Ok(())
}

pub async fn scope_of_contact(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
    deal_id: Option<Uuid>,
) -> Result<Scope, UseCaseError> {
    let (Some(user_id), Some(deal_id)) = (scope.only_user(), deal_id) else {
        return Ok(scope);
    };
    let sees = sees_deal("d", 4);
    let is_in_seen_deal: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 FROM customers.deal_parties p \
         JOIN customers.deals d ON d.workspace_id = p.workspace_id AND d.id = p.deal_id \
         WHERE p.workspace_id = $1 AND p.contact_id = $2 AND p.deal_id = $3 \
         AND d.deleted_at IS NULL AND {sees})"
    )))
    .bind(scope.workspace_id())
    .bind(contact_id)
    .bind(deal_id)
    .bind(user_id)
    .fetch_one(conn)
    .await?;
    Ok(if is_in_seen_deal {
        Scope::everything_in(scope.workspace_id())
    } else {
        scope
    })
}

fn gone(field: &'static str, message: &'static str) -> impl Fn(UseCaseError) -> UseCaseError {
    move |error| match error {
        UseCaseError::NotFound(_) => UseCaseError::validation(field, message),
        error => error,
    }
}
