use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Encryption, UseCaseError};
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::contacts::STILL_STORED;
use super::departure_requests::{last_day, name_context};
use super::owned_properties::OwnedProperties;
use super::scope::sees_contact;
use super::stored;
use crate::application::repositories::traits::{
    AskedOf, AskedOfWhoLeft, CustomerRequestKind, RequestToAnswer, RequestToAnswerRepository,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::DataBlock;
use crate::enterprise::value_objects::DocumentKind;

// shortcut: the first 500 of each account and of the departures, by term; page in SQL if there are ever more.
const MAX_REQUESTS: i64 = 500;

pub struct PostgresRequestToAnswerRepository {
    pool: PgPool,
    encryption: Encryption,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresRequestToAnswerRepository {
    pub fn new(pool: PgPool, encryption: Encryption, properties: Arc<dyn OwnedProperties>) -> Self {
        Self {
            pool,
            encryption,
            properties,
        }
    }
}

#[derive(sqlx::FromRow)]
struct BrokerRow {
    id: Uuid,
    customer_name: Option<String>,
    reason: Option<String>,
    block: Option<String>,
    document_kind: Option<String>,
    created_at: OffsetDateTime,
    contest_until: Date,
    is_attached: bool,
}

#[derive(sqlx::FromRow)]
struct WhoLeftRow {
    id: Uuid,
    workspace_id: Uuid,
    departure_id: Uuid,
    member_id: Uuid,
    kind: String,
    customer_name: Option<Vec<u8>>,
    note: Option<String>,
    block: Option<String>,
    document_kind: Option<String>,
    created_at: OffsetDateTime,
    answer_until: Date,
    is_attached: bool,
    has_arrived: bool,
    is_held: bool,
    was_removed: bool,
    contested_before: bool,
    has_own_erasure_request: bool,
}

fn block_of(block: Option<String>) -> Result<Option<DataBlock>, UseCaseError> {
    block
        .map(|block| stored("requests.block", DataBlock::parse(&block)))
        .transpose()
}

fn kind_of(kind: Option<String>) -> Result<Option<DocumentKind>, UseCaseError> {
    kind.map(|kind| stored("contact_documents.kind", DocumentKind::parse(&kind)))
        .transpose()
}

#[async_trait]
impl RequestToAnswerRepository for PostgresRequestToAnswerRepository {
    async fn of_broker(
        &self,
        scope: Scope,
        today: Date,
    ) -> Result<Vec<RequestToAnswer>, UseCaseError> {
        let who = scope.agency_member().ok_or(UseCaseError::Forbidden)?;
        let sees = format!("({STILL_STORED} AND {})", sees_contact("c", 2));
        let rows: Vec<BrokerRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT r.id, CASE WHEN {sees} THEN c.name END AS customer_name, \
             CASE WHEN {sees} THEN r.reason END AS reason, r.block, \
             (SELECT f.kind FROM customers.contact_documents f \
              WHERE f.workspace_id = r.workspace_id AND f.id = r.document_id) AS document_kind, \
             r.created_at, r.contest_until, r.attachment_key IS NOT NULL AS is_attached \
             FROM customers.erasure_requests r JOIN customers.contacts c \
             ON c.workspace_id = r.workspace_id AND c.id = r.contact_id \
             WHERE r.workspace_id = $1 AND r.broker_member_id = $3 AND r.status = 'open' \
             AND r.contested_at IS NULL AND r.departed_at IS NULL AND r.contest_until >= $4 \
             ORDER BY r.contest_until, r.created_at, r.id LIMIT $5"
        )))
        .bind(scope.workspace_id())
        .bind(scope.only_member())
        .bind(who.id)
        .bind(today)
        .bind(MAX_REQUESTS)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(RequestToAnswer {
                    id: row.id,
                    workspace_id: scope.workspace_id(),
                    kind: CustomerRequestKind::Erasure,
                    customer_name: row.customer_name,
                    block: block_of(row.block)?,
                    document_kind: kind_of(row.document_kind)?,
                    recorded_at: row.created_at,
                    answer_until: Some(row.contest_until),
                    is_attached: row.is_attached,
                    asked: AskedOf::Broker { reason: row.reason },
                })
            })
            .collect()
    }

    async fn of_who_left(
        &self,
        user_id: Uuid,
        today: Date,
    ) -> Result<Vec<RequestToAnswer>, UseCaseError> {
        let last_day = last_day("r", "$2");
        let mut conn = self.pool.acquire().await?;
        // Open as in the page of the departure, and an erasure only while it can still be contested.
        let rows: Vec<WhoLeftRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT r.id, r.workspace_id, r.departure_id, e.member_id, r.kind, r.customer_name, r.note, r.block, \
             (SELECT f.kind FROM customers.contact_documents f \
              WHERE f.workspace_id = r.workspace_id AND f.id = r.document_id) AS document_kind, \
             r.created_at, {last_day} AS answer_until, \
             (o.attached_at IS NOT NULL AND o.departed_at IS NULL) AS is_attached, \
             p.arrived_at IS NOT NULL AS has_arrived, \
             l.contact_id IS NOT NULL AND l.left_at IS NULL AS is_held, l.contact_id IS NULL AS was_removed, \
             r.contested_before, EXISTS (SELECT FROM customers.broker_requests b WHERE b.departure_id = r.departure_id \
             AND b.contact_id = r.contact_id AND b.kind = 'erasure') AS has_own_erasure_request \
             FROM customers.departure_requests r JOIN customers.departures e ON e.id = r.departure_id \
             LEFT JOIN customers.erasure_requests o ON o.id = r.erasure_request_id \
             LEFT JOIN customers.departure_contacts l ON l.departure_id = r.departure_id AND l.contact_id = r.contact_id \
             LEFT JOIN customers.departure_packages p ON p.departure_id = r.departure_id AND p.contact_id = r.contact_id \
             WHERE e.user_id = $1 AND r.answer IS NULL AND r.customer_name IS NOT NULL AND NOT r.waits_for_hold \
             AND (r.kind <> 'erasure' OR p.arrived_at IS NOT NULL OR {last_day} >= $2) \
             ORDER BY r.kind <> 'erasure' OR p.arrived_at IS NOT NULL, {last_day}, r.created_at, r.id LIMIT $3"
        )))
        .bind(user_id)
        .bind(today)
        .bind(MAX_REQUESTS)
        .fetch_all(&mut *conn)
        .await?;
        let departures: HashSet<_> = rows
            .iter()
            .map(|row| (row.workspace_id, row.departure_id))
            .collect();
        let mut with_properties = HashSet::new();
        for (workspace_id, departure_id) in departures {
            let properties = self.properties.as_ref();
            let listed = properties.list_departed(&mut conn, workspace_id, departure_id);
            if !listed.await?.is_empty() {
                with_properties.insert(departure_id);
            }
        }
        rows.into_iter()
            .map(|row| {
                let kind = CustomerRequestKind::parse(&row.kind);
                let kind = stored("departure_requests.kind", kind)?;
                let has_term = kind == CustomerRequestKind::Erasure && !row.has_arrived;
                let name = row.customer_name.as_deref();
                Ok(RequestToAnswer {
                    id: row.id,
                    workspace_id: row.workspace_id,
                    kind,
                    customer_name: name
                        .map(|name| self.encryption.decrypt(&name_context(row.id), name))
                        .transpose()?,
                    block: block_of(row.block)?,
                    document_kind: kind_of(row.document_kind)?,
                    recorded_at: row.created_at,
                    answer_until: has_term.then_some(row.answer_until),
                    is_attached: row.is_attached,
                    asked: AskedOf::WhoLeft(AskedOfWhoLeft {
                        departure_id: row.departure_id,
                        member_id: row.member_id,
                        note: row.note,
                        has_arrived: row.has_arrived,
                        is_held: row.is_held,
                        was_removed: row.was_removed,
                        contested_before: row.contested_before,
                        has_own_erasure_request: row.has_own_erasure_request,
                        has_properties: with_properties.contains(&row.departure_id),
                    }),
                })
            })
            .collect()
    }
}
