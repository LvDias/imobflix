use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::{Actor, Channel, OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::departure_requests::{last_day, waits_to_be_erased, was_never_answered};
use super::owned_properties::OwnedProperties;
use super::postgres_departure_repository::erased_on_request;
use super::postgres_waiting_term_repository::waiting_of;
use super::{membership, stored};
use crate::application::audit::deal_settled;
use crate::application::repositories::traits::{
    ArrivalProgress, CommissionAnswer, Contest, ContestAnswer, DepartedProperty,
    DepartureRecordRepository, DepartureSide, DepartureSummary, HoldState, RecordedCommission,
    SettledDeal, SettledHold, SettlementKey,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{ContestReason, HoldReason};
use crate::enterprise::value_objects::{Fee, FeePercentage};

// shortcut: one page has the first 500 deals of a departure; page them if someone leaves with more.
const MAX_DEALS: i64 = 500;

/// Of a settlement `s`: what the agency recorded last.
const NEWEST_COMMISSION: &str = "LEFT JOIN LATERAL (SELECT * FROM customers.departure_commissions n \
     WHERE n.workspace_id = s.workspace_id AND n.departure_id = s.departure_id AND n.deal_id = s.deal_id \
     ORDER BY n.recorded_at DESC, n.id DESC LIMIT 1) m ON true";

/// With the joins of `of_settlement`: the agency has something to do in the deal. A hold that still runs without a commission is not one.
const WAITS_FOR_AGENCY: &str = "((c.contested_at IS NOT NULL AND c.answer IS NULL AND (k.status = 'held' \
     OR num_nonnulls(c.amount_cents, c.percentage) > 0)) OR (k.status IS DISTINCT FROM 'held' \
     AND s.takes_commission AND (m.id IS NULL OR m.answer = 'disagreed')))";

fn of_settlement() -> String {
    format!(
        "LEFT JOIN customers.departure_deals k ON k.workspace_id = s.workspace_id \
         AND k.departure_id = s.departure_id AND k.deal_id = s.deal_id \
         LEFT JOIN customers.departure_contests c ON c.workspace_id = s.workspace_id \
         AND c.departure_id = s.departure_id AND c.deal_id = s.deal_id {NEWEST_COMMISSION}"
    )
}

/// The sum of `deals_to_answer` of every departure of the account.
pub(super) async fn count_deals_to_answer(
    pool: &PgPool,
    workspace_id: Uuid,
) -> Result<i64, UseCaseError> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM customers.departures e JOIN customers.departure_settlements s \
         ON s.workspace_id = e.workspace_id AND s.departure_id = e.id {} \
         WHERE e.workspace_id = $1 AND {WAITS_FOR_AGENCY}",
        of_settlement()
    )))
    .bind(workspace_id)
    .fetch_one(pool)
    .await?)
}

pub struct PostgresDepartureRecordRepository {
    pool: PgPool,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresDepartureRecordRepository {
    pub fn new(pool: PgPool, properties: Arc<dyn OwnedProperties>) -> Self {
        Self { pool, properties }
    }
}

#[derive(sqlx::FromRow)]
struct SummaryRow {
    id: Uuid,
    workspace_id: Uuid,
    user_id: Uuid,
    member_id: Uuid,
    left_at: OffsetDateTime,
    ended_by_member_id: Option<Uuid>,
    hold_days: Option<i16>,
    held_deals: i64,
    commissions_to_answer: i64,
    contests_to_answer: i64,
    without_commission: i64,
    deals_to_answer: i64,
    open_requests: i64,
    requests_until: Option<Date>,
}

impl From<SummaryRow> for DepartureSummary {
    fn from(row: SummaryRow) -> Self {
        Self {
            id: row.id,
            workspace_id: row.workspace_id,
            user_id: row.user_id,
            member_id: row.member_id,
            left_at: row.left_at,
            ended_by_member_id: row.ended_by_member_id,
            hold_days: row.hold_days,
            held_deals: row.held_deals,
            commissions_to_answer: row.commissions_to_answer,
            contests_to_answer: row.contests_to_answer,
            without_commission: row.without_commission,
            deals_to_answer: row.deals_to_answer,
            open_requests: row.open_requests,
            requests_until: row.requests_until,
        }
    }
}

#[derive(sqlx::FromRow)]
struct DealRow {
    deal_id: Uuid,
    was_seen: bool,
    recorded_title: Option<String>,
    current_title: Option<String>,
    customer_name: Option<String>,
    follows_the_broker: bool,
    was_customer_brought: bool,
    is_customer_named: bool,
    has_left: bool,
    is_removed: bool,
    has_assignee: bool,
    waits_for_agency: bool,
    status: Option<String>,
    held_by_proposal: Option<bool>,
    held_by_documentation: Option<bool>,
    held_until: Option<Date>,
    ended_at: Option<OffsetDateTime>,
    takes_commission: bool,
    contestable_as: Option<String>,
    contestable_on: Option<Date>,
    commission_id: Option<Uuid>,
    commission_cents: Option<i64>,
    commission_percentage: Option<Decimal>,
    recorded_at: Option<OffsetDateTime>,
    commission_answer: Option<String>,
    commission_answered_at: Option<OffsetDateTime>,
    contested_at: Option<OffsetDateTime>,
    contest_reason: Option<String>,
    asked_cents: Option<i64>,
    asked_percentage: Option<Decimal>,
    contest_answer: Option<String>,
    contest_answered_at: Option<OffsetDateTime>,
}

fn fee(cents: Option<i64>, percentage: Option<Decimal>) -> Option<Fee> {
    let percentage = percentage.map(FeePercentage::restore).map(Fee::Percentage);
    cents.map(Fee::Amount).or(percentage)
}

fn columns(value: Fee) -> (Option<i64>, Option<Decimal>) {
    match value {
        Fee::Amount(cents) => (Some(cents), None),
        Fee::Percentage(percentage) => (None, Some(percentage.decimal())),
    }
}

/// The first name and the last initial.
pub fn short_name(name: &str) -> String {
    let mut words = name.split_whitespace();
    let first = words.next().unwrap_or_default();
    match words.next_back().and_then(|last| last.chars().next()) {
        Some(initial) => format!("{first} {initial}."),
        None => first.to_owned(),
    }
}

impl DealRow {
    fn hold(&self) -> Option<SettledHold> {
        let reasons: Vec<HoldReason> = [
            (self.held_by_proposal, HoldReason::Proposal),
            (self.held_by_documentation, HoldReason::Documentation),
        ]
        .into_iter()
        .filter_map(|(holds, reason)| (holds == Some(true)).then_some(reason))
        .collect();
        let state = match self.status.as_deref()? {
            "held" => HoldState::InProgress,
            "closed" if self.follows_the_broker => HoldState::Closed,
            "left" => HoldState::Returned,
            _ => HoldState::Ended,
        };
        Some(SettledHold {
            reasons,
            until: self.held_until?,
            state,
            ended_on: self.ended_at.map(clock::business_date),
        })
    }

    fn commission(&self) -> Result<Option<RecordedCommission>, UseCaseError> {
        let value = fee(self.commission_cents, self.commission_percentage);
        let (Some(id), Some(value), Some(recorded_at)) =
            (self.commission_id, value, self.recorded_at)
        else {
            return Ok(None);
        };
        let answer = self
            .commission_answer
            .as_deref()
            .map(|answer| {
                let answer = CommissionAnswer::parse(answer);
                stored("departure_commissions.answer", answer)
            })
            .transpose()?;
        let answered_on = self.commission_answered_at.map(clock::business_date);
        Ok(Some(RecordedCommission {
            id,
            value,
            recorded_on: clock::business_date(recorded_at),
            answer: answer.zip(answered_on),
        }))
    }

    fn contest(&self) -> Result<Option<Contest>, UseCaseError> {
        let Some(contested_at) = self.contested_at else {
            return Ok(None);
        };
        let answer = self
            .contest_answer
            .as_deref()
            .map(|answer| stored("departure_contests.answer", ContestAnswer::parse(answer)))
            .transpose()?;
        let answered_on = self.contest_answered_at.map(clock::business_date);
        Ok(Some(Contest {
            reason: self.contest_reason.clone(),
            asked: fee(self.asked_cents, self.asked_percentage),
            contested_on: clock::business_date(contested_at),
            answer: answer.zip(answered_on),
        }))
    }

    fn into_deal(self, side: DepartureSide) -> Result<SettledDeal, UseCaseError> {
        let is_person = matches!(side, DepartureSide::Person(_));
        let contestable = self
            .contestable_as
            .as_deref()
            .map(|reason| {
                let reason = ContestReason::parse(reason);
                stored("departure_settlements.contestable_as", reason)
            })
            .transpose()?
            .zip(self.contestable_on);
        // The agency keeps of a deal that left only the property, the commission and what it still
        // has to answer.
        let is_gone = self.has_left && !is_person;
        let mut deal = SettledDeal {
            deal_id: self.deal_id,
            is_seen: self.was_seen,
            hold: self.hold().filter(|_| !is_gone),
            commission: self.commission()?,
            contest: self
                .contest()?
                .filter(|_| !is_gone || contestable.is_some()),
            contestable,
            takes_commission: self.takes_commission,
            has_left: self.has_left,
            can_open: !self.has_left && !self.is_removed,
            has_assignee: self.has_assignee,
            waits_for_agency: self.waits_for_agency,
            property_title: self.recorded_title,
            customer_name: self.customer_name,
        };
        if is_person {
            deal.property_title = deal.property_title.filter(|_| self.was_seen);
            // The agency may have put someone else in the deal since.
            deal.customer_name = deal
                .customer_name
                .filter(|_| self.was_customer_brought)
                .map(|name| short_name(&name));
        } else if is_gone {
            deal.customer_name = None;
        } else {
            deal.customer_name = deal.customer_name.filter(|_| self.is_customer_named);
            deal.property_title = self.current_title;
        }
        Ok(deal)
    }
}

/// `$1` is the person or the account.
fn is_of(side: DepartureSide) -> (&'static str, Uuid) {
    match side {
        DepartureSide::Person(user_id) => ("e.user_id = $1", user_id),
        DepartureSide::Agency(workspace_id) => ("e.workspace_id = $1", workspace_id),
    }
}

fn summary_of(condition: &str) -> String {
    format!(
        "SELECT e.id, e.workspace_id, e.user_id, e.member_id, e.left_at, e.hold_days, \
         CASE WHEN e.ended_by_member_id <> e.member_id THEN e.ended_by_member_id END AS ended_by_member_id, \
         counted.*, asked.* FROM customers.departures e CROSS JOIN LATERAL (SELECT \
         count(*) FILTER (WHERE k.status = 'held') AS held_deals, \
         count(*) FILTER (WHERE m.id IS NOT NULL AND m.answer IS NULL) AS commissions_to_answer, \
         count(*) FILTER (WHERE c.contested_at IS NOT NULL AND c.answer IS NULL \
         AND (s.contestable_as IS NOT NULL OR k.status = 'held')) AS contests_to_answer, \
         count(*) FILTER (WHERE s.takes_commission AND m.id IS NULL) AS without_commission, \
         count(*) FILTER (WHERE {WAITS_FOR_AGENCY}) AS deals_to_answer \
         FROM customers.departure_settlements s {} WHERE s.workspace_id = e.workspace_id AND s.departure_id = e.id) counted \
         CROSS JOIN LATERAL (SELECT count(*) AS open_requests, \
         min({}) FILTER (WHERE r.kind = 'erasure' AND p.arrived_at IS NULL) AS requests_until \
         FROM customers.departure_requests r LEFT JOIN customers.departure_packages p \
         ON p.departure_id = r.departure_id AND p.contact_id = r.contact_id \
         WHERE r.departure_id = e.id AND r.answer IS NULL AND r.customer_name IS NOT NULL \
         AND NOT r.waits_for_hold) asked WHERE {condition}",
        of_settlement(),
        last_day("r", "(now() AT TIME ZONE 'America/Sao_Paulo')")
    )
}

/// What the two sides write waits for each other here, and nothing else takes this row for long.
async fn lock_departure(
    conn: &mut PgConnection,
    side: DepartureSide,
    departure_id: Uuid,
) -> Result<Uuid, UseCaseError> {
    let (is_theirs, id) = is_of(side);
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT e.workspace_id FROM customers.departures e WHERE {is_theirs} AND e.id = $2 FOR NO KEY UPDATE"
    )))
    .bind(id)
    .bind(departure_id)
    .fetch_optional(conn)
    .await?
    .ok_or(UseCaseError::NotFound("departure"))
}

/// Whether someone who is or was in the deal was already erased on request: then the words are not kept.
/// The history is never removed, so `deleted_at` only lets the index of the activities be used.
async fn holds_someone_erased(
    conn: &mut PgConnection,
    user_id: Uuid,
    key: SettlementKey,
) -> Result<bool, UseCaseError> {
    let people: Vec<Uuid> = sqlx::query_scalar(
        "SELECT c.id FROM customers.contacts c \
         WHERE (c.workspace_id, c.id) IN ( \
         SELECT p.workspace_id, p.contact_id FROM customers.departures e \
         JOIN customers.deal_parties p ON p.workspace_id = e.workspace_id AND p.deal_id = $3 \
         WHERE e.user_id = $1 AND e.id = $2 \
         UNION ALL SELECT gone.workspace_id, gone.contact_id FROM customers.departures e \
         JOIN customers.activities gone ON gone.workspace_id = e.workspace_id AND gone.deal_id = $3 \
         AND gone.kind = 'party_removed' AND gone.deleted_at IS NULL WHERE e.user_id = $1 AND e.id = $2) \
         ORDER BY c.id FOR SHARE",
    )
    .bind(user_id)
    .bind(key.departure_id)
    .bind(key.deal_id)
    .fetch_all(&mut *conn)
    .await?;
    // Another query: the one that waited for the lock still reads the mark of the term as it was before.
    let is_erased = erased_on_request();
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT FROM customers.contacts c WHERE c.id = ANY ($1) AND {is_erased})"
    )))
    .bind(&people)
    .fetch_one(conn)
    .await?)
}

struct Settlement {
    takes_commission: bool,
    is_contestable: bool,
    /// None when no hold was ever there.
    is_held: Option<bool>,
}

async fn settlement_of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    key: SettlementKey,
) -> Result<Settlement, UseCaseError> {
    // The hold may be ending now: this waits for it.
    let status: Option<(String, bool)> = sqlx::query_as(
        "SELECT status, held_until IS NOT NULL FROM customers.departure_deals \
         WHERE workspace_id = $1 AND departure_id = $2 AND deal_id = $3 FOR SHARE",
    )
    .bind(workspace_id)
    .bind(key.departure_id)
    .bind(key.deal_id)
    .fetch_optional(&mut *conn)
    .await?;
    let (takes_commission, is_contestable): (bool, bool) = sqlx::query_as(
        "SELECT takes_commission, contestable_as IS NOT NULL FROM customers.departure_settlements \
         WHERE workspace_id = $1 AND departure_id = $2 AND deal_id = $3",
    )
    .bind(workspace_id)
    .bind(key.departure_id)
    .bind(key.deal_id)
    .fetch_optional(conn)
    .await?
    .ok_or(UseCaseError::NotFound("deal"))?;
    Ok(Settlement {
        takes_commission,
        is_contestable,
        is_held: status
            .filter(|(_, was_held)| *was_held)
            .map(|(status, _)| status == "held"),
    })
}

fn refused(message: &str) -> UseCaseError {
    UseCaseError::Refused(message.into())
}

/// Who left has no account in the agency: the record says who answered, and nothing else of them.
fn person(user_id: Uuid, workspace_id: Uuid) -> Actor {
    Actor::new(user_id, workspace_id, Vec::new(), Channel::Web)
}

async fn publish(
    conn: &mut PgConnection,
    event: Result<OutboxEvent, UseCaseError>,
) -> Result<(), UseCaseError> {
    outbox::publish(conn, &event?).await?;
    Ok(())
}

#[async_trait]
impl DepartureRecordRepository for PostgresDepartureRecordRepository {
    async fn list(
        &self,
        side: DepartureSide,
        page: PageRequest,
    ) -> Result<(Vec<DepartureSummary>, u64), UseCaseError> {
        let (is_theirs, id) = is_of(side);
        // Or one that waits could be on a page that nobody opens.
        let waits_first = match side {
            DepartureSide::Agency(_) => "counted.deals_to_answer = 0,",
            DepartureSide::Person(_) => "",
        };
        let rows: Vec<SummaryRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{} ORDER BY {waits_first} e.left_at DESC, e.id DESC LIMIT $2 OFFSET $3",
            summary_of(is_theirs)
        )))
        .bind(id)
        .bind(i64::from(page.per_page))
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM customers.departures e WHERE {is_theirs}"
        )))
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        let rows = rows.into_iter().map(Into::into).collect();
        Ok((rows, total.unsigned_abs()))
    }

    async fn find(
        &self,
        side: DepartureSide,
        departure_id: Uuid,
    ) -> Result<Option<(DepartureSummary, Vec<SettledDeal>, Vec<DepartedProperty>)>, UseCaseError>
    {
        let (is_theirs, id) = is_of(side);
        let row: Option<SummaryRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{} AND e.id = $2",
            summary_of(is_theirs)
        )))
        .bind(id)
        .bind(departure_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        // Before the limit, or one that waits could be out of the page that answers it.
        let waits_first = match side {
            DepartureSide::Agency(_) => format!("{WAITS_FOR_AGENCY} IS NOT TRUE,"),
            DepartureSide::Person(_) => String::new(),
        };
        let deals: Vec<DealRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT s.deal_id, s.was_seen, s.property_title AS recorded_title, \
             d.property_title AS current_title, main.name AS customer_name, \
             coalesce(k.follows_the_broker, false) AS follows_the_broker, \
             EXISTS (SELECT FROM customers.departure_contacts b WHERE b.workspace_id = s.workspace_id \
             AND b.departure_id = s.departure_id AND b.contact_id = main.id) AS was_customer_brought, \
             main.transferred_at IS NULL OR d.closed_on IS NOT NULL AS is_customer_named, \
             d.id IS NULL OR d.transferred_at IS NOT NULL AS has_left, \
             d.deleted_at IS NOT NULL AS is_removed, \
             EXISTS (SELECT FROM customers.deal_assignees a WHERE a.workspace_id = s.workspace_id \
             AND a.deal_id = s.deal_id) AS has_assignee, \
             {WAITS_FOR_AGENCY} IS TRUE AS waits_for_agency, \
             k.status, k.held_by_proposal, k.held_by_documentation, k.held_until, k.ended_at, \
             s.takes_commission, s.contestable_as, s.contestable_on, \
             m.id AS commission_id, m.amount_cents AS commission_cents, \
             m.percentage AS commission_percentage, m.recorded_at, m.answer AS commission_answer, \
             m.answered_at AS commission_answered_at, \
             c.contested_at, c.reason AS contest_reason, c.amount_cents AS asked_cents, \
             c.percentage AS asked_percentage, c.answer AS contest_answer, \
             c.answered_at AS contest_answered_at \
             FROM customers.departure_settlements s \
             LEFT JOIN customers.departure_deals k ON k.workspace_id = s.workspace_id \
             AND k.departure_id = s.departure_id AND k.deal_id = s.deal_id \
             LEFT JOIN customers.deals d ON d.workspace_id = s.workspace_id AND d.id = s.deal_id \
             LEFT JOIN LATERAL (SELECT n.id, n.transferred_at, \
             CASE WHEN n.anonymized_at IS NULL THEN n.name END AS name \
             FROM customers.deal_parties p \
             JOIN customers.contacts n ON n.workspace_id = p.workspace_id AND n.id = p.contact_id \
             WHERE p.workspace_id = s.workspace_id AND p.deal_id = s.deal_id \
             ORDER BY CASE p.role WHEN 'buyer' THEN 0 WHEN 'seller' THEN 1 ELSE 2 END, p.position LIMIT 1) main ON true \
             {NEWEST_COMMISSION} \
             LEFT JOIN customers.departure_contests c ON c.workspace_id = s.workspace_id \
             AND c.departure_id = s.departure_id AND c.deal_id = s.deal_id \
             WHERE s.workspace_id = $1 AND s.departure_id = $2 \
             ORDER BY {waits_first} k.status IS DISTINCT FROM 'held', k.held_until, s.property_title, s.deal_id LIMIT $3"
        )))
        .bind(row.workspace_id)
        .bind(departure_id)
        .bind(MAX_DEALS)
        // A kept plan expects few deals, and in a departure with thousands it compares each one with all the others.
        .persistent(false)
        .fetch_all(&self.pool)
        .await?;
        let deals = deals
            .into_iter()
            .map(|deal| deal.into_deal(side))
            .collect::<Result<_, _>>()?;
        let mut conn = self.pool.acquire().await?;
        let properties = self
            .properties
            .list_departed(&mut conn, row.workspace_id, departure_id)
            .await?;
        Ok(Some((row.into(), deals, properties)))
    }

    async fn progress(
        &self,
        departures: &[(Uuid, Uuid)],
        has_term: bool,
    ) -> Result<HashMap<Uuid, ArrivalProgress>, UseCaseError> {
        let ids: Vec<Uuid> = departures.iter().map(|(_, id)| *id).collect();
        let mut conn = self.pool.acquire().await?;
        // Who was not copied yet waits too. Who waits to be erased is not late, and neither is the property of
        // who never answered.
        type Counted = (Uuid, i64, i64, i64, Option<OffsetDateTime>, Vec<Uuid>);
        let (is_kept, is_silent) = (waits_to_be_erased("l"), was_never_answered("k"));
        let customers: Vec<Counted> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT way.departure_id, count(*) FILTER (WHERE way.waits), count(way.arrived_at), \
             count(way.documents_erased_on) FILTER (WHERE way.waits), \
             min(way.since) FILTER (WHERE way.waits AND NOT way.is_kept), \
             coalesce(array_agg(way.contact_id) FILTER (WHERE way.is_kept OR way.is_silent), '{{}}') FROM ( \
             SELECT l.departure_id, l.contact_id, {is_kept} AS is_kept, {is_silent} AS is_silent, k.arrived_at, k.documents_erased_on, coalesce(k.checked_at, l.left_at) AS since, \
             k.content IS NOT NULL OR (k.id IS NULL AND c.anonymized_at IS NULL) AS waits \
             FROM customers.departure_contacts l \
             JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
             LEFT JOIN customers.departure_packages k ON k.departure_id = l.departure_id AND k.contact_id = l.contact_id \
             WHERE l.departure_id = ANY ($1) AND l.left_at IS NOT NULL) way GROUP BY way.departure_id"
        )))
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?;
        let mut progress: HashMap<Uuid, ArrivalProgress> = HashMap::new();
        let mut kept = Vec::new();
        for (id, waiting, arrived, without_documents, since, of_departure) in customers {
            kept.extend(of_departure);
            let of = progress.entry(id).or_default();
            (of.customers_waiting, of.customers_arrived) = (waiting, arrived);
            of.customers_without_documents = without_documents;
            of.waiting_since = since;
        }
        for (id, properties) in self.properties.on_the_way(&mut conn, &ids, &kept).await? {
            let of = progress.entry(id).or_default();
            let since = [of.waiting_since, properties.waiting_since];
            of.waiting_since = since.into_iter().flatten().min();
            of.properties = properties;
        }
        if has_term {
            let properties = self.properties.as_ref();
            for waiting in waiting_of(&mut conn, properties, Some(departures)).await? {
                let of = progress.entry(waiting.package.departed.departure_id);
                of.or_default().terms.push(waiting.term);
            }
        }
        Ok(progress)
    }

    async fn record_commission(
        &self,
        actor: &Actor,
        key: SettlementKey,
        value: Fee,
        replaces: Option<Uuid>,
    ) -> Result<(), UseCaseError> {
        let scope = Scope::from(actor);
        let side = DepartureSide::Agency(scope.workspace_id());
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let workspace_id = lock_departure(&mut tx, side, key.departure_id).await?;
        let settlement = settlement_of(&mut tx, workspace_id, key).await?;
        if !settlement.takes_commission {
            return Err(refused(
                "Este negócio já tinha terminado na saída e não recebe comissão aqui.",
            ));
        }
        // After one is accepted no other is recorded, so the accepted one is the newest.
        let newest: Option<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT id, answer FROM customers.departure_commissions \
             WHERE workspace_id = $1 AND departure_id = $2 AND deal_id = $3 \
             ORDER BY recorded_at DESC, id DESC LIMIT 1",
        )
        .bind(workspace_id)
        .bind(key.departure_id)
        .bind(key.deal_id)
        .fetch_optional(&mut *tx)
        .await?;
        let (newest, answer) = newest.unzip();
        if answer.flatten().as_deref() == Some(CommissionAnswer::Accepted.as_str()) {
            return Err(refused("Esta comissão já foi aceita e não muda mais."));
        }
        if newest != replaces {
            return Err(refused("Esta comissão mudou. Confira antes de salvar."));
        }
        let (cents, percentage) = columns(value);
        sqlx::query(
            "INSERT INTO customers.departure_commissions (id, workspace_id, departure_id, deal_id, \
             amount_cents, percentage, recorded_at, recorded_by_member_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::now_v7())
        .bind(workspace_id)
        .bind(key.departure_id)
        .bind(key.deal_id)
        .bind(cents)
        .bind(percentage)
        // After the lock: the newest is the one that waited.
        .bind(clock::now())
        .bind(scope.agency_member_id())
        .execute(&mut *tx)
        .await?;
        publish(&mut tx, deal_settled(actor, key, "commission", "recorded")).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn answer_commission(
        &self,
        user_id: Uuid,
        key: SettlementKey,
        commission_id: Uuid,
        answer: CommissionAnswer,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let side = DepartureSide::Person(user_id);
        let workspace_id = lock_departure(&mut tx, side, key.departure_id).await?;
        settlement_of(&mut tx, workspace_id, key).await?;
        let answered = sqlx::query(
            "UPDATE customers.departure_commissions SET answer = $5, answered_at = $6 \
             WHERE workspace_id = $1 AND departure_id = $2 AND deal_id = $3 AND id = $4 AND answer IS NULL AND id = ( \
             SELECT n.id FROM customers.departure_commissions n \
             WHERE n.workspace_id = $1 AND n.departure_id = $2 AND n.deal_id = $3 \
             ORDER BY n.recorded_at DESC, n.id DESC LIMIT 1)",
        )
        .bind(workspace_id)
        .bind(key.departure_id)
        .bind(key.deal_id)
        .bind(commission_id)
        .bind(answer.as_str())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if answered.rows_affected() == 0 {
            return Err(refused(
                "Esta comissão mudou ou já foi respondida. Leia de novo.",
            ));
        }
        let actor = person(user_id, workspace_id);
        let event = deal_settled(&actor, key, "commission", answer.as_str());
        publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn contest(
        &self,
        user_id: Uuid,
        key: SettlementKey,
        reason: String,
        asked: Option<Fee>,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        // The customers first, as in every write: an erasure either sees this reason or is seen here.
        let names_the_erased = holds_someone_erased(&mut tx, user_id, key).await?;
        let side = DepartureSide::Person(user_id);
        let workspace_id = lock_departure(&mut tx, side, key.departure_id).await?;
        let settlement = settlement_of(&mut tx, workspace_id, key).await?;
        match (settlement.is_contestable, settlement.is_held, asked) {
            (true, _, Some(_)) | (false, Some(true), None) => {}
            (true, _, None) => {
                return Err(UseCaseError::validation(
                    "commission",
                    "Escolha como pedir a comissão.",
                ));
            }
            (false, Some(true), Some(_)) => {
                return Err(UseCaseError::validation(
                    "commission",
                    "A contestação de uma retenção não pede comissão.",
                ));
            }
            (false, Some(false), _) => {
                return Err(refused("A retenção deste negócio já terminou."));
            }
            (false, None, _) => return Err(refused("Este negócio não pode ser contestado.")),
        }
        let (cents, percentage) = asked.map_or((None, None), columns);
        let contested = sqlx::query(
            "INSERT INTO customers.departure_contests (workspace_id, departure_id, deal_id, reason, \
             amount_cents, percentage, contested_at) VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (departure_id, deal_id) DO NOTHING",
        )
        .bind(workspace_id)
        .bind(key.departure_id)
        .bind(key.deal_id)
        .bind((!names_the_erased).then_some(reason))
        .bind(cents)
        .bind(percentage)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if contested.rows_affected() == 0 {
            return Err(refused("Você já contestou este negócio."));
        }
        let actor = person(user_id, workspace_id);
        publish(&mut tx, deal_settled(&actor, key, "contest", "opened")).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn answer_contest(
        &self,
        actor: &Actor,
        key: SettlementKey,
        answer: ContestAnswer,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let scope = Scope::from(actor);
        let side = DepartureSide::Agency(scope.workspace_id());
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let workspace_id = lock_departure(&mut tx, side, key.departure_id).await?;
        let settlement = settlement_of(&mut tx, workspace_id, key).await?;
        let is_of_a_hold = !settlement.is_contestable;
        if is_of_a_hold != (answer == ContestAnswer::Kept) {
            return Err(UseCaseError::validation(
                "answer",
                "Esta resposta não serve para esta contestação.",
            ));
        }
        if is_of_a_hold && settlement.is_held != Some(true) {
            return Err(refused("A retenção deste negócio já terminou."));
        }
        let answered = sqlx::query(
            "UPDATE customers.departure_contests SET answer = $4, answered_at = $5, answered_by_member_id = $6 \
             WHERE workspace_id = $1 AND departure_id = $2 AND deal_id = $3 AND answer IS NULL",
        )
        .bind(workspace_id)
        .bind(key.departure_id)
        .bind(key.deal_id)
        .bind(answer.as_str())
        .bind(now)
        .bind(scope.agency_member_id())
        .execute(&mut *tx)
        .await?;
        if answered.rows_affected() == 0 {
            return Err(refused(
                "Não há contestação esperando resposta neste negócio.",
            ));
        }
        publish(
            &mut tx,
            deal_settled(actor, key, "contest", answer.as_str()),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::short_name;

    #[test]
    fn the_person_reads_the_first_name_and_the_last_initial() {
        for (name, expected) in [
            ("Ana Maria de Souza", "Ana S."),
            ("  Ana   Élida ", "Ana É."),
            ("Ana", "Ana"),
            ("", ""),
        ] {
            assert_eq!(short_name(name), expected);
        }
    }
}
