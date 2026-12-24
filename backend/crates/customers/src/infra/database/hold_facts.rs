use shared_kernel::{UseCaseError, clock};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::scope::Scope;
use crate::enterprise::entities::{Activity, ActivityContent};
use crate::enterprise::value_objects::{RecordKind, StageKind};

const PROPOSAL: &str = "proposal";
const DOCUMENTATION: &str = "documentation";

pub async fn stage_reached(
    conn: &mut PgConnection,
    scope: Scope,
    deal_id: Uuid,
    from: Option<StageKind>,
    to: StageKind,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    use StageKind::{Closed, Documentation, Lost, New, Open};
    let Some(member_id) = scope.agency_member_id() else {
        return Ok(());
    };
    let workspace_id = scope.workspace_id();
    match (from, to) {
        (Some(Documentation), Documentation) => Ok(()),
        (_, Documentation) => {
            let fact = Fact {
                deal_id,
                reason: DOCUMENTATION,
                activity_id: None,
            };
            record(conn, workspace_id, member_id, fact, now).await
        }
        // Closing keeps the fact live, so without a live one the sale was not closed from Documentação.
        (Some(Closed), New | Open) if !in_documentation(conn, workspace_id, deal_id).await? => {
            Ok(())
        }
        (Some(Documentation | Closed), New | Open) => {
            let reason = Some(DOCUMENTATION);
            end(conn, workspace_id, &[deal_id], reason, Some(member_id), now).await
        }
        (_, Lost) => end(conn, workspace_id, &[deal_id], None, Some(member_id), now).await,
        _ => Ok(()),
    }
}

async fn in_documentation(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    deal_id: Uuid,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.hold_facts \
         WHERE workspace_id = $1 AND deal_id = $2 AND reason = $3 AND ended_at IS NULL)",
    )
    .bind(workspace_id)
    .bind(deal_id)
    .bind(DOCUMENTATION)
    .fetch_one(conn)
    .await?)
}

pub async fn end_all(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    deal_ids: &[Uuid],
    by_member_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    end(conn, workspace_id, deal_ids, None, by_member_id, now).await
}

pub async fn activity_changed(
    conn: &mut PgConnection,
    author_member_id: Option<Uuid>,
    before: Option<&Activity>,
    after: Option<&Activity>,
) -> Result<(), UseCaseError> {
    let (Some(member_id), Some(activity)) = (author_member_id, after.or(before)) else {
        return Ok(());
    };
    let Some(deal_id) = activity.deal_id() else {
        return Ok(());
    };
    let now = clock::now();
    // Someone else may have changed the kind of this record in between, which leaves the fact live.
    match (
        before.is_some_and(is_proposal),
        after.is_some_and(is_proposal),
    ) {
        (false, true) => {
            let fact = Fact {
                deal_id,
                reason: PROPOSAL,
                activity_id: Some(activity.id()),
            };
            record(conn, activity.workspace_id(), member_id, fact, now).await
        }
        (_, false) => {
            sqlx::query(
                "UPDATE customers.hold_facts SET ended_at = $5, ended_by_member_id = $4 \
                 WHERE workspace_id = $1 AND deal_id = $2 AND activity_id = $3 AND member_id = $4 \
                 AND ended_at IS NULL",
            )
            .bind(activity.workspace_id())
            .bind(deal_id)
            .bind(activity.id())
            .bind(member_id)
            .bind(now)
            .execute(conn)
            .await?;
            Ok(())
        }
        (true, true) => Ok(()),
    }
}

fn is_proposal(activity: &Activity) -> bool {
    matches!(
        activity.data().content,
        ActivityContent::Record {
            kind: RecordKind::Proposal,
            ..
        }
    )
}

struct Fact {
    deal_id: Uuid,
    reason: &'static str,
    activity_id: Option<Uuid>,
}

async fn record(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    member_id: Uuid,
    fact: Fact,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.hold_facts \
         (id, workspace_id, deal_id, member_id, reason, activity_id, recorded_at) \
         SELECT $1, $2, $3, $4, $5, $6, $7 WHERE $6 IS NULL OR NOT EXISTS ( \
             SELECT FROM customers.hold_facts \
             WHERE workspace_id = $2 AND deal_id = $3 AND member_id = $4 AND activity_id = $6 \
             AND ended_at IS NULL)",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(fact.deal_id)
    .bind(member_id)
    .bind(fact.reason)
    .bind(fact.activity_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

// Ended by who recorded it, a fact may still count at the departure. Ended by anyone else, it does not,
// so that ending replaces the first one and is never replaced.
async fn end(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    deal_ids: &[Uuid],
    reason: Option<&str>,
    by_member_id: Option<Uuid>,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE customers.hold_facts SET ended_at = $5, ended_by_member_id = $4 \
         WHERE workspace_id = $1 AND deal_id = ANY ($2) AND ($3::text IS NULL OR reason = $3) \
         AND (ended_at IS NULL \
              OR (ended_by_member_id = member_id AND member_id IS DISTINCT FROM $4))",
    )
    .bind(workspace_id)
    .bind(deal_ids)
    .bind(reason)
    .bind(by_member_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}
