use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::scope::{names_who_left, sees_deal};
use crate::application::scope::Scope;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct NamedDeal {
    pub deal_id: Uuid,
    pub property_title: Option<String>,
    pub buyer_name: Option<String>,
}

pub async fn deal_names(
    pool: &PgPool,
    actor: &Actor,
    deal_ids: &[Uuid],
) -> Result<Vec<NamedDeal>, UseCaseError> {
    let scope = if actor.agency_member_id().is_some() {
        Scope::from(actor)
    } else {
        Scope::everything_in(actor.workspace_id())
    };
    let sees = sees_deal("d", 4);
    let is_named = names_who_left("d.closed_on IS NOT NULL", scope);
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT d.id AS deal_id, d.property_title, (SELECT CASE WHEN c.transferred_at IS NULL OR {is_named} THEN c.name END FROM customers.deal_parties p \
         JOIN customers.contacts c ON c.workspace_id = p.workspace_id AND c.id = p.contact_id \
         WHERE $3 AND p.workspace_id = d.workspace_id AND p.deal_id = d.id \
         AND p.role = 'buyer' AND c.deleted_at IS NULL ORDER BY p.position LIMIT 1) AS buyer_name \
         FROM customers.deals d \
         WHERE d.workspace_id = $1 AND d.id = ANY ($2) AND d.deleted_at IS NULL AND {sees}"
    )))
    .bind(scope.workspace_id())
    .bind(deal_ids)
    .bind(actor.require("customer:read").is_ok())
    .bind(scope.only_user())
    .fetch_all(pool)
    .await?)
}
