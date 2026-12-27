#[cfg(test)]
mod tests;

use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Encryption, PageRequest, UseCaseError, clock, outbox};
use sqlx::{Acquire, PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::confirmed_erasures;
use super::contacts::{self, STILL_STORED, Strength};
use super::departure_package::request::{
    forget_that_it_was_told, hold, is_waiting_for_a_copy, waits_for_a_property,
};
use super::departure_requests::{
    OpenRequest, ask_who_left, end_with_the_request, last_day, reply_to,
};
use super::erasure::{
    Cause, Closings, Reach, deals_of, erase, erase_block, erase_file, last_closing, lock_deals,
    rented,
};
use super::erasure_closings::{self, last_confirmed};
use super::membership;
use super::owned_properties::OwnedProperties;
use super::owner_notices::tell_member;
use super::ownership_requests::{Cancelled, cancel_open};
use super::scope::sees_contact;
use super::stored;
use crate::application::ports::{AccountPeople, ErasureEmail, OwnerNoticeEmail};
use crate::application::repositories::traits::{
    ConfirmedItemsAudit, CustomerRequestAnswer, Departed, DueErasure, Erased, ErasureAnswer,
    ErasureChange, ErasureRequestAudit, ErasureRequestFilter, ErasureRequestRepository,
    ExportedErasureRequest, ItemsToErase, KeptBy, KeptFrom, ListedClosing, ListedErasure,
    NewErasureRequest, OpenErasure, SettledAudit, SettledErasure, ShownToErase,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    AgencyMember, DataBlock, ErasureStatus, ErasureStep, ErasureTarget, ErasureTerms,
    OwnerNoticeKind, answered_after_leaving_until, reminds_questions_told_until,
};
use crate::enterprise::value_objects::{DocumentKind, retention};

const NOT_NEEDED: &str = "Este apagamento não precisa de pedido. Faça direto na ficha ou, se o cliente foi removido, em Clientes removidos.";
const BROKER_LEFT: &str =
    "Quem trouxe este cliente saiu da imobiliária. Ainda não dá para abrir este pedido.";
const ANOTHER_IS_OPEN: &str =
    "Já existe um pedido aberto sobre este cliente. Espere o prazo dele terminar.";
const ALREADY_OPEN: &str = "Já existe um pedido aberto para apagar isto.";
const NEEDS_THE_DOCUMENT: &str =
    "O pedido anterior foi contestado. Anexe o pedido escrito da pessoa para pedir de novo.";
const NO_LONGER_OPEN: &str = "Este pedido não vale mais.";
const NOTHING_TO_CONFIRM: &str = "Nenhum pedido aberto espera esta conferência.";
const TOO_LATE_TO_CONTEST: &str = "O prazo para contestar terminou.";
const ALREADY_CONTESTED: &str = "Você já contestou este pedido.";
const ALREADY_ATTACHED: &str = "Este pedido já tem o documento.";
const LEFT_WITH_THE_BROKER: &str = "O cliente saiu com o corretor. A cópia da imobiliária será apagada assim que for possível, e este pedido não muda mais.";
const TOO_LATE_TO_ATTACH: &str = "O prazo para anexar o documento terminou.";

pub(super) fn refuse<T>(message: &str) -> Result<T, UseCaseError> {
    Err(UseCaseError::Refused(message.into()))
}

pub struct PostgresErasureRequestRepository {
    pool: PgPool,
    encryption: Encryption,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresErasureRequestRepository {
    pub fn new(pool: PgPool, encryption: Encryption, properties: Arc<dyn OwnedProperties>) -> Self {
        Self {
            pool,
            encryption,
            properties,
        }
    }
}

#[derive(sqlx::FromRow)]
pub(super) struct RequestRow {
    pub(super) contact_id: Uuid,
    target: String,
    block: Option<String>,
    document_id: Option<Uuid>,
    broker_member_id: Uuid,
    requested_by_member_id: Uuid,
    status: String,
    contest_until: Date,
    attach_until: Option<Date>,
    is_attached: bool,
    requested_by_user_id: Uuid,
    is_told: bool,
    created_at: OffsetDateTime,
    question_told_on: Option<Date>,
    items_told_on: Option<Date>,
    pub(super) is_refused: bool,
    /// The customer left with the broker: only the copy of the agency is erased, and nothing is waited for.
    pub(super) has_departed: bool,
    /// By an owner or admin, to what who left recorded: no term is left.
    is_agreed: bool,
}

pub(super) fn target(
    kind: &str,
    block: Option<&str>,
    document_id: Option<Uuid>,
) -> Result<ErasureTarget, UseCaseError> {
    let target = match kind {
        "contact" => Some(ErasureTarget::Contact),
        "block" => block.and_then(DataBlock::parse).map(ErasureTarget::Block),
        _ => document_id.map(ErasureTarget::File),
    };
    stored("erasure_requests.target", target)
}

type ExportRow = (
    String,
    Option<String>,
    Option<Uuid>,
    String,
    Option<String>,
    Option<String>,
    OffsetDateTime,
);

pub async fn list_of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<ExportedErasureRequest>, UseCaseError> {
    let rows: Vec<ExportRow> = sqlx::query_as(
        "SELECT target, block, document_id, status, reason, contest_reason, created_at \
         FROM customers.erasure_requests WHERE workspace_id = $1 AND contact_id = $2 \
         ORDER BY created_at, id",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(
            |(kind, block, document_id, status, reason, contest_reason, created_at)| {
                Ok(ExportedErasureRequest {
                    target: target(&kind, block.as_deref(), document_id)?,
                    status: stored("erasure_requests.status", ErasureStatus::parse(&status))?,
                    reason,
                    contest_reason,
                    created_at,
                })
            },
        )
        .collect()
}

impl RequestRow {
    pub(super) fn target(&self) -> Result<ErasureTarget, UseCaseError> {
        target(&self.target, self.block.as_deref(), self.document_id)
    }

    pub(super) fn terms(&self) -> ErasureTerms {
        ErasureTerms {
            contest_until: self.contest_until,
            attach_until: self.attach_until,
            is_attached: self.is_attached,
        }
    }
}

async fn lock_request(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<RequestRow, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT contact_id, target, block, document_id, broker_member_id, requested_by_member_id, \
         status, contest_until, attach_until, attachment_key IS NOT NULL AS is_attached, \
         requested_by_user_id, term_told_at IS NOT NULL AS is_told, \
         created_at, question_told_on, items_told_on, closing_refused_at IS NOT NULL AS is_refused, \
         departed_at IS NOT NULL AS has_departed, agreed_at IS NOT NULL AS is_agreed \
         FROM customers.erasure_requests WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(id)
    .fetch_one(conn)
    .await?)
}

#[derive(sqlx::FromRow)]
struct ListedRow {
    id: Uuid,
    #[sqlx(flatten)]
    request: ShownRow,
    contact_name: String,
    is_contact_removed: bool,
    document_kind: Option<String>,
    sees: bool,
    is_only_agency_copy: bool,
    /// Who left answers until this day.
    reply_until: Option<Date>,
}

#[derive(sqlx::FromRow)]
struct ShownRow {
    contact_id: Uuid,
    target: String,
    block: Option<String>,
    document_id: Option<Uuid>,
    status: String,
    broker_member_id: Uuid,
    requested_by_member_id: Uuid,
    reason: Option<String>,
    created_at: OffsetDateTime,
    contest_until: Date,
    contested_at: Option<OffsetDateTime>,
    contest_reason: Option<String>,
    attach_until: Option<Date>,
    attached_at: Option<OffsetDateTime>,
    attached_by_member_id: Option<Uuid>,
    retained_until: Option<Date>,
    question_since: Option<OffsetDateTime>,
    items_since: Option<OffsetDateTime>,
    closing_refused_at: Option<OffsetDateTime>,
    closing_refused_by_member_id: Option<Uuid>,
    closed_at: Option<OffsetDateTime>,
    cancelled_by_member_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct ClosingRow {
    request_id: Uuid,
    closing_id: Uuid,
    deal_id: Uuid,
    property_title: Option<String>,
    closed_on: Date,
    closed_by_member_id: Uuid,
    recorded_at: OffsetDateTime,
    is_confirmed: bool,
}

impl From<ClosingRow> for ListedClosing {
    fn from(row: ClosingRow) -> Self {
        Self {
            closing_id: row.closing_id,
            deal_id: row.deal_id,
            property_title: row.property_title,
            closed_on: row.closed_on,
            closed_by: row.closed_by_member_id,
            recorded_at: row.recorded_at,
            is_confirmed: row.is_confirmed,
        }
    }
}

type ChangeRow = (Uuid, Uuid, String, Option<String>, Option<Uuid>);

pub async fn changes_of(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<Vec<ErasureChange>, UseCaseError> {
    let rows: Vec<ChangeRow> = sqlx::query_as(
        "SELECT id, contact_id, target, block, document_id FROM customers.erasure_requests \
         WHERE id = ANY ($1) ORDER BY id",
    )
    .bind(ids)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|(request_id, contact_id, kind, block, document_id)| {
            Ok(ErasureChange {
                request_id,
                contact_id,
                target: target(&kind, block.as_deref(), document_id)?,
            })
        })
        .collect()
}

impl TryFrom<ListedRow> for ListedErasure {
    type Error = UseCaseError;

    fn try_from(row: ListedRow) -> Result<Self, UseCaseError> {
        let (shown, sees) = (row.request, row.sees);
        Ok(Self {
            id: row.id,
            contact_id: shown.contact_id,
            contact_name: sees.then_some(row.contact_name),
            is_contact_removed: row.is_contact_removed,
            is_only_agency_copy: row.is_only_agency_copy,
            waits_for_property_copy: false,
            target: target(&shown.target, shown.block.as_deref(), shown.document_id)?,
            status: stored(
                "erasure_requests.status",
                ErasureStatus::parse(&shown.status),
            )?,
            broker_member_id: shown.broker_member_id,
            requested_by: shown.requested_by_member_id,
            reason: shown.reason.filter(|_| sees),
            created_at: shown.created_at,
            terms: ErasureTerms {
                contest_until: row.reply_until.unwrap_or(shown.contest_until),
                attach_until: shown.attach_until,
                is_attached: shown.attached_at.is_some(),
            },
            contested_at: shown.contested_at,
            contest_reason: shown.contest_reason.filter(|_| sees),
            attached_at: shown.attached_at,
            attached_by: shown.attached_by_member_id,
            retained_until: shown.retained_until,
            kept_by: None,
            question_since: shown.question_since,
            items_since: shown.items_since,
            kept_anyway_until: None,
            refused_at: shown.closing_refused_at,
            refused_by: shown.closing_refused_by_member_id,
            closings: Vec::new(),
            closed_at: shown.closed_at,
            closed_by: shown.cancelled_by_member_id.filter(|_| sees),
            document_kind: row
                .document_kind
                .filter(|_| sees)
                .map(|kind| stored("contact_documents.kind", DocumentKind::parse(&kind)))
                .transpose()?,
        })
    }
}

/// Only what the broker recorded needs a request: the rest is erased at once.
async fn is_of_broker(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    broker: Uuid,
    target: ErasureTarget,
) -> Result<bool, UseCaseError> {
    let (sql, block, document_id) = match target {
        ErasureTarget::Contact => return Ok(true),
        ErasureTarget::Block(block) => (
            "SELECT $5::uuid IS NULL AND EXISTS (SELECT FROM customers.contact_data_facts \
             WHERE workspace_id = $1 AND contact_id = $2 AND member_id = $3 AND block = $4)",
            Some(block.as_str()),
            None,
        ),
        ErasureTarget::File(id) => (
            "SELECT $4::text IS NULL AND EXISTS (SELECT FROM customers.contact_documents f \
             WHERE f.workspace_id = $1 AND f.id = $5 AND f.sender_member_id = $3 AND f.deleted_at IS NULL \
             AND (f.contact_id = $2 OR (f.contact_id IS NULL AND EXISTS ( \
                 SELECT FROM customers.deal_parties p WHERE p.workspace_id = f.workspace_id \
                 AND p.deal_id = f.deal_id AND p.contact_id = $2))))",
            None,
            Some(id),
        ),
    };
    Ok(sqlx::query_scalar(sql)
        .bind(workspace_id)
        .bind(contact_id)
        .bind(broker)
        .bind(block)
        .bind(document_id)
        .fetch_one(conn)
        .await?)
}

/// The caller tells the broker in the same transaction: the 5 days are already running.
async fn reserve_email(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    broker: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.erasure_request_emails (id, workspace_id, contact_id, member_id, day, \
         next_attempt_at) VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (workspace_id, contact_id, day) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(contact_id)
    .bind(broker)
    .bind(clock::business_date(now))
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

pub(super) async fn lock_to_answer(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    who: AgencyMember,
    is_contest: bool,
) -> Result<RequestRow, UseCaseError> {
    let not_found = || UseCaseError::NotFound("erasure_request");
    // The contact first, as every other write does. It may be gone already.
    sqlx::query_scalar::<_, Uuid>(
        "SELECT c.id FROM customers.contacts c JOIN customers.erasure_requests r \
         ON r.workspace_id = c.workspace_id AND r.contact_id = c.id \
         WHERE r.workspace_id = $1 AND r.id = $2 FOR UPDATE OF c",
    )
    .bind(workspace_id)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(not_found)?;
    let row = lock_request(conn, workspace_id, id).await?;
    let is_broker = who.id == row.broker_member_id;
    if !is_broker && !who.is_manager {
        return Err(not_found());
    }
    if is_broker != is_contest {
        return Err(UseCaseError::Forbidden);
    }
    let status = ErasureStatus::parse(&row.status);
    if stored("erasure_requests.status", status)? != ErasureStatus::Open {
        return refuse(NO_LONGER_OPEN);
    }
    Ok(row)
}

/// Whether a closed deal keeps the data is still answered after this.
fn refuse_departed(row: &RequestRow) -> Result<(), UseCaseError> {
    if row.has_departed {
        return refuse(LEFT_WITH_THE_BROKER);
    }
    Ok(())
}

/// What the broker takes was checked: before that, the copy of the agency is all there is.
async fn is_packaged(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    broker: Uuid,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departure_packages p JOIN customers.departures e \
         ON e.workspace_id = p.workspace_id AND e.id = p.departure_id \
         WHERE p.workspace_id = $1 AND p.contact_id = $2 AND e.member_id = $3)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .bind(broker)
    .fetch_one(conn)
    .await?)
}

async fn require_contact(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<(), UseCaseError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.contacts WHERE workspace_id = $1 AND id = $2)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_one(conn)
    .await?;
    exists
        .then_some(())
        .ok_or(UseCaseError::NotFound("contact"))
}

fn refuse_attachment(terms: ErasureTerms, now: OffsetDateTime) -> Result<(), UseCaseError> {
    if terms.is_attached {
        return refuse(ALREADY_ATTACHED);
    }
    if !terms.can_attach(now) {
        return refuse(TOO_LATE_TO_ATTACH);
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Asked<'a> {
    contact_id: Uuid,
    target: ErasureTarget,
    has_file: bool,
    shown: &'a ShownToErase,
}

enum MayOpen {
    /// `held_by`: the departure of the broker, while the customer is still held here.
    Yes {
        broker: Uuid,
        held_by: Option<Uuid>,
        /// What leaves of the properties, all of it seen. None for one item.
        items: Option<ShownToErase>,
    },
    Retained(KeptFrom),
}

fn columns_of(target: ErasureTarget) -> (Option<&'static str>, Option<Uuid>) {
    match target {
        ErasureTarget::Contact => (None, None),
        ErasureTarget::Block(block) => (Some(block.as_str()), None),
        ErasureTarget::File(id) => (None, Some(id)),
    }
}

enum Kept {
    No,
    /// A rental in force has no day yet.
    WhileRented,
    Until(Date),
}

/// Whether a closed deal or a rental keeps the data from this request, without what it still asks about.
async fn kept_until(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    contact_id: Uuid,
    deal_ids: &[Uuid],
    (request_id, asked_at): (Uuid, OffsetDateTime),
    now: OffsetDateTime,
) -> Result<Kept, UseCaseError> {
    let rented = rented(conn, properties, workspace_id, contact_id, now).await?;
    if rented.refusal.is_some() {
        return Ok(Kept::WhileRented);
    }
    let which = Closings::Before {
        request_id,
        asked_at,
    };
    let before = last_closing(conn, workspace_id, contact_id, deal_ids, which).await?;
    let closed_on = before
        .max(last_confirmed(conn, request_id).await?)
        .max(rented.ended_on);
    let from = closed_on.map(retention::may_erase_from);
    Ok(from
        .filter(|from| clock::business_date(now) < *from)
        .map_or(Kept::No, Kept::Until))
}

/// Whether a closed deal or a rental keeps the data of a request that is due. Then the date is written
/// down, and who follows the request is told of each new one.
pub(super) async fn retain(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    (workspace_id, id): (Uuid, Uuid),
    row: &RequestRow,
    deal_ids: &[Uuid],
    people: &AccountPeople,
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    let (contact_id, request) = (row.contact_id, (id, row.created_at));
    properties.lock(conn, workspace_id, contact_id).await?;
    let kept = kept_until(
        conn,
        properties,
        workspace_id,
        contact_id,
        deal_ids,
        request,
        now,
    );
    let from = match kept.await? {
        Kept::No => return Ok(false),
        Kept::WhileRented => None,
        Kept::Until(from) => Some(from),
    };
    let changed = sqlx::query(
        "UPDATE customers.erasure_requests SET retained_until = $3, items_since = NULL, \
         items_told_on = NULL WHERE workspace_id = $1 AND id = $2 \
         AND (retained_until IS DISTINCT FROM $3 OR items_since IS NOT NULL)",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(from)
    .execute(&mut *conn)
    .await?;
    if changed.rows_affected() == 0 || from.is_none() {
        return Ok(true);
    }
    let about = (OwnerNoticeKind::ErasureRetained, None);
    for member_id in people.who_follows(row.broker_member_id, row.requested_by_member_id) {
        tell_member(conn, workspace_id, contact_id, member_id, about, now).await?;
    }
    Ok(true)
}

/// Told again from time to time, and never to who brought the customer.
async fn ask_to_confirm_again(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    row: &RequestRow,
    people: &AccountPeople,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE customers.erasure_requests SET items_since = coalesce(items_since, $3), \
         items_told_on = $4 WHERE workspace_id = $1 AND id = $2",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(now)
    .bind(clock::business_date(now))
    .execute(&mut *conn)
    .await?;
    let about = (OwnerNoticeKind::ErasureItems, None);
    for member_id in people.who_answers(row.broker_member_id, row.requested_by_member_id) {
        tell_member(conn, workspace_id, row.contact_id, member_id, about, now).await?;
    }
    Ok(())
}

/// Holds the contact, so two requests for the same thing wait for each other here.
async fn may_open(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    who: AgencyMember,
    asked: Asked<'_>,
    now: OffsetDateTime,
) -> Result<MayOpen, UseCaseError> {
    let Asked {
        contact_id,
        target,
        has_file,
        shown,
    } = asked;
    let owner: Option<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT owner_member_id FROM customers.contacts WHERE workspace_id = $1 AND id = $2 \
         AND {STILL_STORED} AND transferred_at IS NULL FOR UPDATE"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(UseCaseError::NotFound("contact"))?;
    let Some(broker) = owner.filter(|owner| *owner != who.id) else {
        return refuse(NOT_NEEDED);
    };
    if !is_of_broker(conn, workspace_id, contact_id, broker, target).await? {
        return refuse(NOT_NEEDED);
    }
    // Held here, they are still asked: who left answers on the page of the departure.
    let held_by: Option<Uuid> = sqlx::query_scalar(
        "SELECT e.id FROM customers.departures e JOIN customers.departure_contacts l \
         ON l.workspace_id = e.workspace_id AND l.departure_id = e.id \
         WHERE e.workspace_id = $1 AND e.member_id = $2 AND l.contact_id = $3 AND l.left_at IS NULL",
    )
    .bind(workspace_id)
    .bind(broker)
    .bind(contact_id)
    .fetch_optional(&mut *conn)
    .await?;
    let has_left: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.departures WHERE workspace_id = $1 AND member_id = $2)",
    )
    .bind(workspace_id)
    .bind(broker)
    .fetch_one(&mut *conn)
    .await?;
    if has_left && held_by.is_none() {
        let is_direct = matches!(target, ErasureTarget::Contact)
            && contacts::is_left_behind(conn, workspace_id, contact_id).await?;
        if is_direct {
            return refuse(NOT_NEEDED);
        }
        let waits_for_another: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM customers.contacts c JOIN customers.erasure_requests r \
             ON r.workspace_id = c.workspace_id AND r.contact_id = c.id AND r.status = 'open' \
             WHERE c.workspace_id = $1 AND c.id = $2 AND c.deleted_at IS NOT NULL)",
        )
        .bind(workspace_id)
        .bind(contact_id)
        .fetch_one(conn)
        .await?;
        return refuse(if waits_for_another {
            ANOTHER_IS_OPEN
        } else {
            BROKER_LEFT
        });
    }
    let deal_ids = lock_deals(conn, workspace_id, contact_id).await?;
    properties.lock(conn, workspace_id, contact_id).await?;
    let rented = rented(conn, properties, workspace_id, contact_id, now).await?;
    if let Some(refusal) = rented.refusal {
        return Err(UseCaseError::Refused(refusal));
    }
    let of_deals = last_closing(
        conn,
        workspace_id,
        contact_id,
        &deal_ids,
        Closings::BeforeANewRequest,
    )
    .await?;
    if let Some(closed_on) = of_deals.max(rented.ended_on)
        && clock::business_date(now) < retention::may_erase_from(closed_on)
    {
        return Ok(MayOpen::Retained(KeptFrom {
            closed_on,
            of_rental: of_deals != Some(closed_on),
        }));
    }
    let was_contested: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.erasure_requests \
         WHERE workspace_id = $1 AND contact_id = $2 AND contested_at IS NOT NULL \
         AND status IN ('fallen', 'cancelled'))",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_one(&mut *conn)
    .await?;
    if was_contested && !has_file {
        return refuse(NEEDS_THE_DOCUMENT);
    }
    let (block, document_id) = columns_of(target);
    let is_open: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.erasure_requests \
         WHERE workspace_id = $1 AND contact_id = $2 AND status = 'open' AND target = $3 \
         AND block IS NOT DISTINCT FROM $4 AND document_id IS NOT DISTINCT FROM $5)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .bind(target.as_str())
    .bind(block)
    .bind(document_id)
    .fetch_one(&mut *conn)
    .await?;
    if is_open {
        return refuse(ALREADY_OPEN);
    }
    let items = match target {
        ErasureTarget::Contact => {
            let now = clock::business_date(now);
            Some(seen_items(conn, properties, workspace_id, contact_id, shown, now).await?)
        }
        ErasureTarget::Block(_) | ErasureTarget::File(_) => None,
    };
    Ok(MayOpen::Yes {
        broker,
        held_by,
        items,
    })
}

/// A request about who left, or the yes to one, that waits to erase the copy of the agency.
async fn waits_for_the_copy(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Option<(Uuid, Departed)>, UseCaseError> {
    let row: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, departure_id FROM customers.departure_requests WHERE workspace_id = $1 \
         AND contact_id = $2 AND kind = 'erasure' AND block IS NULL AND document_id IS NULL \
         AND copy_erased_at IS NULL AND erasure_request_id IS NULL \
         UNION ALL SELECT id, departure_id FROM customers.broker_requests WHERE workspace_id = $1 \
         AND contact_id = $2 AND waits_for_copy LIMIT 1",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|(id, departure_id)| {
        let departed = Departed {
            workspace_id,
            departure_id,
            contact_id,
        };
        (id, departed)
    }))
}

/// What leaves of the properties now. The caller holds them. 409 when who asks did not see all of it.
pub(super) async fn seen_items(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    contact_id: Uuid,
    shown: &ShownToErase,
    today: Date,
) -> Result<ShownToErase, UseCaseError> {
    let items =
        confirmed_erasures::items_to_erase(conn, properties, workspace_id, contact_id, today)
            .await?
            .ids();
    shown.require(
        &items.property_ids,
        &items.authorization_ids,
        &items.rental_file_ids,
    )?;
    Ok(items)
}

pub(super) fn member_of(scope: Scope) -> Result<AgencyMember, UseCaseError> {
    scope.agency_member().ok_or(UseCaseError::Forbidden)
}

fn manager_of(scope: Scope) -> Result<AgencyMember, UseCaseError> {
    let who = member_of(scope)?;
    who.is_manager.then_some(who).ok_or(UseCaseError::Forbidden)
}

#[async_trait]
impl ErasureRequestRepository for PostgresErasureRequestRepository {
    async fn open(
        &self,
        scope: Scope,
        request: NewErasureRequest<'_>,
        now: OffsetDateTime,
        audit: ErasureRequestAudit<'_>,
    ) -> Result<OpenErasure, UseCaseError> {
        let who = manager_of(scope)?;
        let NewErasureRequest {
            author_id,
            contact_id,
            target,
            reason,
            attachment,
            shown,
            people,
        } = request;
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let asked = Asked {
            contact_id,
            target,
            has_file: attachment.is_some(),
            shown,
        };
        let (broker, held_by, items) = match may_open(
            &mut tx,
            self.properties.as_ref(),
            workspace_id,
            who,
            asked,
            now,
        )
        .await?
        {
            MayOpen::Yes {
                broker,
                held_by,
                items,
            } => (broker, held_by, items),
            MayOpen::Retained(from) => return Ok(OpenErasure::Retained(from)),
        };
        let id = Uuid::now_v7();
        let mut terms = ErasureTerms::starting(now, attachment.is_some());
        if held_by.is_some() {
            terms.contest_until = answered_after_leaving_until(clock::business_date(now));
        }
        let (block, document_id) = columns_of(target);
        let attached = attachment.as_ref();
        sqlx::query(
            "INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, block, \
             document_id, broker_member_id, requested_by_member_id, reason, created_at, contest_until, \
             attachment_key, attachment_sha256, attached_at, attached_by_member_id, requested_by_user_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
        )
        .bind(id)
        .bind(workspace_id)
        .bind(contact_id)
        .bind(target.as_str())
        .bind(block)
        .bind(document_id)
        .bind(broker)
        .bind(who.id)
        .bind(reason)
        .bind(now)
        .bind(terms.contest_until)
        .bind(attached.map(|file| &file.storage_key))
        .bind(attached.map(|file| file.sha256.as_slice()))
        .bind(attached.map(|_| now))
        .bind(attached.map(|_| who.id))
        .bind(author_id)
        .execute(&mut *tx)
        .await?;
        if let Some(items) = items {
            confirmed_erasures::replace(&mut tx, workspace_id, contact_id, &items).await?;
        }
        if let Some(departure_id) = held_by {
            let departed = Departed {
                workspace_id,
                departure_id,
                contact_id,
            };
            let request = OpenRequest {
                erasure_request_id: id,
                answer_until: terms.contest_until,
                waits_for_hold: false,
            };
            ask_who_left(&mut tx, &self.encryption, departed, request, now).await?;
        } else {
            let about = (OwnerNoticeKind::ErasureRequested, Some(who.id));
            tell_member(&mut tx, workspace_id, contact_id, broker, about, now).await?;
            reserve_email(&mut tx, workspace_id, contact_id, broker, now).await?;
        }
        erasure_closings::carry(&mut tx, workspace_id, (id, contact_id), people, now).await?;
        let change = ErasureChange {
            request_id: id,
            contact_id,
            target,
        };
        outbox::publish(&mut tx, &audit(change)?).await?;
        tx.commit().await?;
        Ok(OpenErasure::Opened(id))
    }

    async fn check_opening(
        &self,
        scope: Scope,
        contact_id: Uuid,
        target: ErasureTarget,
        shown: &ShownToErase,
        now: OffsetDateTime,
    ) -> Result<Option<KeptFrom>, UseCaseError> {
        let who = manager_of(scope)?;
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let asked = Asked {
            contact_id,
            target,
            has_file: true,
            shown,
        };
        let properties = self.properties.as_ref();
        let may = may_open(&mut tx, properties, scope.workspace_id(), who, asked, now).await?;
        Ok(match may {
            MayOpen::Yes { .. } => None,
            MayOpen::Retained(from) => Some(from),
        })
    }

    async fn items_to_erase(
        &self,
        scope: Scope,
        contact_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ItemsToErase, UseCaseError> {
        manager_of(scope)?;
        let workspace_id = scope.workspace_id();
        let mut conn = self.pool.acquire().await?;
        require_contact(&mut conn, workspace_id, contact_id).await?;
        let (properties, today) = (self.properties.as_ref(), clock::business_date(now));
        confirmed_erasures::items_to_erase(&mut conn, properties, workspace_id, contact_id, today)
            .await
    }

    async fn confirm_items(
        &self,
        scope: Scope,
        contact_id: Uuid,
        shown: &ShownToErase,
        now: OffsetDateTime,
        audit: ConfirmedItemsAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let who = manager_of(scope)?;
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        require_contact(&mut tx, workspace_id, contact_id).await?;
        let open: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM customers.erasure_requests WHERE workspace_id = $1 \
             AND contact_id = $2 AND target = 'contact' AND status = 'open'",
        )
        .bind(workspace_id)
        .bind(contact_id)
        .fetch_optional(&mut *tx)
        .await?;
        let id = if let Some(id) = open {
            lock_to_answer(&mut tx, workspace_id, id, who, false).await?;
            id
        } else {
            if let Some((_, departed)) =
                waits_for_the_copy(&mut tx, workspace_id, contact_id).await?
            {
                hold(&mut tx, departed).await?;
            }
            // Again with the customer locked: the routine may have just erased the copy.
            let waits = waits_for_the_copy(&mut tx, workspace_id, contact_id).await?;
            let Some((id, _)) = waits else {
                return refuse(NOTHING_TO_CONFIRM);
            };
            id
        };
        let properties = self.properties.as_ref();
        properties.lock(&mut tx, workspace_id, contact_id).await?;
        let today = clock::business_date(now);
        let items = seen_items(&mut tx, properties, workspace_id, contact_id, shown, today).await?;
        confirmed_erasures::replace(&mut tx, workspace_id, contact_id, &items).await?;
        forget_that_it_was_told(&mut tx, workspace_id, contact_id).await?;
        sqlx::query(
            "UPDATE customers.erasure_requests SET items_since = NULL, items_told_on = NULL \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        let change = ErasureChange {
            request_id: id,
            contact_id,
            target: ErasureTarget::Contact,
        };
        outbox::publish(&mut tx, &audit(change, &items)?).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn check_attachment(
        &self,
        scope: Scope,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ErasureTerms, UseCaseError> {
        let who = member_of(scope)?;
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let row = lock_to_answer(&mut tx, scope.workspace_id(), id, who, false).await?;
        refuse_departed(&row)?;
        let mut terms = row.terms();
        if let Some(reply) = reply_to(&mut tx, id, clock::business_date(now)).await?
            && reply.answer.is_none()
        {
            terms.contest_until = reply.last_day;
        }
        refuse_attachment(terms.clone(), now)?;
        Ok(terms)
    }

    async fn answer(
        &self,
        scope: Scope,
        id: Uuid,
        answer: ErasureAnswer,
        now: OffsetDateTime,
        audit: ErasureRequestAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let who = member_of(scope)?;
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let is_contest = matches!(answer, ErasureAnswer::Contest { .. });
        let row = lock_to_answer(&mut tx, workspace_id, id, who, is_contest).await?;
        refuse_departed(&row)?;
        let terms = row.terms();
        let (told, kind) = match &answer {
            ErasureAnswer::Contest {
                reason,
                saw_document,
            } => {
                if terms.is_contested() {
                    return refuse(ALREADY_CONTESTED);
                }
                if !terms.can_contest(now) {
                    return refuse(TOO_LATE_TO_CONTEST);
                }
                if *saw_document != terms.is_attached {
                    return Err(UseCaseError::Conflict("erasure_request".into()));
                }
                sqlx::query(
                    "UPDATE customers.erasure_requests SET contested_at = $3, contested_by_member_id = $4, \
                     contest_reason = $5, attach_until = $6 WHERE workspace_id = $1 AND id = $2",
                )
                .bind(workspace_id)
                .bind(id)
                .bind(now)
                .bind(who.id)
                .bind(reason)
                .bind(terms.contested(now).attach_until)
                .execute(&mut *tx)
                .await?;
                (
                    row.requested_by_member_id,
                    OwnerNoticeKind::ErasureContested,
                )
            }
            ErasureAnswer::Attach(file) => {
                refuse_attachment(terms, now)?;
                sqlx::query(
                    "UPDATE customers.erasure_requests SET attachment_key = $3, attachment_sha256 = $4, \
                     attached_at = $5, attached_by_member_id = $6 WHERE workspace_id = $1 AND id = $2",
                )
                .bind(workspace_id)
                .bind(id)
                .bind(&file.storage_key)
                .bind(file.sha256.as_slice())
                .bind(now)
                .bind(who.id)
                .execute(&mut *tx)
                .await?;
                (row.broker_member_id, OwnerNoticeKind::ErasureAttached)
            }
            ErasureAnswer::Cancel => {
                sqlx::query(
                    "UPDATE customers.erasure_requests SET status = 'cancelled', closed_at = $3, \
                     cancelled_by_member_id = $4, attachment_key = NULL, attachment_sha256 = NULL, \
                     attached_at = NULL, attached_by_member_id = NULL \
                     WHERE workspace_id = $1 AND id = $2",
                )
                .bind(workspace_id)
                .bind(id)
                .bind(now)
                .bind(who.id)
                .execute(&mut *tx)
                .await?;
                end_with_the_request(&mut tx, id, CustomerRequestAnswer::Cancelled, now).await?;
                if row.target()? == ErasureTarget::Contact {
                    confirmed_erasures::delete(&mut tx, workspace_id, row.contact_id).await?;
                }
                (row.broker_member_id, OwnerNoticeKind::ErasureCancelled)
            }
        };
        let change = ErasureChange {
            request_id: id,
            contact_id: row.contact_id,
            target: row.target()?,
        };
        let about = (kind, Some(who.id));
        tell_member(&mut tx, workspace_id, row.contact_id, told, about, now).await?;
        outbox::publish(&mut tx, &audit(change)?).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list(
        &self,
        scope: Scope,
        filter: ErasureRequestFilter,
        page: PageRequest,
        now: OffsetDateTime,
    ) -> Result<(Vec<ListedErasure>, u64), UseCaseError> {
        const SHOWN: &str = "FROM customers.erasure_requests r JOIN customers.contacts c \
             ON c.workspace_id = r.workspace_id AND c.id = r.contact_id \
             WHERE r.workspace_id = $1 AND ($2::uuid IS NULL OR r.broker_member_id = $2) \
             AND ($3::text IS NULL OR r.status = $3) AND ($4::uuid IS NULL OR r.contact_id = $4) \
             AND (NOT $5 OR (r.status = 'open' AND CASE \
                 WHEN r.broker_member_id = $6 THEN r.contested_at IS NULL AND r.contest_until >= $7 \
                 ELSE $2 IS NULL AND (r.question_since IS NOT NULL OR r.items_since IS NOT NULL OR (r.contested_at IS NOT NULL AND r.departed_at IS NULL \
                     AND r.attached_at IS NULL AND r.attach_until >= $7)) END))";
        let who = member_of(scope)?;
        let today = clock::business_date(now);
        let status = filter.status.map(ErasureStatus::as_str);
        let mut conn = self.pool.acquire().await?;
        let total: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {SHOWN}")))
                .bind(scope.workspace_id())
                .bind(scope.only_member())
                .bind(status)
                .bind(filter.contact_id)
                .bind(filter.is_answerable)
                .bind(who.id)
                .bind(today)
                .fetch_one(&mut *conn)
                .await?;
        let sees = sees_contact("c", 2);
        let reply_until = last_day("q", "$7");
        let rows: Vec<ListedRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT r.*, c.name AS contact_name, c.deleted_at IS NOT NULL AS is_contact_removed, \
             (SELECT f.kind FROM customers.contact_documents f \
              WHERE f.workspace_id = r.workspace_id AND f.id = r.document_id) AS document_kind, \
             coalesce({STILL_STORED} AND {sees}, false) AS sees, r.departed_at IS NOT NULL AS is_only_agency_copy, \
             (SELECT {reply_until} FROM customers.departure_requests q WHERE q.erasure_request_id = r.id \
              AND q.answer IS NULL AND NOT q.waits_for_hold AND r.departed_at IS NULL) AS reply_until \
             {SHOWN} ORDER BY r.created_at DESC, r.id DESC LIMIT $8 OFFSET $9"
        )))
        .bind(scope.workspace_id())
        .bind(scope.only_member())
        .bind(status)
        .bind(filter.contact_id)
        .bind(filter.is_answerable)
        .bind(who.id)
        .bind(today)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        let mut listed: Vec<ListedErasure> = rows
            .into_iter()
            .map(ListedErasure::try_from)
            .collect::<Result<_, _>>()?;
        let open = |erasure: &&ListedErasure| erasure.status == ErasureStatus::Open;
        let open: Vec<Uuid> = listed.iter().filter(open).map(|row| row.id).collect();
        let closings: Vec<ClosingRow> = sqlx::query_as(
            "SELECT h.request_id, h.closing_id, h.deal_id, d.property_title, d.closed_on, \
             h.closed_by_member_id, h.recorded_at, h.confirmed_at IS NOT NULL AS is_confirmed \
             FROM customers.erasure_closings h JOIN customers.deals d \
             ON d.workspace_id = h.workspace_id AND d.id = h.deal_id AND d.closing_id = h.closing_id \
             WHERE h.workspace_id = $1 AND h.request_id = ANY ($2) ORDER BY h.recorded_at, h.closing_id",
        )
        .bind(scope.workspace_id())
        .bind(open)
        .fetch_all(&mut *conn)
        .await?;
        for closing in closings {
            let of_request = |erasure: &&mut ListedErasure| erasure.id == closing.request_id;
            if let Some(erasure) = listed.iter_mut().find(of_request) {
                erasure.closings.push(closing.into());
            }
        }
        let waits = |erasure: &&mut ListedErasure| {
            erasure.status == ErasureStatus::Open && erasure.question_since.is_some()
        };
        for erasure in listed.iter_mut().filter(waits) {
            let (workspace_id, contact_id) = (scope.workspace_id(), erasure.contact_id);
            let deal_ids = deals_of(&mut conn, workspace_id, contact_id).await?;
            let request = (erasure.id, erasure.created_at);
            let kept = kept_until(
                &mut conn,
                self.properties.as_ref(),
                workspace_id,
                contact_id,
                &deal_ids,
                request,
                now,
            );
            erasure.kept_anyway_until = match kept.await? {
                Kept::Until(from) => Some(from),
                Kept::No | Kept::WhileRented => None,
            };
        }
        // As `settle` decides, but for what who left answered about another person of the property.
        let left = |erasure: &&mut ListedErasure| {
            erasure.status == ErasureStatus::Open
                && erasure.is_only_agency_copy
                && erasure.target == ErasureTarget::Contact
        };
        for erasure in listed.iter_mut().filter(left) {
            let (workspace_id, contact_id) = (scope.workspace_id(), erasure.contact_id);
            let properties = self.properties.as_ref();
            erasure.waits_for_property_copy =
                waits_for_a_property(&mut conn, properties, workspace_id, contact_id).await?;
        }
        let seen = |erasure: &&mut ListedErasure| {
            erasure.status == ErasureStatus::Open && erasure.contact_name.is_some()
        };
        for erasure in listed.iter_mut().filter(seen) {
            let (workspace_id, contact_id) = (scope.workspace_id(), erasure.contact_id);
            let properties = self.properties.as_ref();
            let rented = rented(&mut conn, properties, workspace_id, contact_id, now).await?;
            let of_rental = rented.ended_on.map(retention::may_erase_from);
            erasure.kept_by = match erasure.retained_until.or(erasure.kept_anyway_until) {
                _ if rented.refusal.is_some() => Some(KeptBy::RentalInForce),
                Some(until) if of_rental == Some(until) => Some(KeptBy::EndedRental),
                until => until.map(|_| KeptBy::Deal),
            };
        }
        Ok((listed, total as u64))
    }

    async fn open_attachment(
        &self,
        scope: Scope,
        id: Uuid,
        audit: ErasureRequestAudit<'_>,
    ) -> Result<String, UseCaseError> {
        let who = member_of(scope)?;
        let not_found = || UseCaseError::NotFound("erasure_request");
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let row: Option<(String, Uuid, String, Option<String>, Option<Uuid>)> = sqlx::query_as(
            "SELECT attachment_key, contact_id, target, block, document_id \
             FROM customers.erasure_requests WHERE workspace_id = $1 AND id = $2 \
             AND attachment_key IS NOT NULL AND broker_member_id <> $3",
        )
        .bind(scope.workspace_id())
        .bind(id)
        .bind(who.id)
        .fetch_optional(&mut *tx)
        .await?;
        let (key, contact_id, kind, block, document_id) = row.ok_or_else(not_found)?;
        let change = ErasureChange {
            request_id: id,
            contact_id,
            target: target(&kind, block.as_deref(), document_id)?,
        };
        outbox::publish(&mut tx, &audit(change)?).await?;
        tx.commit().await?;
        Ok(key)
    }

    async fn claim_email(&self, now: OffsetDateTime) -> Result<Option<ErasureEmail>, UseCaseError> {
        let claimed: Option<(Uuid, Uuid, Uuid, Date)> = sqlx::query_as(
            "UPDATE customers.erasure_request_emails AS email SET attempts = attempts + 1, \
             next_attempt_at = $1 + \
             least(interval '5 minutes' * power(2, least(email.attempts, 4)), interval '1 hour') \
             WHERE id = (SELECT id FROM customers.erasure_request_emails waiting \
             WHERE sent_at IS NULL AND next_attempt_at <= $1 AND NOT EXISTS (SELECT FROM customers.departures d WHERE d.workspace_id = waiting.workspace_id \
             AND d.member_id = waiting.member_id) AND EXISTS ( \
                 SELECT FROM customers.erasure_requests r WHERE r.workspace_id = waiting.workspace_id \
                 AND r.contact_id = waiting.contact_id AND r.status = 'open' AND r.contested_at IS NULL \
                 AND r.contest_until >= $2 \
                 AND (r.created_at AT TIME ZONE 'America/Sao_Paulo')::date = waiting.day) \
             ORDER BY next_attempt_at, id LIMIT 1 FOR UPDATE SKIP LOCKED) RETURNING id, workspace_id, member_id, \
             (SELECT min(r.contest_until) FROM customers.erasure_requests r \
              WHERE r.workspace_id = email.workspace_id AND r.contact_id = email.contact_id \
              AND r.status = 'open' AND r.contested_at IS NULL AND r.contest_until >= $2)",
        )
        .bind(now)
        .bind(clock::business_date(now))
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed.map(
            |(id, workspace_id, member_id, contest_until)| ErasureEmail {
                to: OwnerNoticeEmail {
                    id,
                    workspace_id,
                    member_id,
                },
                contest_until,
            },
        ))
    }

    /// The daily e-mail does not tell the same request again.
    async fn email_sent(
        &self,
        email: &OwnerNoticeEmail,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let contact_id: Uuid = sqlx::query_scalar(
            "UPDATE customers.erasure_request_emails SET sent_at = $3 \
             WHERE workspace_id = $1 AND id = $2 RETURNING contact_id",
        )
        .bind(email.workspace_id)
        .bind(email.id)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE customers.owner_notices SET emailed_on = $4 WHERE workspace_id = $1 \
             AND member_id = $2 AND contact_id = $3 AND kind = 'erasure_requested' \
             AND emailed_on IS NULL AND occurred_at <= $5",
        )
        .bind(email.workspace_id)
        .bind(email.member_id)
        .bind(contact_id)
        .bind(clock::business_date(now))
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Also what is kept until a day, because the day changes with a rental that is corrected or removed.
    /// Whole customers first: erasing one ends its other requests, which would fall in the same run.
    async fn list_due(&self, now: OffsetDateTime) -> Result<Vec<DueErasure>, UseCaseError> {
        let due: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, workspace_id FROM customers.erasure_requests WHERE status = 'open' AND ( \
             contest_until < $1 OR departed_at IS NOT NULL OR agreed_at IS NOT NULL OR EXISTS (SELECT FROM customers.departure_requests r \
             WHERE r.erasure_request_id = erasure_requests.id AND r.answer = 'done') \
             OR (attach_until IS NOT NULL AND attached_at IS NULL AND term_told_at IS NULL) \
             OR question_told_on <= $2) \
             ORDER BY target <> 'contact', contest_until, id",
        )
        .bind(clock::business_date(now))
        .bind(reminds_questions_told_until(now))
        .fetch_all(&self.pool)
        .await?;
        let due = due.into_iter();
        Ok(due
            .map(|(id, workspace_id)| DueErasure { id, workspace_id })
            .collect())
    }

    async fn settle(
        &self,
        id: Uuid,
        people: &AccountPeople,
        now: OffsetDateTime,
        audit: SettledAudit<'_>,
    ) -> Result<Option<SettledErasure>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        // A merge is refused while the request is open, so it stays about the same customer.
        let (workspace_id, contact_id): (Uuid, Uuid) = sqlx::query_as(
            "SELECT workspace_id, contact_id FROM customers.erasure_requests WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        contacts::hold_with_merged(&mut tx, workspace_id, &[contact_id], Strength::Update).await?;
        // Also a customer already removed: the person asked, and the data is still there.
        let is_anonymized: bool = sqlx::query_scalar(
            "SELECT anonymized_at IS NOT NULL FROM customers.contacts \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(contact_id)
        .fetch_one(&mut *tx)
        .await?;
        let row = lock_request(&mut tx, workspace_id, id).await?;
        if row.status != ErasureStatus::Open.as_str() {
            return Ok(None);
        }
        let until = reminds_questions_told_until(now);
        if row.question_told_on.is_some_and(|told| told <= until) {
            sqlx::query(
                "UPDATE customers.erasure_requests SET question_told_on = $3 \
                 WHERE workspace_id = $1 AND id = $2",
            )
            .bind(workspace_id)
            .bind(id)
            .bind(clock::business_date(now))
            .execute(&mut *tx)
            .await?;
            let about = (OwnerNoticeKind::ErasureQuestion, None);
            for member_id in people.who_answers(row.broker_member_id, row.requested_by_member_id) {
                tell_member(&mut tx, workspace_id, contact_id, member_id, about, now).await?;
            }
            tx.commit().await?;
            return Ok(None);
        }
        let (terms, target) = (row.terms(), row.target()?);
        let step = if row.has_departed {
            if !is_packaged(&mut tx, workspace_id, contact_id, row.broker_member_id).await? {
                return Ok(None);
            }
            let properties = self.properties.as_ref();
            if target == ErasureTarget::Contact
                && is_waiting_for_a_copy(&mut tx, properties, workspace_id, contact_id).await?
            {
                return Ok(None);
            }
            ErasureStep::Apply
        } else if row.is_agreed {
            ErasureStep::Apply
        } else {
            let today = clock::business_date(now);
            match reply_to(&mut tx, id, today).await? {
                Some(reply) if reply.answer.is_none() && today <= reply.last_day => {
                    ErasureStep::Wait
                }
                Some(reply) if reply.answer == Some(CustomerRequestAnswer::Done) => {
                    ErasureStep::Apply
                }
                _ => terms.step(now),
            }
        };
        let status = match step {
            ErasureStep::Wait => {
                if terms.is_ending(now) && !row.is_told {
                    sqlx::query(
                        "UPDATE customers.erasure_requests SET term_told_at = $3 \
                         WHERE workspace_id = $1 AND id = $2",
                    )
                    .bind(workspace_id)
                    .bind(id)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                    let about = (OwnerNoticeKind::ErasureTermEnding, None);
                    let asked_by = row.requested_by_member_id;
                    tell_member(&mut tx, workspace_id, contact_id, asked_by, about, now).await?;
                    tx.commit().await?;
                }
                return Ok(None);
            }
            ErasureStep::Fall => ErasureStatus::Fallen,
            ErasureStep::Apply => ErasureStatus::Applied,
        };
        let is_erasing = status == ErasureStatus::Applied && !is_anonymized;
        let mut deal_ids = Vec::new();
        if is_erasing {
            // Nothing is erased while nobody said whether the closing keeps the data.
            if row.question_told_on.is_some() {
                return Ok(None);
            }
            deal_ids = lock_deals(&mut tx, workspace_id, contact_id).await?;
            let (properties, request) = (self.properties.as_ref(), (workspace_id, id));
            if retain(&mut tx, properties, request, &row, &deal_ids, people, now).await? {
                tx.commit().await?;
                return Ok(None);
            }
        }
        let confirmed = confirmed_erasures::of(&mut tx, workspace_id, contact_id).await?;
        let mut erasing = tx.begin().await?;
        // Before erasing, which cancels the other requests of the customer.
        sqlx::query(
            "UPDATE customers.erasure_requests SET status = $3, closed_at = $4 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(status.as_str())
        .bind(now)
        .execute(&mut *erasing)
        .await?;
        let reach = if row.has_departed {
            Reach::OnlyTheAgency
        } else {
            let answer = match status {
                ErasureStatus::Applied => CustomerRequestAnswer::Expired,
                _ => CustomerRequestAnswer::Cancelled,
            };
            end_with_the_request(&mut erasing, id, answer, now).await?;
            Reach::Everything
        };
        // Who left has no notices, and what they took is not erased here.
        let both_sides = [row.broker_member_id, row.requested_by_member_id];
        let erased = match target {
            _ if !is_erasing => Erased::default(),
            ErasureTarget::Contact => {
                let cause = Cause::Request {
                    reach,
                    knows_already: &both_sides,
                };
                erase(
                    &mut erasing,
                    self.properties.as_ref(),
                    workspace_id,
                    contact_id,
                    &deal_ids,
                    cause,
                    now,
                )
                .await?
            }
            ErasureTarget::Block(block) => {
                erase_block(&mut erasing, workspace_id, contact_id, block, reach, now).await?;
                Erased::default()
            }
            ErasureTarget::File(document_id) => {
                erase_file(&mut erasing, workspace_id, document_id, reach, now).await?
            }
        };
        if target == ErasureTarget::Contact && erased.require_shown(&confirmed).is_err() {
            erasing.rollback().await?;
            if row.items_told_on.is_none_or(|told| told <= until) {
                ask_to_confirm_again(&mut tx, workspace_id, id, &row, people, now).await?;
                tx.commit().await?;
            }
            return Ok(None);
        }
        erasing.commit().await?;
        let kind = match status {
            ErasureStatus::Applied => OwnerNoticeKind::ErasureApplied,
            _ => OwnerNoticeKind::ErasureFallen,
        };
        // Also of a request that falls, or about somebody already erased.
        if target == ErasureTarget::Contact {
            confirmed_erasures::delete(&mut tx, workspace_id, contact_id).await?;
        }
        for member_id in both_sides {
            let about = (kind, None);
            tell_member(&mut tx, workspace_id, contact_id, member_id, about, now).await?;
        }
        let settled = SettledErasure {
            workspace_id,
            asked_by: row.requested_by_user_id,
            change: ErasureChange {
                request_id: id,
                contact_id,
                target,
            },
            status,
            erased,
        };
        let mut event = audit(&settled)?;
        if target == ErasureTarget::Contact && status == ErasureStatus::Applied {
            let scope = Scope::everything_in(workspace_id);
            event = cancel_open(&mut tx, scope, contact_id, Cancelled::Any, event).await?;
        }
        outbox::publish(&mut tx, &event).await?;
        tx.commit().await?;
        Ok(Some(settled))
    }
}
