use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use uuid::Uuid;

use super::scope::sees_deal;
use crate::application::scope::Scope;
use crate::enterprise::value_objects::Placement;

const GAP: i64 = 1 << 20;

pub async fn choose(
    conn: &mut PgConnection,
    scope: Scope,
    stage_id: Uuid,
    deal_id: Uuid,
    placement: Placement,
) -> Result<i64, UseCaseError> {
    let workspace_id = scope.workspace_id();
    sqlx::query(
        "SELECT 1 FROM customers.stages \
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(stage_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| {
        UseCaseError::validation("stage_id", "Esta etapa não existe mais. Escolha outra.")
    })?;
    if let Some(position) = free(conn, scope, stage_id, deal_id, placement).await? {
        return Ok(position);
    }
    spread(conn, workspace_id, stage_id, deal_id).await?;
    free(conn, scope, stage_id, deal_id, placement)
        .await?
        .ok_or_else(|| UseCaseError::Internal("no free place in the stage".into()))
}

async fn free(
    conn: &mut PgConnection,
    scope: Scope,
    stage_id: Uuid,
    deal_id: Uuid,
    placement: Placement,
) -> Result<Option<i64>, UseCaseError> {
    let sees = sees_deal("o", 5);
    let anchor = match placement {
        Placement::After(anchor) => Some(anchor),
        Placement::First | Placement::Last => None,
    };
    let (first, last, above, below): (Option<i64>, Option<i64>, Option<i64>, Option<i64>) =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "WITH others AS (SELECT id, workspace_id, transferred_at, position FROM customers.deals \
             WHERE workspace_id = $1 AND stage_id = $2 AND id <> $3 AND deleted_at IS NULL), \
             above AS (SELECT o.position FROM others o WHERE o.id = $4 AND {sees}) \
             SELECT min(position), max(position), (SELECT position FROM above), \
             min(position) FILTER (WHERE position > (SELECT position FROM above)) FROM others"
        )))
        .bind(scope.workspace_id())
        .bind(stage_id)
        .bind(deal_id)
        .bind(anchor)
        .bind(scope.only_user())
        .fetch_one(conn)
        .await?;
    match placement {
        Placement::First => Ok(Some(first.map_or(0, |first| first - GAP))),
        Placement::Last => Ok(Some(last.map_or(0, |last| last + GAP))),
        Placement::After(_) => {
            let above = above.ok_or_else(|| UseCaseError::Conflict("deal".into()))?;
            Ok(match below {
                None => Some(above + GAP),
                Some(below) => (below - above > 1).then(|| above + (below - above) / 2),
            })
        }
    }
}

/// Also locks the card that moves, in the same command: the caller writes it next, and nobody may lock two
/// deals out of the order of their ids.
async fn spread(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    stage_id: Uuid,
    deal_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM customers.deals WHERE workspace_id = $1 AND deleted_at IS NULL \
         AND (stage_id = $2 OR id = $3) ORDER BY id FOR NO KEY UPDATE",
    )
    .bind(workspace_id)
    .bind(stage_id)
    .bind(deal_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE customers.deals d SET position = place.position FROM ( \
         SELECT id, max(position) OVER () + row_number() OVER (ORDER BY position) * $3 AS position \
         FROM customers.deals WHERE workspace_id = $1 AND stage_id = $2 AND deleted_at IS NULL) AS place \
         WHERE d.workspace_id = $1 AND d.id = place.id",
    )
    .bind(workspace_id)
    .bind(stage_id)
    .bind(GAP)
    .execute(conn)
    .await?;
    Ok(())
}
