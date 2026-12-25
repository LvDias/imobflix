use shared_kernel::{Actor, PageRequest, UseCaseError};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::postgres_departure_record_repository::short_name;
use super::stored;
use crate::application::scope::Scope;
use crate::enterprise::value_objects::SimpleStage;

const ENDED_IS_SHOWN_FOR: Duration = Duration::days(30);

/// What the captor of a property reads of a deal that they do not see: no id of the deal, the customer or who
/// attends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowedDeal {
    pub property_id: Uuid,
    pub stage: SimpleStage,
    /// `None` when the deal entered the stage before the date was kept.
    pub since: Option<OffsetDateTime>,
    /// The first name and the last initial of the buyer. `None` without one that the account still shows.
    pub buyer: Option<String>,
}

/// Of the deals linked to `property_ids`, the ones without `actor` among who attends them, the last that moved
/// first. None for who sees every deal of the account. The caller has checked that `actor` is the captor of
/// each property.
pub async fn followed_deals(
    pool: &PgPool,
    actor: &Actor,
    property_ids: &[Uuid],
    page: PageRequest,
    now: OffsetDateTime,
) -> Result<(Vec<FollowedDeal>, u64), UseCaseError> {
    let Some(user_id) = Scope::from(actor).only_user() else {
        return Ok((Vec::new(), 0));
    };
    let followed = "FROM customers.deals d \
         JOIN customers.stages s ON s.workspace_id = d.workspace_id AND s.id = d.stage_id \
         WHERE d.workspace_id = $1 AND d.property_id = ANY ($2) \
         AND d.deleted_at IS NULL AND d.transferred_at IS NULL \
         AND NOT EXISTS (SELECT 1 FROM customers.deal_assignees a \
         WHERE a.workspace_id = d.workspace_id AND a.deal_id = d.id AND a.user_id = $3) \
         AND (s.simple_stage NOT IN ('closed', 'not_advanced') OR d.simple_stage_since > $4)";
    let ended_after = now - ENDED_IS_SHOWN_FOR;
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {followed}")))
        .bind(actor.workspace_id())
        .bind(property_ids)
        .bind(user_id)
        .bind(ended_after)
        .fetch_one(pool)
        .await?;
    // The first buyer, and never another party in their place.
    let rows: Vec<(Uuid, String, Option<OffsetDateTime>, Option<String>)> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT d.property_id, s.simple_stage, d.simple_stage_since, \
             (SELECT CASE WHEN c.deleted_at IS NULL AND c.anonymized_at IS NULL \
             AND c.transferred_at IS NULL THEN c.name END FROM customers.deal_parties p \
             JOIN customers.contacts c ON c.workspace_id = p.workspace_id AND c.id = p.contact_id \
             WHERE p.workspace_id = d.workspace_id AND p.deal_id = d.id AND p.role = 'buyer' \
             ORDER BY p.position LIMIT 1) \
             {followed} ORDER BY d.simple_stage_since DESC NULLS LAST, d.id DESC LIMIT $5 OFFSET $6"
        )))
        .bind(actor.workspace_id())
        .bind(property_ids)
        .bind(user_id)
        .bind(ended_after)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(pool)
        .await?;
    let deals = rows.into_iter().map(|(property_id, stage, since, buyer)| {
        Ok(FollowedDeal {
            property_id,
            stage: stored("stages.simple_stage", SimpleStage::parse(&stage))?,
            since,
            buyer: buyer.map(|name| short_name(&name)),
        })
    });
    Ok((
        deals.collect::<Result<_, UseCaseError>>()?,
        total.unsigned_abs(),
    ))
}
