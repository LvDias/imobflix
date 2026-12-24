use shared_kernel::{OutboxEvent, UseCaseError, clock};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::owner_notices::tell_broker;
use super::{activities, stored};
use crate::application::audit::with_cancelled_request;
use crate::application::repositories::traits::ExportedOwnershipRequest;
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    Activity, ActivityContent, ActivityData, HistoryChange, OwnerNoticeKind, RequestStatus,
};
use crate::enterprise::value_objects::Ownership;

const OPEN_REQUEST: &str = "Há um pedido aberto para mudar quem trouxe este cliente. Responda ou cancele o pedido antes de unir.";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cancelled {
    Any,
    OnlyToBroker,
}

pub async fn add_history(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    author_id: Option<Uuid>,
    change: HistoryChange,
) -> Result<(), UseCaseError> {
    let entry = history(workspace_id, author_id, change, clock::now())?;
    activities::insert(conn, &entry).await
}

/// Of a customer, and of no deal.
pub fn history(
    workspace_id: Uuid,
    author_id: Option<Uuid>,
    change: HistoryChange,
    now: OffsetDateTime,
) -> Result<Activity, UseCaseError> {
    let data = ActivityData {
        author_id,
        occurred_at: now,
        content: ActivityContent::History {
            deal_id: None,
            change,
        },
    };
    Activity::new(workspace_id, data, now)
}

/// For what makes an open request lose its sense. The caller holds the row of the contact.
pub async fn cancel_open(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
    which: Cancelled,
    audit: OutboxEvent,
) -> Result<OutboxEvent, UseCaseError> {
    let workspace_id = scope.workspace_id();
    let cancelled: Option<(bool, Uuid)> = sqlx::query_as(
        "UPDATE customers.ownership_requests SET status = 'cancelled', answered_at = now() \
         WHERE workspace_id = $1 AND contact_id = $2 AND status = 'open' \
         AND ($3 OR to_member_id IS NOT NULL) \
         RETURNING to_member_id IS NOT NULL, coalesce(from_member_id, to_member_id)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .bind(which == Cancelled::Any)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((is_to_broker, broker)) = cancelled else {
        return Ok(audit);
    };
    let change = HistoryChange::OwnershipAnswered {
        contact_id,
        to: destination(is_to_broker),
        status: RequestStatus::Cancelled,
    };
    add_history(conn, workspace_id, None, change).await?;
    let kind = (OwnerNoticeKind::RequestCancelled, true);
    tell_broker(conn, scope, contact_id, broker, kind, clock::now()).await?;
    Ok(with_cancelled_request(audit))
}

pub async fn refuse_open(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_ids: [Uuid; 2],
) -> Result<(), UseCaseError> {
    let is_open: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.ownership_requests \
         WHERE workspace_id = $1 AND contact_id = ANY ($2) AND status = 'open')",
    )
    .bind(workspace_id)
    .bind(contact_ids)
    .fetch_one(conn)
    .await?;
    if is_open {
        return Err(UseCaseError::Refused(OPEN_REQUEST.into()));
    }
    Ok(())
}

pub async fn list_of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<ExportedOwnershipRequest>, UseCaseError> {
    let rows: Vec<(bool, String, Option<String>, OffsetDateTime)> = sqlx::query_as(
        "SELECT to_member_id IS NOT NULL, status, reason, created_at FROM customers.ownership_requests \
         WHERE workspace_id = $1 AND contact_id = $2 ORDER BY created_at, id",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|(is_to_broker, value, reason, created_at)| {
            Ok(ExportedOwnershipRequest {
                to: destination(is_to_broker),
                status: status(&value)?,
                reason,
                created_at,
            })
        })
        .collect()
}

fn destination(is_to_broker: bool) -> Ownership {
    if is_to_broker {
        Ownership::Broker
    } else {
        Ownership::Agency
    }
}

pub fn status(value: &str) -> Result<RequestStatus, UseCaseError> {
    stored("ownership_requests.status", RequestStatus::parse(value))
}
