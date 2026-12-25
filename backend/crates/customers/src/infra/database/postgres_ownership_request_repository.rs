#[cfg(test)]
mod tests;

use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::membership;
use super::owned_properties::{OwnedProperties, refuse_named_by_another_captor};
use super::owner_notices::{erase_previous, tell_broker};
use super::ownership_requests::{add_history, status as stored_status};
use super::scope::sees_contact;
use super::{contacts, stored};
use crate::application::repositories::traits::{
    ListedOwnershipRequest, NewOwnershipRequest, OwnershipAnswer, OwnershipRequestFilter,
    OwnershipRequestRepository, RequestAudit, RequestStep,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    AgencyMember, HistoryChange, OwnerNoticeKind, OwnershipChange, OwnershipRequest, RequestSide,
    RequestStatus,
};
use crate::enterprise::value_objects::Ownership;

const ALREADY_OPEN: &str = "Já existe um pedido aberto para este cliente.";
const NO_LONGER_OPEN: &str = "Este pedido não vale mais.";

fn repeated(to: Ownership) -> UseCaseError {
    let message = match to {
        Ownership::Agency => {
            "A imobiliária já tem um cadastro com este documento e o mesmo responsável. Troque o responsável de um dos dois e tente de novo."
        }
        Ownership::Broker => {
            "Este corretor já tem um cadastro com este documento. Este cliente não pode passar para ele."
        }
    };
    UseCaseError::Refused(message.into())
}

pub struct PostgresOwnershipRequestRepository {
    pool: PgPool,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresOwnershipRequestRepository {
    pub fn new(pool: PgPool, properties: Arc<dyn OwnedProperties>) -> Self {
        Self { pool, properties }
    }

    async fn refuse_named(
        &self,
        conn: &mut PgConnection,
        who: AgencyMember,
        workspace_id: Uuid,
        contact_id: Uuid,
        change: OwnershipChange,
    ) -> Result<(), UseCaseError> {
        let brought_by = (change.to == Ownership::Broker).then_some(change.broker_member_id);
        let (properties, ids) = (self.properties.as_ref(), [contact_id]);
        let who = Some(who);
        refuse_named_by_another_captor(properties, conn, workspace_id, &ids, brought_by, who).await
    }
}

#[derive(sqlx::FromRow)]
pub struct RequestRow {
    id: Uuid,
    contact_id: Uuid,
    from_member_id: Option<Uuid>,
    to_member_id: Option<Uuid>,
    side: String,
    requested_by_member_id: Uuid,
    reason: Option<String>,
    status: String,
    created_at: OffsetDateTime,
    answered_at: Option<OffsetDateTime>,
    answered_by_member_id: Option<Uuid>,
}

pub const COLUMNS: &str = "r.id, r.contact_id, r.from_member_id, r.to_member_id, r.side, \
     r.requested_by_member_id, r.reason, r.status, r.created_at, r.answered_at, r.answered_by_member_id";

impl TryFrom<RequestRow> for OwnershipRequest {
    type Error = UseCaseError;

    fn try_from(row: RequestRow) -> Result<Self, Self::Error> {
        let to = match row.to_member_id {
            Some(_) => Ownership::Broker,
            None => Ownership::Agency,
        };
        let broker_member_id = stored(
            "ownership_requests",
            row.to_member_id.or(row.from_member_id),
        )?;
        Ok(Self {
            id: row.id,
            contact_id: row.contact_id,
            change: OwnershipChange {
                to,
                broker_member_id,
                side: stored("ownership_requests.side", RequestSide::parse(&row.side))?,
                requested_by: row.requested_by_member_id,
            },
            reason: row.reason,
            status: stored_status(&row.status)?,
            created_at: row.created_at,
            answered_at: row.answered_at,
            answered_by: row.answered_by_member_id,
        })
    }
}

fn member_of(scope: Scope) -> Result<AgencyMember, UseCaseError> {
    scope.agency_member().ok_or(UseCaseError::Forbidden)
}

/// Another customer already has the document on the side this one would go to.
/// Says whether the person who acts sees that customer.
async fn repeated_there(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
    change: OwnershipChange,
) -> Result<Option<bool>, UseCaseError> {
    let sees = sees_contact("other", 4);
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT coalesce({sees}, false) FROM customers.contacts own \
         JOIN customers.contacts other ON other.workspace_id = own.workspace_id \
         AND other.document = own.document AND other.id <> own.id \
         WHERE own.workspace_id = $1 AND own.id = $2 AND other.deleted_at IS NULL \
         AND other.transferred_at IS NULL \
         AND CASE WHEN $3::uuid IS NULL \
             THEN other.ownership = 'agency' AND other.assignee_member_id = own.assignee_member_id \
             ELSE other.owner_member_id = $3 END LIMIT 1"
    )))
    .bind(scope.workspace_id())
    .bind(contact_id)
    .bind((change.to == Ownership::Broker).then_some(change.broker_member_id))
    .bind(scope.only_member())
    .fetch_optional(conn)
    .await?)
}

async fn change_owner(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    change: OwnershipChange,
) -> Result<(), UseCaseError> {
    let [from, to] = match change.to {
        Ownership::Agency => [Some(change.broker_member_id), None],
        Ownership::Broker => [None, Some(change.broker_member_id)],
    };
    let changed = sqlx::query(
        "UPDATE customers.contacts SET ownership = $3, owner_member_id = $5, version = version + 1, \
         updated_at = now(), \
         ownership_reviewed_at = CASE WHEN $5::uuid IS NULL THEN ownership_reviewed_at ELSE now() END, \
         ownership_reviewed_as_repeated = CASE WHEN $5::uuid IS NULL THEN ownership_reviewed_as_repeated \
         ELSE true END \
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL AND transferred_at IS NULL AND ownership IS NOT NULL AND owner_member_id IS NOT DISTINCT FROM $4 \
         AND ($5::uuid IS NULL OR assignee_member_id = $5)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .bind(change.to.as_str())
    .bind(from)
    .bind(to)
    .execute(&mut *conn)
    .await
    // Another one with the document arrived after the check: the next try finds it.
    .map_err(|error| match contacts::document_taken(error) {
        UseCaseError::Validation { .. } => UseCaseError::Conflict("contact".into()),
        error => error,
    })?;
    if changed.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("contact".into()));
    }
    if change.to == Ownership::Agency {
        sqlx::query(
            "UPDATE customers.contact_data_facts SET kept_value = NULL \
             WHERE workspace_id = $1 AND contact_id = $2 AND kept_value IS NOT NULL",
        )
        .bind(workspace_id)
        .bind(contact_id)
        .execute(&mut *conn)
        .await?;
        erase_previous(conn, workspace_id, contact_id).await?;
    }
    Ok(())
}

#[async_trait]
impl OwnershipRequestRepository for PostgresOwnershipRequestRepository {
    async fn open(
        &self,
        scope: Scope,
        author_id: Uuid,
        request: NewOwnershipRequest<'_>,
        audit: RequestAudit<'_>,
    ) -> Result<Uuid, UseCaseError> {
        let who = member_of(scope)?;
        let (workspace_id, contact_id) = (scope.workspace_id(), request.contact_id);
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let sees = sees_contact("contacts", 3);
        let (owner, assignee): (Option<Uuid>, Option<Uuid>) =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT owner_member_id, assignee_member_id FROM customers.contacts \
                 WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL AND ownership IS NOT NULL \
                 AND {sees} FOR UPDATE"
            )))
            .bind(workspace_id)
            .bind(contact_id)
            .bind(scope.only_member())
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        let change = OwnershipChange::ask(who, owner, assignee, request.team)?;
        // A broker who does not see the other one is told nothing: the manager gets the reason.
        if repeated_there(&mut tx, scope, contact_id, change).await? == Some(true) {
            return Err(repeated(change.to));
        }
        self.refuse_named(&mut tx, who, workspace_id, contact_id, change)
            .await?;
        let [from, to] = match change.to {
            Ownership::Agency => [Some(change.broker_member_id), None],
            Ownership::Broker => [None, Some(change.broker_member_id)],
        };
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO customers.ownership_requests (id, workspace_id, contact_id, from_member_id, \
             to_member_id, side, requested_by_member_id, reason, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(workspace_id)
        .bind(contact_id)
        .bind(from)
        .bind(to)
        .bind(change.side.as_str())
        .bind(change.requested_by)
        .bind(request.reason)
        .bind(clock::now())
        .execute(&mut *tx)
        .await
        .map_err(|error| match &error {
            sqlx::Error::Database(database)
                if database.constraint() == Some("ownership_requests_open_unique") =>
            {
                UseCaseError::Refused(ALREADY_OPEN.into())
            }
            _ => error.into(),
        })?;
        let asked = HistoryChange::OwnershipRequested {
            contact_id,
            to: change.to,
        };
        add_history(&mut tx, workspace_id, Some(author_id), asked).await?;
        let (broker, kind) = (change.broker_member_id, OwnerNoticeKind::RequestOpened);
        tell_broker(
            &mut tx,
            scope,
            contact_id,
            broker,
            (kind, false),
            clock::now(),
        )
        .await?;
        let step = RequestStep {
            contact_id,
            change,
            status: RequestStatus::Open,
            is_repeated: false,
        };
        outbox::publish(&mut tx, &audit(step)?).await?;
        tx.commit().await?;
        Ok(id)
    }

    async fn answer(
        &self,
        scope: Scope,
        author_id: Uuid,
        id: Uuid,
        answer: OwnershipAnswer,
        audit: RequestAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let who = member_of(scope)?;
        let workspace_id = scope.workspace_id();
        let not_found = || UseCaseError::NotFound("ownership_request");
        // Who receives never changes in a request, so it can be read before the locks.
        let receiver: Option<Uuid> = sqlx::query_scalar(
            "SELECT to_member_id FROM customers.ownership_requests WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        let receiver = receiver.filter(|_| matches!(answer, OwnershipAnswer::Accept { .. }));
        let mut tx = membership::begin(&self.pool, scope, receiver.as_slice()).await?;
        // The contact first, as every other write does.
        let version: i64 = sqlx::query_scalar(
            "SELECT c.version FROM customers.contacts c JOIN customers.ownership_requests r \
             ON r.workspace_id = c.workspace_id AND r.contact_id = c.id \
             WHERE r.workspace_id = $1 AND r.id = $2 FOR UPDATE OF c",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(not_found)?;
        let row: RequestRow = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM customers.ownership_requests r \
             WHERE r.workspace_id = $1 AND r.id = $2 FOR UPDATE"
        )))
        .bind(workspace_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        let request = OwnershipRequest::try_from(row)?;
        let change = request.change;
        if !change.is_seen_by(who) {
            return Err(not_found());
        }
        let status = answer.status();
        let is_allowed = match answer {
            OwnershipAnswer::Cancel => change.can_cancel(who),
            _ => change.can_answer(who),
        };
        if !is_allowed {
            return Err(UseCaseError::Forbidden);
        }
        if request.status != RequestStatus::Open {
            return Err(UseCaseError::Refused(NO_LONGER_OPEN.into()));
        }
        if let OwnershipAnswer::Accept { contact_version } = answer
            && contact_version != version
        {
            return Err(UseCaseError::Conflict("contact".into()));
        }
        let mut step = RequestStep {
            contact_id: request.contact_id,
            change,
            status,
            is_repeated: false,
        };
        let (mut author, mut answered_by) = (Some(author_id), Some(who.id));
        if status == RequestStatus::Accepted {
            match repeated_there(&mut tx, scope, request.contact_id, change).await? {
                Some(true) => return Err(repeated(change.to)),
                Some(false) => {
                    step.status = RequestStatus::Cancelled;
                    step.is_repeated = true;
                    (author, answered_by) = (None, None);
                }
                None => {
                    let contact_id = request.contact_id;
                    self.refuse_named(&mut tx, who, workspace_id, contact_id, change)
                        .await?;
                    change_owner(&mut tx, workspace_id, contact_id, change).await?;
                }
            }
        }
        sqlx::query(
            "UPDATE customers.ownership_requests SET status = $3, answered_at = $4, \
             answered_by_member_id = $5 WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(step.status.as_str())
        .bind(clock::now())
        .bind(answered_by)
        .execute(&mut *tx)
        .await?;
        let answered = HistoryChange::OwnershipAnswered {
            contact_id: request.contact_id,
            to: change.to,
            status: step.status,
        };
        add_history(&mut tx, workspace_id, author, answered).await?;
        let kind = match step.status {
            RequestStatus::Accepted => OwnerNoticeKind::RequestAccepted,
            RequestStatus::Refused => OwnerNoticeKind::RequestRefused,
            _ => OwnerNoticeKind::RequestCancelled,
        };
        let (contact_id, broker) = (request.contact_id, change.broker_member_id);
        tell_broker(
            &mut tx,
            scope,
            contact_id,
            broker,
            (kind, false),
            clock::now(),
        )
        .await?;
        outbox::publish(&mut tx, &audit(step)?).await?;
        tx.commit().await?;
        if step.is_repeated {
            return Err(UseCaseError::Refused(NO_LONGER_OPEN.into()));
        }
        Ok(())
    }

    async fn list(
        &self,
        scope: Scope,
        filter: OwnershipRequestFilter,
        page: PageRequest,
    ) -> Result<(Vec<ListedOwnershipRequest>, u64), UseCaseError> {
        const SHOWN: &str = "FROM customers.ownership_requests r JOIN customers.contacts c \
             ON c.workspace_id = r.workspace_id AND c.id = r.contact_id \
             WHERE r.workspace_id = $1 AND ($2::uuid IS NULL OR r.from_member_id = $2 OR r.to_member_id = $2) \
             AND ($3::text IS NULL OR r.status = $3) AND (NOT $4 OR (r.status = 'open' \
             AND CASE r.side WHEN 'broker' THEN $2 IS NULL AND coalesce(r.from_member_id, r.to_member_id) <> $5 \
             ELSE coalesce(r.from_member_id, r.to_member_id) = $5 END))";
        let who = member_of(scope)?;
        let status = filter.status.map(RequestStatus::as_str);
        let mut conn = self.pool.acquire().await?;
        let total: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {SHOWN}")))
                .bind(scope.workspace_id())
                .bind(scope.only_member())
                .bind(status)
                .bind(filter.is_answerable)
                .bind(who.id)
                .fetch_one(&mut *conn)
                .await?;
        #[derive(sqlx::FromRow)]
        struct Listed {
            #[sqlx(flatten)]
            request: RequestRow,
            sees: Option<bool>,
            contact_name: String,
        }
        let sees = sees_contact("c", 2);
        let rows: Vec<Listed> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS}, c.deleted_at IS NULL AND {sees} AS sees, c.name AS contact_name \
             {SHOWN} ORDER BY r.created_at DESC, r.id DESC LIMIT $6 OFFSET $7"
        )))
        .bind(scope.workspace_id())
        .bind(scope.only_member())
        .bind(status)
        .bind(filter.is_answerable)
        .bind(who.id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(conn.as_mut())
        .await?;
        let listed = rows
            .into_iter()
            .map(|row| {
                let sees = row.sees == Some(true);
                let mut request = OwnershipRequest::try_from(row.request)?;
                // The reason may say who the customer is.
                request.reason = request.reason.filter(|_| sees);
                Ok(ListedOwnershipRequest {
                    request,
                    contact_name: sees.then_some(row.contact_name),
                })
            })
            .collect::<Result<_, UseCaseError>>()?;
        Ok((listed, total as u64))
    }
}
