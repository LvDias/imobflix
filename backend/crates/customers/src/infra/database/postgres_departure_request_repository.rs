use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Actor, Channel, Encryption, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::departure_package::arrival::name_outside;
use super::departure_package::request::{
    Taken, ask_to_confirm_again, confirm_items, erase_copy, erase_what_waits, hold, kept_until,
};
use super::departure_requests::{
    IS_GONE, document_hash, erase_waiting, last_day, list_waiting_to_be_erased, name_context,
    name_for_the_broker, target_of, waits_to_be_erased,
};
use super::erasure::end_erasure_passed_on;
use super::owned_properties::OwnedProperties;
use super::owner_notices::tell_member;
use super::postgres_departure_record_repository::short_name;
use super::{membership, stored};
use crate::application::audit::{
    customer_request_recorded, departed_customers_searched, erasure_request_event,
};
use crate::application::ports::AccountPeople;
use crate::application::repositories::traits::{
    CustomerRequest, CustomerRequestAnswer, CustomerRequestKey, CustomerRequestKind,
    CustomerRequestReply, Departed, DepartedCustomer, DepartureRequestRepository, DueRequest,
    ErasureChange, NewCustomerRequest, SearchedNumber, UntoldRequest,
};
use crate::enterprise::entities::{
    DataBlock, ErasureTarget, OwnerNoticeKind, contested_attach_until, found_since,
};
use crate::enterprise::value_objects::DocumentKind;

/// [to confirm: LGPD, art. 18, § 6]
const DAYS_TO_ANSWER: i64 = 10;
// shortcut: one page has the first 500 requests of a departure; page them if there are ever more.
const MAX_REQUESTS: i64 = 500;

pub struct PostgresDepartureRequestRepository {
    pool: PgPool,
    encryption: Encryption,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresDepartureRequestRepository {
    pub fn new(pool: PgPool, encryption: Encryption, properties: Arc<dyn OwnedProperties>) -> Self {
        Self {
            pool,
            encryption,
            properties,
        }
    }
}

/// The whole customer asked to be erased, and that did not fall while a hold kept them here.
const ASKED_TO_BE_ERASED: &str = "(EXISTS (SELECT FROM customers.departure_requests r \
     LEFT JOIN customers.erasure_requests o ON o.id = r.erasure_request_id \
     WHERE r.kind = 'erasure' AND r.block IS NULL AND r.document_id IS NULL \
     AND r.departure_id = l.departure_id AND r.contact_id = l.contact_id \
     AND (r.erasure_request_id IS NULL OR o.status = 'open')) \
     OR EXISTS (SELECT FROM customers.broker_requests b WHERE b.departure_id = l.departure_id \
     AND b.contact_id = l.contact_id AND b.waits_for_copy) \
     OR EXISTS (SELECT FROM customers.erasure_requests o WHERE o.workspace_id = l.workspace_id \
     AND o.contact_id = l.contact_id AND o.target = 'contact' AND o.status = 'open' AND o.departed_at IS NOT NULL))";

/// The copy of the agency was erased by its term, and it still finds this line `l` by the document. The routine
/// clears the hash, and it does not have to run on time. `since` is the day of `found_since`, and `copied` who
/// `copied_since` it.
fn is_found_after_the_term(since: &str, copied: &str) -> String {
    format!(
        "(l.document_hash IS NOT NULL AND ((l.left_at AT TIME ZONE 'America/Sao_Paulo')::date >= {since} \
         OR l.contact_id = ANY ({copied})))"
    )
}

/// Whose 90 days count from the copy of a property, and did not end by `since`, or did not start yet.
pub(super) async fn copied_since(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Option<Uuid>,
    since: Date,
) -> Result<Vec<Uuid>, UseCaseError> {
    let copies = properties.last_copies(conn, workspace_id).await?;
    let copies = copies.into_iter();
    let counted =
        copies.filter(|(_, last)| last.is_none_or(|last| clock::business_date(last) >= since));
    Ok(counted.map(|(contact_id, _)| contact_id).collect())
}

/// The name of the record `c` is the name `$4`, whole or in part: the same first word, and every word of
/// the shorter one in the longer.
fn is_named(c: &str) -> String {
    let [record, asked] = [format!("{c}.name_key"), "customers.search_key($4)".into()]
        .map(|key| format!("string_to_array({key}, ' ')"));
    format!("(({record})[1] = ({asked})[1] AND ({record} <@ {asked} OR {asked} <@ {record}))")
}

fn refused(message: &str) -> UseCaseError {
    UseCaseError::Refused(message.into())
}

/// Who arrived was already anonymized in the individual account, so nothing is left to erase there.
async fn is_erased_there(
    conn: &mut PgConnection,
    departed: Departed,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departure_packages p \
         JOIN customers.arrivals a ON a.package_id = p.id JOIN customers.contacts there ON there.id = a.contact_id \
         WHERE p.workspace_id = $1 AND p.departure_id = $2 AND p.contact_id = $3 AND there.anonymized_at IS NOT NULL)",
    )
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_one(conn)
    .await?)
}

/// The answer ends the words: the name and what to correct are not needed any more.
async fn close(
    conn: &mut PgConnection,
    request_id: Uuid,
    answer: CustomerRequestAnswer,
    reason: Option<&str>,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE customers.departure_requests SET answer = $2, answered_at = $3, contest_reason = $4, \
         customer_name = NULL, note = NULL WHERE id = $1",
    )
    .bind(request_id)
    .bind(answer.as_str())
    .bind(now)
    .bind(reason)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct RequestRow {
    id: Uuid,
    workspace_id: Uuid,
    departure_id: Uuid,
    contact_id: Uuid,
    is_kept: Option<bool>,
    kind: String,
    customer_name: Option<Vec<u8>>,
    note: Option<String>,
    created_at: OffsetDateTime,
    answer_until: Date,
    answer: Option<String>,
    answered_at: Option<OffsetDateTime>,
    contest_reason: Option<String>,
    has_arrived: bool,
    arrived_contact_id: Option<Uuid>,
    block: Option<String>,
    document_kind: Option<String>,
    is_held: bool,
    was_removed: bool,
    was_applied: bool,
    is_attached: bool,
    contested_before: bool,
    has_own_erasure_request: bool,
}

/// Locked to be answered or applied.
#[derive(sqlx::FromRow)]
struct AskedRow {
    kind: String,
    is_open: bool,
    last_day: Date,
    is_gone: bool,
    block: Option<String>,
    document_id: Option<Uuid>,
    erasure_request_id: Option<Uuid>,
    has_copy: bool,
    recorded_by_user_id: Uuid,
    recorded_by_member_id: Uuid,
}

async fn lock_asked(
    conn: &mut PgConnection,
    id: Uuid,
    today: Date,
) -> Result<AskedRow, UseCaseError> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.kind, r.answer IS NULL AND NOT r.waits_for_hold \
         AND (r.kind = 'erasure' OR r.customer_name IS NOT NULL) AS is_open, {} AS last_day, \
         {IS_GONE} AS is_gone, r.block, r.document_id, r.erasure_request_id, \
         r.copy_erased_at IS NULL AND r.erasure_request_id IS NULL AS has_copy, r.recorded_by_user_id, \
         r.recorded_by_member_id \
         FROM customers.departure_requests r WHERE r.id = $1 FOR UPDATE",
        last_day("r", "$2")
    )))
    .bind(id)
    .bind(today)
    .fetch_one(conn)
    .await?)
}

/// About a held customer the request of the agency is contested, as the broker did before leaving, and
/// the agency learns it: the customer is still there.
async fn contest_held(
    conn: &mut PgConnection,
    user_id: Uuid,
    departed: Departed,
    request_id: Uuid,
    (reason, saw_document): (&str, bool),
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let (is_attached, is_agreed, asked_by, broker, block, document_id): (
        bool,
        bool,
        Uuid,
        Uuid,
        Option<String>,
        Option<Uuid>,
    ) = sqlx::query_as(
        "SELECT o.attached_at IS NOT NULL, o.agreed_at IS NOT NULL, o.requested_by_member_id, o.broker_member_id, o.block, o.document_id \
         FROM customers.erasure_requests o JOIN customers.departures e \
         ON e.workspace_id = o.workspace_id AND e.member_id = o.broker_member_id \
         WHERE o.workspace_id = $1 AND o.id = $2 AND o.status = 'open' AND o.contested_at IS NULL \
         AND e.id = $3 AND e.user_id = $4 FOR UPDATE OF o",
    )
    .bind(departed.workspace_id)
    .bind(request_id)
    .bind(departed.departure_id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| refused("Este pedido não vale mais."))?;
    if is_attached != saw_document {
        return Err(UseCaseError::Conflict("erasure_request".into()));
    }
    // The agency already said yes to what they recorded for the customer: this stays only on their page.
    if is_agreed {
        return Ok(());
    }
    sqlx::query(
        "UPDATE customers.erasure_requests SET contested_at = $3, contested_by_member_id = $4, \
         contest_reason = $5, attach_until = $6 WHERE workspace_id = $1 AND id = $2",
    )
    .bind(departed.workspace_id)
    .bind(request_id)
    .bind(now)
    .bind(broker)
    .bind(reason)
    .bind(contested_attach_until(now))
    .execute(&mut *conn)
    .await?;
    let about = (OwnerNoticeKind::ErasureContested, Some(broker));
    let (workspace_id, contact_id) = (departed.workspace_id, departed.contact_id);
    tell_member(conn, workspace_id, contact_id, asked_by, about, now).await?;
    let change = ErasureChange {
        request_id,
        contact_id,
        target: target_of(block.as_deref(), document_id)?,
    };
    let actor = Actor::new(user_id, workspace_id, Vec::new(), Channel::Web);
    outbox::publish(conn, &erasure_request_event(&actor, "contested", change)?).await
}

impl RequestRow {
    fn into_request(
        self,
        encryption: &Encryption,
        kept_until: Option<Date>,
    ) -> Result<CustomerRequest, UseCaseError> {
        let parsed = CustomerRequestKind::parse(&self.kind);
        let kind = stored("departure_requests.kind", parsed)?;
        let answer = match (self.answer, self.answered_at) {
            (Some(answer), Some(at)) => {
                let answer = CustomerRequestAnswer::parse(&answer);
                Some((stored("departure_requests.answer", answer)?, at))
            }
            _ => None,
        };
        let has_term =
            kind == CustomerRequestKind::Erasure && answer.is_none() && !self.has_arrived;
        let name = self.customer_name.as_deref();
        Ok(CustomerRequest {
            id: self.id,
            kind,
            customer_name: name
                .map(|name| encryption.decrypt(&name_context(self.id), name))
                .transpose()?,
            note: self.note,
            recorded_at: self.created_at,
            answer_until: has_term.then_some(self.answer_until),
            has_arrived: self.has_arrived,
            arrived_contact_id: self.arrived_contact_id,
            answer,
            kept_until,
            contest_reason: self.contest_reason,
            block: self
                .block
                .map(|block| stored("departure_requests.block", DataBlock::parse(&block)))
                .transpose()?,
            document_kind: self
                .document_kind
                .map(|kind| stored("contact_documents.kind", DocumentKind::parse(&kind)))
                .transpose()?,
            is_held: self.is_held,
            was_removed: self.was_removed,
            was_applied: self.was_applied,
            is_attached: self.is_attached,
            contested_before: self.contested_before,
            has_own_erasure_request: self.has_own_erasure_request,
        })
    }
}

#[derive(sqlx::FromRow)]
struct UntoldRow {
    id: Uuid,
    email_id: Uuid,
    user_id: Uuid,
    workspace_id: Uuid,
    member_id: Uuid,
    departure_id: Uuid,
    answer_until: Option<Date>,
    contested_before: bool,
}

impl From<UntoldRow> for UntoldRequest {
    fn from(row: UntoldRow) -> Self {
        Self {
            request_id: row.id,
            email_id: row.email_id,
            user_id: row.user_id,
            workspace_id: row.workspace_id,
            member_id: row.member_id,
            departure_id: row.departure_id,
            answer_until: row.answer_until,
            contested_before: row.contested_before,
        }
    }
}

#[async_trait]
impl DepartureRequestRepository for PostgresDepartureRequestRepository {
    async fn search(
        &self,
        actor: &Actor,
        number: &SearchedNumber,
        name: Option<&str>,
    ) -> Result<Vec<DepartedCustomer>, UseCaseError> {
        // By WhatsApp, every other record of the same broker that could be the person counts, also held,
        // removed or already asked to be erased: nobody is found when it is not clear who asks.
        // After the term only the whole document finds them: the name and the WhatsApp are gone.
        let (is_this, is_another) = (is_named("c"), is_named("same"));
        let is_found_later = is_found_after_the_term("$5", "$7");
        let hashes: Vec<Vec<u8>> = number
            .documents
            .iter()
            .map(|number| document_hash(&self.encryption, actor.workspace_id(), number))
            .collect();
        let mut tx = membership::begin(&self.pool, actor.into(), &[]).await?;
        let properties = self.properties.as_ref();
        let since = found_since(clock::business_date(clock::now()));
        let copied = copied_since(&mut tx, properties, Some(actor.workspace_id()), since).await?;
        let rows: Vec<(Uuid, Uuid, Uuid, OffsetDateTime)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT l.departure_id, l.contact_id, e.user_id, l.left_at FROM customers.contacts c \
             JOIN customers.departure_contacts l ON l.workspace_id = c.workspace_id AND l.contact_id = c.id \
             JOIN customers.departures e ON e.workspace_id = l.workspace_id AND e.id = l.departure_id \
             WHERE c.workspace_id = $1 AND l.left_at IS NOT NULL \
             AND ((l.document_hash = ANY ($6) AND {is_found_later}) OR (c.anonymized_at IS NULL AND (c.document = ANY ($2) OR (c.whatsapp = $3 AND {is_this} AND NOT EXISTS ( \
             SELECT FROM customers.contacts same WHERE same.workspace_id = c.workspace_id AND same.id <> c.id \
             AND same.owner_member_id = e.member_id AND same.whatsapp = $3 AND same.merged_into_id IS NULL \
             AND same.anonymized_at IS NULL AND {is_another}))))) \
             AND NOT {ASKED_TO_BE_ERASED} ORDER BY l.left_at DESC, l.contact_id"
        )))
        .bind(actor.workspace_id())
        .bind(&number.documents)
        .bind(&number.whatsapp)
        .bind(name)
        .bind(since)
        .bind(hashes)
        .bind(copied)
        .fetch_all(&mut *tx)
        .await?;
        let found: Vec<DepartedCustomer> = rows
            .into_iter()
            .map(
                |(departure_id, contact_id, user_id, left_at)| DepartedCustomer {
                    departure_id,
                    contact_id,
                    user_id,
                    left_at,
                },
            )
            .collect();
        let ids: Vec<Uuid> = found.iter().map(|one| one.contact_id).collect();
        outbox::publish(&mut tx, &departed_customers_searched(actor, &ids)?).await?;
        tx.commit().await?;
        Ok(found)
    }

    async fn record(
        &self,
        actor: &Actor,
        new: NewCustomerRequest,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        let departed = Departed {
            workspace_id: actor.workspace_id(),
            departure_id: new.departure_id,
            contact_id: new.contact_id,
        };
        let author = actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
        let mut tx = membership::begin(&self.pool, actor.into(), &[]).await?;
        hold(&mut tx, departed).await?;
        let properties = self.properties.as_ref();
        let since = found_since(clock::business_date(now));
        let copied = copied_since(&mut tx, properties, Some(departed.workspace_id), since).await?;
        // The same condition as the search: who asked to be erased is not here any more.
        let is_found_later = is_found_after_the_term("$4", "$5");
        let (current, is_erased): (String, bool) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT c.name, l.document_hash IS NOT NULL FROM customers.departure_contacts l \
             JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
             WHERE l.workspace_id = $1 AND l.departure_id = $2 AND l.contact_id = $3 \
             AND l.left_at IS NOT NULL AND (c.anonymized_at IS NULL OR {is_found_later}) AND NOT {ASKED_TO_BE_ERASED}"
        )))
        .bind(departed.workspace_id)
        .bind(departed.departure_id)
        .bind(departed.contact_id)
        .bind(since)
        .bind(copied)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("contact"))?;
        if new.kind == CustomerRequestKind::Erasure {
            confirm_items(&mut tx, self.properties.as_ref(), departed, &new.shown, now).await?;
        }
        let name = if is_erased {
            let outside = name_outside(&mut tx, &self.encryption, departed).await?;
            outside.map(|name| short_name(&name))
        } else {
            Some(name_for_the_broker(&mut tx, &self.encryption, departed, &current).await?)
        };
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, \
             customer_name, note, recorded_by_member_id, recorded_by_user_id, created_at, answer_until) \
             SELECT $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11 \
             WHERE NOT EXISTS (SELECT FROM customers.departure_requests same WHERE same.departure_id = $3 \
             AND same.contact_id = $4 AND same.answer IS NULL AND same.note = $7)",
        )
        .bind(id)
        .bind(departed.workspace_id)
        .bind(departed.departure_id)
        .bind(departed.contact_id)
        .bind(new.kind.as_str())
        .bind(
            name.as_deref()
                .map(|name| self.encryption.encrypt(&name_context(id), name))
                .transpose()?,
        )
        .bind(new.note)
        .bind(author)
        .bind(actor.user_id())
        .bind(now)
        .bind(clock::business_date(now) + Duration::days(DAYS_TO_ANSWER))
        .execute(&mut *tx)
        .await?;
        if name.is_none() {
            // Nobody has anything of them any more, so there is nothing to ask who left.
            close(&mut tx, id, CustomerRequestAnswer::Done, None, now).await?;
        }
        // A new id also when the same words were still open: the agency reads the audit, and the same
        // id twice would tell that the broker did not answer yet.
        let audit = customer_request_recorded(actor, departed.contact_id, id, new.kind)?;
        outbox::publish(&mut tx, &audit).await?;
        let storage_keys = match new.kind {
            CustomerRequestKind::Correction => Vec::new(),
            CustomerRequestKind::Erasure => {
                // Nobody looks for them again.
                sqlx::query(
                    "UPDATE customers.departure_contacts SET document_hash = NULL \
                     WHERE workspace_id = $1 AND departure_id = $2 AND contact_id = $3",
                )
                .bind(departed.workspace_id)
                .bind(departed.departure_id)
                .bind(departed.contact_id)
                .execute(&mut *tx)
                .await?;
                if is_erased {
                    // This one reaches the same, and the routine applies it.
                    let (workspace_id, contact_id) = (departed.workspace_id, departed.contact_id);
                    end_erasure_passed_on(&mut tx, workspace_id, contact_id, "done", now).await?;
                    sqlx::query(
                        "UPDATE customers.broker_requests SET refuse_reason = NULL \
                         WHERE workspace_id = $1 AND contact_id = $2 AND refuse_reason IS NOT NULL",
                    )
                    .bind(workspace_id)
                    .bind(contact_id)
                    .execute(&mut *tx)
                    .await?;
                }
                let recorded = (id, actor.user_id());
                match erase_copy(&mut tx, self.properties.as_ref(), departed, recorded, now).await?
                {
                    Taken::Erased(storage_keys) => storage_keys,
                    Taken::Kept | Taken::NotConfirmed => Vec::new(),
                }
            }
        };
        tx.commit().await?;
        Ok(storage_keys)
    }

    async fn list(
        &self,
        user_id: Uuid,
        departure_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<Vec<CustomerRequest>>, UseCaseError> {
        let is_theirs: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM customers.departures WHERE user_id = $1 AND id = $2)",
        )
        .bind(user_id)
        .bind(departure_id)
        .fetch_one(&self.pool)
        .await?;
        if !is_theirs {
            return Ok(None);
        }
        let today = clock::business_date(now);
        let mut conn = self.pool.acquire().await?;
        // One without words and without an answer was about somebody who was already erased.
        // What ended because the agency agreed to erase the customer would tell that it agreed.
        // The ones with a term first, so that no other pushes them out of the page.
        let last_day = last_day("r", "$3");
        let waits = waits_to_be_erased("r");
        let rows: Vec<RequestRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT r.id, r.workspace_id, r.departure_id, r.contact_id, r.block IS NULL AND r.document_id IS NULL \
             AND r.answer IN ('done', 'expired') AND {waits} AS is_kept, r.kind, r.customer_name, r.note, r.created_at, {last_day} AS answer_until, r.answer, r.answered_at, \
             r.contest_reason, p.arrived_at IS NOT NULL AS has_arrived, there.id AS arrived_contact_id, r.block, \
             (SELECT f.kind FROM customers.contact_documents f WHERE f.workspace_id = r.workspace_id AND f.id = r.document_id) AS document_kind, \
             l.contact_id IS NOT NULL AND l.left_at IS NULL AS is_held, \
             l.contact_id IS NULL AS was_removed, \
             (o.status = 'applied' AND o.departed_at IS NULL \
             AND (yes.agreed_at IS NULL OR o.closed_at < yes.agreed_at)) IS TRUE AS was_applied, \
             (o.attached_at IS NOT NULL AND o.departed_at IS NULL) AS is_attached, r.contested_before, \
             EXISTS (SELECT FROM customers.broker_requests b WHERE b.departure_id = r.departure_id \
             AND b.contact_id = r.contact_id AND b.kind = 'erasure') AS has_own_erasure_request FROM customers.departure_requests r \
             LEFT JOIN customers.erasure_requests o ON o.id = r.erasure_request_id \
             LEFT JOIN LATERAL (SELECT max(g.agreed_at) AS agreed_at FROM customers.erasure_requests g \
             WHERE g.workspace_id = r.workspace_id AND g.contact_id = r.contact_id AND g.status <> 'cancelled') yes ON true \
             LEFT JOIN customers.departure_contacts l ON l.departure_id = r.departure_id AND l.contact_id = r.contact_id \
             LEFT JOIN customers.departure_packages p ON p.departure_id = r.departure_id AND p.contact_id = r.contact_id \
             LEFT JOIN customers.arrivals a ON a.package_id = p.id \
             LEFT JOIN customers.contacts there ON there.id = a.contact_id AND there.deleted_at IS NULL \
             WHERE r.departure_id = $1 AND (r.answer IS NOT NULL OR (r.customer_name IS NOT NULL AND NOT r.waits_for_hold)) \
             AND (r.answer IS DISTINCT FROM 'expired' OR yes.agreed_at IS NULL OR r.answered_at < yes.agreed_at) \
             ORDER BY r.answer IS NOT NULL, \
             CASE WHEN r.kind = 'erasure' AND r.answer IS NULL AND p.arrived_at IS NULL THEN {last_day} END, \
             r.created_at DESC, r.id LIMIT $2"
        )))
        .bind(departure_id)
        .bind(MAX_REQUESTS)
        .bind(today)
        .fetch_all(&mut *conn)
        .await?;
        let mut requests = Vec::with_capacity(rows.len());
        for row in rows {
            let kept_until = match row.is_kept {
                Some(true) => {
                    let departed = Departed {
                        workspace_id: row.workspace_id,
                        departure_id: row.departure_id,
                        contact_id: row.contact_id,
                    };
                    kept_until(&mut conn, self.properties.as_ref(), departed, now).await?
                }
                _ => None,
            };
            requests.push(row.into_request(&self.encryption, kept_until)?);
        }
        Ok(Some(requests))
    }

    async fn kind_of(
        &self,
        user_id: Uuid,
        key: CustomerRequestKey,
    ) -> Result<Option<CustomerRequestKind>, UseCaseError> {
        let kind: Option<String> = sqlx::query_scalar(
            "SELECT r.kind FROM customers.departure_requests r JOIN customers.departures e ON e.id = r.departure_id \
             WHERE e.user_id = $1 AND e.id = $2 AND r.id = $3",
        )
        .bind(user_id)
        .bind(key.departure_id)
        .bind(key.request_id)
        .fetch_optional(&self.pool)
        .await?;
        kind.map(|kind| stored("departure_requests.kind", CustomerRequestKind::parse(&kind)))
            .transpose()
    }

    async fn answer(
        &self,
        user_id: Uuid,
        key: CustomerRequestKey,
        reply: CustomerRequestReply,
        now: OffsetDateTime,
    ) -> Result<Option<Date>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let (workspace_id, contact_id): (Uuid, Uuid) = sqlx::query_as(
            "SELECT r.workspace_id, r.contact_id FROM customers.departure_requests r \
             JOIN customers.departures e ON e.id = r.departure_id \
             WHERE e.user_id = $1 AND e.id = $2 AND r.id = $3",
        )
        .bind(user_id)
        .bind(key.departure_id)
        .bind(key.request_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("customer request"))?;
        let departed = Departed {
            workspace_id,
            departure_id: key.departure_id,
            contact_id,
        };
        let has_arrived = hold(&mut tx, departed).await?;
        let today = clock::business_date(now);
        let asked = lock_asked(&mut tx, key.request_id, today).await?;
        let is_erasure = asked.kind == CustomerRequestKind::Erasure.as_str();
        let target = target_of(asked.block.as_deref(), asked.document_id)?;
        if !asked.is_open {
            return Err(refused("Este pedido já foi respondido."));
        }
        let (answer, reason) = match &reply {
            CustomerRequestReply::Done { .. }
                if is_erasure
                    && has_arrived
                    && target == ErasureTarget::Contact
                    && !is_erased_there(&mut tx, departed).await? =>
            {
                return Err(refused(
                    "Este cliente já está na sua conta. Responda a ele e, se for o caso, anonimize no cadastro.",
                ));
            }
            // The page said that this erases, and who arrived is erased only in the record itself.
            CustomerRequestReply::Done { saw_arrival }
                if is_erasure && *saw_arrival != has_arrived =>
            {
                return Err(UseCaseError::Conflict("customer request".into()));
            }
            CustomerRequestReply::Done { .. } => (CustomerRequestAnswer::Done, None),
            CustomerRequestReply::Contested { .. } if !is_erasure => {
                return Err(UseCaseError::validation(
                    "answer",
                    "Um pedido para corrigir dados não é contestado.",
                ));
            }
            CustomerRequestReply::Contested { .. } if !has_arrived && today > asked.last_day => {
                return Err(refused("O prazo para contestar terminou."));
            }
            CustomerRequestReply::Contested { reason, .. } => {
                (CustomerRequestAnswer::Contested, Some(reason.as_str()))
            }
        };
        let mut kept_until = None;
        match (&reply, asked.erasure_request_id) {
            // Held: the routine of the agency erases it, or the end of the hold.
            (CustomerRequestReply::Done { .. }, _)
                if is_erasure && asked.is_gone && !has_arrived =>
            {
                let properties = self.properties.as_ref();
                kept_until =
                    erase_waiting(&mut tx, properties, departed, target, answer, now).await?;
            }
            (
                CustomerRequestReply::Contested {
                    reason,
                    saw_document,
                },
                Some(request_id),
            ) if !asked.is_gone => {
                let contest = (reason.as_str(), *saw_document);
                contest_held(&mut tx, user_id, departed, request_id, contest, now).await?;
            }
            _ => {}
        }
        close(&mut tx, key.request_id, answer, reason, now).await?;
        // No event about who is gone: the audit of the agency would tell that they waited, and the answer.
        tx.commit().await?;
        Ok(kept_until)
    }

    async fn untold(&self, today: Date) -> Result<Vec<UntoldRequest>, UseCaseError> {
        // Another day, or none after the customer arrives, is another text, which needs another id.
        let rows: Vec<UntoldRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT md5(concat_ws(' ', u.id, u.answer_until, u.is_held))::uuid AS email_id, u.* FROM ( \
             SELECT r.id, r.created_at, e.user_id, e.workspace_id, e.member_id, e.id AS departure_id, \
             CASE WHEN r.kind = 'erasure' AND p.arrived_at IS NULL THEN {} END AS answer_until, \
             r.contested_before, CASE WHEN NOT {IS_GONE} THEN 'held' END AS is_held \
             FROM customers.departure_requests r JOIN customers.departures e ON e.id = r.departure_id \
             LEFT JOIN customers.departure_packages p ON p.departure_id = r.departure_id AND p.contact_id = r.contact_id \
             WHERE r.told_at IS NULL AND r.answer IS NULL AND r.customer_name IS NOT NULL AND NOT r.waits_for_hold) u \
             WHERE u.answer_until IS NULL OR u.answer_until >= $1 ORDER BY u.created_at, u.id",
            last_day("r", "$1")
        )))
        .bind(today)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn is_someone_unreached(&self, since: OffsetDateTime) -> Result<bool, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM customers.departure_requests WHERE told_at IS NULL \
             AND created_at <= $1 AND answer IS NULL AND customer_name IS NOT NULL AND NOT waits_for_hold)",
        )
        .bind(since)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn claim(&self, request_id: Uuid, now: OffsetDateTime) -> Result<bool, UseCaseError> {
        let claimed = sqlx::query(
            "UPDATE customers.departure_requests SET tell_attempts = tell_attempts + 1, next_tell_at = $2 + \
             least(interval '5 minutes' * power(2, least(tell_attempts, 6)), interval '4 hours') \
             WHERE id = $1 AND told_at IS NULL AND (next_tell_at IS NULL OR next_tell_at <= $2) \
             AND NOT (kind = 'correction' AND EXISTS (SELECT FROM customers.departure_requests told \
             WHERE told.departure_id = departure_requests.departure_id \
             AND told.contact_id = departure_requests.contact_id AND told.kind = 'correction' \
             AND told.told_at > $2 - interval '1 day'))",
        )
        .bind(request_id)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(claimed.rows_affected() > 0)
    }

    async fn told(&self, request_id: Uuid, now: OffsetDateTime) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE customers.departure_requests r SET told_at = $2 FROM customers.departure_requests one \
             WHERE one.id = $1 AND (r.id = one.id OR (one.kind = 'correction' AND r.kind = one.kind \
             AND r.departure_id = one.departure_id AND r.contact_id = one.contact_id \
             AND r.told_at IS NULL AND r.created_at <= $2))",
        )
        .bind(request_id)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn due(&self, today: Date) -> Result<Vec<DueRequest>, UseCaseError> {
        let rows: Vec<(Uuid, Uuid, Uuid, Uuid)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT r.id, r.workspace_id, r.departure_id, r.contact_id FROM customers.departure_requests r \
             LEFT JOIN customers.departure_packages p ON p.departure_id = r.departure_id AND p.contact_id = r.contact_id \
             WHERE r.kind = 'erasure' AND (r.answer IS NULL OR r.copy_erased_at IS NULL) \
             AND ((r.copy_erased_at IS NULL AND r.erasure_request_id IS NULL) OR (r.answer IS NULL \
             AND NOT r.waits_for_hold AND {} < $1 AND p.arrived_at IS NULL AND {IS_GONE})) \
             ORDER BY r.answer_until, r.id",
            last_day("r", "$1")
        )))
        .bind(today)
        .fetch_all(&self.pool)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(
                |(request_id, workspace_id, departure_id, contact_id)| DueRequest {
                    request_id,
                    departed: Departed {
                        workspace_id,
                        departure_id,
                        contact_id,
                    },
                },
            )
            .collect())
    }

    async fn settle(
        &self,
        due: DueRequest,
        people: &AccountPeople,
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let has_arrived = hold(&mut tx, due.departed).await?;
        let today = clock::business_date(now);
        let asked = lock_asked(&mut tx, due.request_id, today).await?;
        if asked.is_open && asked.is_gone && !has_arrived && today > asked.last_day {
            let target = target_of(asked.block.as_deref(), asked.document_id)?;
            let answer = CustomerRequestAnswer::Expired;
            let properties = self.properties.as_ref();
            erase_waiting(&mut tx, properties, due.departed, target, answer, now).await?;
            close(&mut tx, due.request_id, answer, None, now).await?;
        }
        let storage_keys = if asked.has_copy {
            let recorded = (due.request_id, asked.recorded_by_user_id);
            match erase_copy(
                &mut tx,
                self.properties.as_ref(),
                due.departed,
                recorded,
                now,
            )
            .await?
            {
                Taken::Erased(storage_keys) => storage_keys,
                Taken::Kept => Vec::new(),
                Taken::NotConfirmed => {
                    let asked_by = asked.recorded_by_member_id;
                    ask_to_confirm_again(&mut tx, due.departed, asked_by, people, now).await?;
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };
        tx.commit().await?;
        Ok(storage_keys)
    }

    async fn kept(&self) -> Result<Vec<(Departed, CustomerRequestAnswer)>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        list_waiting_to_be_erased(&mut conn).await
    }

    async fn erase_kept(
        &self,
        departed: Departed,
        answer: CustomerRequestAnswer,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        if !hold(&mut tx, departed).await? {
            erase_what_waits(&mut tx, self.properties.as_ref(), departed, answer, now).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn forget_documents(&self, today: Date) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let since = found_since(today);
        let copied = copied_since(&mut conn, self.properties.as_ref(), None, since).await?;
        sqlx::query(
            "UPDATE customers.departure_contacts SET document_hash = NULL WHERE document_hash IS NOT NULL \
             AND (left_at AT TIME ZONE 'America/Sao_Paulo')::date < $1 AND contact_id <> ALL ($2)",
        )
        .bind(since)
        .bind(copied)
        .execute(&mut *conn)
        .await?;
        Ok(())
    }
}
