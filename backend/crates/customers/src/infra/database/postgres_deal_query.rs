use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde::Deserialize;
use shared_kernel::{DocumentType, PageRequest, UseCaseError, clock};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder};
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use super::owned_properties::OwnedProperties;
use super::postgres_deal_repository::PropertyLock;
use super::scope::{names_who_left, push_assigned_to, push_sees_deal, sees_contact, shown_name};
use super::stored;
use crate::application::queries::{
    AssigneeFilter, BoardPage, CardLabel, DealCard, DealDetail, DealFilter, DealQuery, DealSort,
    DealTotals, NextAction, PartyDetail, SourceFilter,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Address, DealParty, PartyIdentity};
use crate::enterprise::value_objects::{ContactType, FunnelKind, PartyRole, StageKind, WhatsApp};
use crate::infra::database::{deals, departure_hold, leads};

macro_rules! movement {
    () => {
        "a.kind IN ('call', 'message', 'visit', 'proposal', 'note', 'stage_changed', 'deal_reopened', \
          'proposal_answered')"
    };
}

const LAST_MOVEMENT: &str = concat!(
    "greatest(d.created_at, \
     (SELECT max(a.occurred_at) FROM customers.activities a \
      WHERE a.workspace_id = d.workspace_id AND a.deal_id = d.id AND a.deleted_at IS NULL \
      AND ",
    movement!(),
    "), \
     (SELECT max(f.completed_at) FROM customers.follow_ups f \
      WHERE f.workspace_id = d.workspace_id AND f.deal_id = d.id AND f.deleted_at IS NULL))"
);

/// The entries from a form that nobody acted on, by when the action was recorded: a call may be noted with an earlier
/// hour. What was noted on the customer counts too. A follow-up always has a customer: with a deal, it is only of that deal.
const UNANSWERED: &str = concat!(
    " FROM customers.leads l \
     JOIN customers.lead_submissions s ON s.workspace_id = l.workspace_id AND s.lead_id = l.id \
     JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
     WHERE l.workspace_id = d.workspace_id AND l.deal_id = d.id AND l.deleted_at IS NULL \
     AND c.deleted_at IS NULL AND c.transferred_at IS NULL \
     AND NOT EXISTS (SELECT 1 FROM customers.activities a WHERE a.workspace_id = l.workspace_id \
      AND (a.deal_id = l.deal_id OR a.contact_id = l.contact_id) AND a.deleted_at IS NULL \
      AND a.created_at > l.received_at AND ",
    movement!(),
    ") \
     AND NOT EXISTS (SELECT 1 FROM customers.follow_ups f WHERE f.workspace_id = l.workspace_id \
      AND (f.deal_id = l.deal_id OR (f.deal_id IS NULL AND f.contact_id = l.contact_id)) AND f.deleted_at IS NULL \
      AND (f.created_at > l.received_at OR f.completed_at > l.received_at))"
);

pub(super) const IS_OPEN: &str = "(d.closed_on IS NULL AND d.loss_reason IS NULL)";

pub struct PostgresDealQuery {
    pool: PgPool,
    properties: Arc<dyn OwnedProperties>,
    property_lock: Arc<dyn PropertyLock>,
}

impl PostgresDealQuery {
    pub fn new(
        pool: PgPool,
        properties: Arc<dyn OwnedProperties>,
        property_lock: Arc<dyn PropertyLock>,
    ) -> Self {
        Self {
            pool,
            properties,
            property_lock,
        }
    }
}

#[derive(Deserialize)]
struct LabelRow {
    id: Uuid,
    name: String,
    color: String,
}

#[derive(sqlx::FromRow)]
struct CardRow {
    id: Uuid,
    version: i64,
    stage_id: Uuid,
    stage_kind: String,
    funnel: String,
    contact_id: Uuid,
    customer_name: String,
    property_title: Option<String>,
    floor_plan_id: Option<Uuid>,
    value_cents: Option<i64>,
    closing_id: Option<Uuid>,
    closed_on: Option<Date>,
    loss_reason: Option<String>,
    due_on: Option<Date>,
    labels: Json<Vec<LabelRow>>,
    next_id: Option<Uuid>,
    next_action: Option<String>,
    next_due_on: Option<Date>,
    next_due_time: Option<Time>,
    assignees: Vec<Uuid>,
    checklist_done: i64,
    checklist_total: i64,
    possible_duplicate: bool,
    held_until: Option<Date>,
    contact_role: Option<String>,
    waiting_name: Option<String>,
    waiting_since: Option<OffsetDateTime>,
    last_movement_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl TryFrom<CardRow> for DealCard {
    type Error = UseCaseError;

    fn try_from(row: CardRow) -> Result<Self, Self::Error> {
        let next_action = match (row.next_id, row.next_action, row.next_due_on) {
            (Some(id), Some(action), Some(due_on)) => Some(NextAction {
                id,
                action,
                due_on,
                due_time: row.next_due_time,
            }),
            _ => None,
        };
        Ok(DealCard {
            id: row.id,
            version: row.version,
            stage_id: row.stage_id,
            stage_kind: stored("stages.kind", StageKind::parse(&row.stage_kind))?,
            funnel: stored("stages.funnel", FunnelKind::parse(&row.funnel))?,
            contact_id: row.contact_id,
            customer_name: row.customer_name,
            property_title: row.property_title,
            floor_plan_id: row.floor_plan_id,
            value_cents: row.value_cents,
            ending: deals::ending(row.closing_id, row.closed_on, row.loss_reason.as_deref())?,
            due_on: row.due_on,
            labels: row
                .labels
                .0
                .into_iter()
                .map(|label| CardLabel {
                    id: label.id,
                    name: label.name,
                    color: label.color,
                })
                .collect(),
            next_action,
            assignees: row.assignees,
            checklist_done: row.checklist_done,
            checklist_total: row.checklist_total,
            possible_duplicate: row.possible_duplicate,
            held_until: row.held_until,
            contact_role: row
                .contact_role
                .map(|role| stored("deal_parties.role", PartyRole::parse(&role)))
                .transpose()?,
            waiting_name: row.waiting_name,
            waiting_since: row.waiting_since,
            last_movement_at: row.last_movement_at,
            updated_at: row.updated_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct PartyRow {
    has_full_access: bool,
    id: Uuid,
    transferred_at: Option<OffsetDateTime>,
    name: String,
    whatsapp: Option<String>,
    version: i64,
    first_contact_on: Date,
    contact_type: String,
    document_type: Option<String>,
    has_rg: bool,
    zip_code: Option<String>,
    street: Option<String>,
    street_number: Option<String>,
    complement: Option<String>,
    district: Option<String>,
    city: Option<String>,
    state: Option<String>,
}

impl PartyRow {
    fn into_detail(self, party: DealParty) -> Result<PartyDetail, UseCaseError> {
        Ok(PartyDetail {
            party,
            has_full_access: self.has_full_access,
            name: self.name,
            whatsapp: self.whatsapp.map(WhatsApp::restore),
            left_on: self.transferred_at.map(clock::business_date),
            version: self.version,
            first_contact_on: self.first_contact_on,
            identity: PartyIdentity {
                contact_type: stored(
                    "contacts.contact_type",
                    ContactType::parse(&self.contact_type),
                )?,
                document_type: self
                    .document_type
                    .map(|value| stored("contacts.document_type", DocumentType::parse(&value)))
                    .transpose()?,
                has_rg: self.has_rg,
                address: Address {
                    zip_code: self.zip_code,
                    street: self.street,
                    number: self.street_number,
                    complement: self.complement,
                    district: self.district,
                    city: self.city,
                    state: self.state,
                },
            },
        })
    }
}

pub(super) fn push_matching(query: &mut QueryBuilder<Postgres>, scope: Scope, filter: &DealFilter) {
    query
        .push(" FROM customers.deals d WHERE d.deleted_at IS NULL AND d.workspace_id = ")
        .push_bind(scope.workspace_id());
    push_sees_deal(query, scope);
    match &filter.assignee {
        None => {}
        Some(AssigneeFilter::NoMatch) => {
            query.push(" AND false");
        }
        Some(AssigneeFilter::User(user_id)) => {
            push_assigned_to(query, *user_id);
        }
        Some(AssigneeFilter::NobodyOf(user_ids)) => {
            query
                .push(
                    " AND NOT EXISTS (SELECT 1 FROM customers.deal_assignees a \
                     WHERE a.workspace_id = d.workspace_id AND a.deal_id = d.id AND a.user_id = ANY (",
                )
                .push_bind(user_ids.clone())
                .push("))");
        }
    }
    if let Some(label_id) = filter.label_id {
        query
            .push(
                " AND EXISTS (SELECT 1 FROM customers.deal_labels dl \
                 JOIN customers.labels l ON l.workspace_id = dl.workspace_id AND l.id = dl.label_id \
                 WHERE dl.workspace_id = d.workspace_id AND dl.deal_id = d.id \
                 AND l.deleted_at IS NULL AND l.id = ",
            )
            .push_bind(label_id)
            .push(")");
    }
    match filter.source {
        None => {}
        Some(SourceFilter::Is(source)) => {
            query
                .push(
                    " AND EXISTS (SELECT 1 FROM customers.leads l \
                     WHERE l.workspace_id = d.workspace_id AND l.deal_id = d.id \
                     AND l.deleted_at IS NULL AND l.source = ",
                )
                .push_bind(source.as_str())
                .push(")");
        }
        Some(SourceFilter::NotInformed) => {
            query.push(
                " AND NOT EXISTS (SELECT 1 FROM customers.leads l \
                 WHERE l.workspace_id = d.workspace_id AND l.deal_id = d.id \
                 AND l.deleted_at IS NULL AND l.source IS NOT NULL)",
            );
        }
    }
    if let Some(property) = &filter.property {
        query
            .push(
                " AND strpos(customers.search_key(concat_ws(' ', d.property_title, d.development, \
                 d.floor_plan, d.property_type)), customers.search_key(",
            )
            .push_bind(property.clone())
            .push(")) > 0");
    }
    if let Some(customer) = &filter.customer {
        query
            .push(
                " AND EXISTS (SELECT 1 FROM customers.deal_parties p \
                 JOIN customers.contacts c ON c.workspace_id = p.workspace_id AND c.id = p.contact_id \
                 WHERE p.workspace_id = d.workspace_id AND p.deal_id = d.id \
                 AND (c.transferred_at IS NULL OR ",
            )
            .push(names_who_left("d.closed_on IS NOT NULL", scope))
            .push(") AND strpos(c.name_key, customers.search_key(")
            .push_bind(customer.clone())
            .push(")) > 0)");
    }
    if let Some(contact_id) = filter.contact_id {
        query
            .push(
                " AND EXISTS (SELECT 1 FROM customers.deal_parties p \
                 WHERE p.workspace_id = d.workspace_id AND p.deal_id = d.id AND p.contact_id = ",
            )
            .push_bind(contact_id)
            .push(")");
    }
    if let Some(property_id) = filter.property_id {
        query.push(" AND d.property_id = ").push_bind(property_id);
    }
    if let Some(development_id) = filter.development_id {
        query
            .push(" AND d.development_id = ")
            .push_bind(development_id);
    }
    if let Some(stage_id) = filter.stage_id {
        query.push(" AND d.stage_id = ").push_bind(stage_id);
    }
    if let Some(funnel) = filter.funnel {
        query
            .push(
                " AND EXISTS (SELECT 1 FROM customers.stages s \
                 WHERE s.workspace_id = d.workspace_id AND s.id = d.stage_id AND s.funnel = ",
            )
            .push_bind(funnel.as_str())
            .push(")");
    }
    if let Some(stopped_since) = filter.stopped_since {
        query
            .push(
                " AND EXISTS (SELECT 1 FROM customers.stages s \
                 WHERE s.workspace_id = d.workspace_id AND s.id = d.stage_id \
                 AND s.kind IN ('new', 'open', 'documentation')) AND ",
            )
            .push(LAST_MOVEMENT)
            .push(" <= ")
            .push_bind(stopped_since);
    }
    if let Some(new_since) = filter.new_since {
        query
            .push(" AND ")
            .push(IS_OPEN)
            .push(" AND EXISTS (SELECT 1")
            .push(UNANSWERED)
            .push(" AND l.received_at > ")
            .push_bind(new_since)
            .push(")");
    }
}

async fn cards(
    conn: &mut PgConnection,
    scope: Scope,
    ids: &[Uuid],
    filter: &DealFilter,
) -> Result<Vec<DealCard>, UseCaseError> {
    let [waiting_name, waiting_since] = match filter.new_since {
        Some(_) => ["c.name", "l.received_at"].map(|column| {
            format!("(SELECT {column}{UNANSWERED} ORDER BY l.received_at, l.id LIMIT 1)")
        }),
        None => ["NULL::text", "NULL::timestamptz"].map(String::from),
    };
    let main_name = shown_name("c", "d.closed_on IS NOT NULL", scope);
    let sql = format!(
        "SELECT d.id, d.version, d.stage_id, s.kind AS stage_kind, s.funnel, main.contact_id, \
         main.name AS customer_name, d.property_title, d.floor_plan_id, d.value_cents, d.closing_id, d.closed_on, d.loss_reason, d.due_on, \
         (SELECT coalesce(jsonb_agg(jsonb_build_object('id', l.id, 'name', l.name, 'color', l.color) \
          ORDER BY l.name_key, l.id), '[]') FROM customers.deal_labels dl \
          JOIN customers.labels l ON l.workspace_id = dl.workspace_id AND l.id = dl.label_id \
          WHERE dl.workspace_id = d.workspace_id AND dl.deal_id = d.id AND l.deleted_at IS NULL) AS labels, \
         next.id AS next_id, next.action AS next_action, next.due_on AS next_due_on, \
         next.due_time AS next_due_time, \
         ARRAY(SELECT a.user_id FROM customers.deal_assignees a \
               WHERE a.workspace_id = d.workspace_id AND a.deal_id = d.id ORDER BY a.position) AS assignees, \
         checklist.done AS checklist_done, checklist.total AS checklist_total, \
         d.possible_duplicate AND NOT main.has_left AS possible_duplicate, \
         (SELECT min(h.held_until) FROM customers.departure_deals h WHERE h.workspace_id = d.workspace_id \
          AND h.deal_id = d.id AND h.status = 'held') AS held_until, \
         (SELECT p.role FROM customers.deal_parties p WHERE p.workspace_id = d.workspace_id \
          AND p.deal_id = d.id AND p.contact_id = $3) AS contact_role, \
         {waiting_name} AS waiting_name, {waiting_since} AS waiting_since, \
         {LAST_MOVEMENT} AS last_movement_at, d.updated_at \
         FROM unnest($2::uuid[]) WITH ORDINALITY AS picked (id, place) \
         JOIN customers.deals d ON d.id = picked.id AND d.workspace_id = $1 AND d.deleted_at IS NULL \
         JOIN customers.stages s ON s.workspace_id = d.workspace_id AND s.id = d.stage_id \
         CROSS JOIN LATERAL (SELECT p.contact_id, c.transferred_at IS NOT NULL AS has_left, {main_name} AS name FROM customers.deal_parties p \
          JOIN customers.contacts c ON c.workspace_id = p.workspace_id AND c.id = p.contact_id \
          WHERE p.workspace_id = d.workspace_id AND p.deal_id = d.id \
          ORDER BY CASE p.role WHEN 'buyer' THEN 0 WHEN 'seller' THEN 1 ELSE 2 END, p.position LIMIT 1) main \
         LEFT JOIN LATERAL (SELECT f.id, f.action, f.due_on, f.due_time FROM customers.follow_ups f \
          WHERE f.workspace_id = d.workspace_id AND f.deal_id = d.id AND f.completed_at IS NULL \
          AND f.deleted_at IS NULL ORDER BY f.due_on, f.due_time, f.id LIMIT 1) next ON true \
         CROSS JOIN LATERAL (SELECT count(*) FILTER (WHERE i.done) AS done, count(*) AS total \
          FROM customers.deal_checklist_items i WHERE i.workspace_id = d.workspace_id \
          AND i.deal_id = d.id AND i.deleted_at IS NULL) checklist \
         ORDER BY picked.place"
    );
    sqlx::query_as::<_, CardRow>(sqlx::AssertSqlSafe(sql))
        .bind(scope.workspace_id())
        .bind(ids)
        .bind(filter.contact_id)
        .fetch_all(conn)
        .await?
        .into_iter()
        .map(|row| {
            let card = DealCard::try_from(row)?;
            Ok(DealCard {
                possible_duplicate: card.possible_duplicate && scope.only_member().is_none(),
                ..card
            })
        })
        .collect()
}

#[async_trait]
impl DealQuery for PostgresDealQuery {
    async fn board(
        &self,
        scope: Scope,
        filter: &DealFilter,
        cards_per_stage: i64,
    ) -> Result<Vec<BoardPage>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let mut query = QueryBuilder::new(
            "SELECT id, stage_id, total FROM (SELECT d.id, d.stage_id, \
             count(*) OVER (PARTITION BY d.stage_id) AS total, \
             row_number() OVER (PARTITION BY d.stage_id ORDER BY d.position) AS place",
        );
        push_matching(&mut query, scope, filter);
        query
            .push(") AS matching WHERE place <= ")
            .push_bind(cards_per_stage)
            .push(" ORDER BY stage_id, place");
        let picked: Vec<(Uuid, Uuid, i64)> = query.build_query_as().fetch_all(&mut *conn).await?;

        let ids: Vec<Uuid> = picked.iter().map(|(id, _, _)| *id).collect();
        let mut by_id: HashMap<Uuid, DealCard> =
            cards(&mut conn, scope, &ids, &DealFilter::default())
                .await?
                .into_iter()
                .map(|card| (card.id, card))
                .collect();
        let mut pages: Vec<BoardPage> = Vec::new();
        for (id, stage_id, total) in picked {
            if pages.last().is_none_or(|page| page.stage_id != stage_id) {
                pages.push(BoardPage {
                    stage_id,
                    total: total.unsigned_abs(),
                    cards: Vec::new(),
                });
            }
            if let Some(page) = pages.last_mut() {
                page.cards.extend(by_id.remove(&id));
            }
        }
        Ok(pages)
    }

    async fn list(
        &self,
        scope: Scope,
        filter: &DealFilter,
        sort: DealSort,
        page: PageRequest,
    ) -> Result<(Vec<DealCard>, DealTotals), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let mut count = QueryBuilder::new(format!(
            "SELECT count(*), count(*) FILTER (WHERE {IS_OPEN}), count(d.closed_on)"
        ));
        push_matching(&mut count, scope, filter);
        let (total, open, closed): (i64, i64, i64) =
            count.build_query_as().fetch_one(&mut *conn).await?;
        let totals = DealTotals {
            total: total.unsigned_abs(),
            open: open.unsigned_abs(),
            closed: closed.unsigned_abs(),
        };

        let mut query = QueryBuilder::new("SELECT d.id");
        push_matching(&mut query, scope, filter);
        query.push(" ORDER BY ");
        match sort {
            DealSort::LastChange => query.push("d.updated_at DESC, d.id DESC"),
            DealSort::HighestValue => query.push("d.value_cents DESC NULLS LAST, d.id DESC"),
            DealSort::LowestValue => query.push("d.value_cents NULLS LAST, d.id"),
            DealSort::DueDate => query.push("d.due_on NULLS LAST, d.id"),
            DealSort::Board => query.push("d.position, d.id"),
            DealSort::LongestStopped => query.push(LAST_MOVEMENT).push(", d.id"),
            DealSort::LongestWaiting => query
                .push("(SELECT min(l.received_at)")
                .push(UNANSWERED)
                .push(") NULLS LAST, d.id"),
            DealSort::OpenFirst => query
                .push(IS_OPEN)
                .push(" DESC, d.updated_at DESC, d.id DESC"),
        };
        query
            .push(" LIMIT ")
            .push_bind(page.limit())
            .push(" OFFSET ")
            .push_bind(page.offset());
        let ids: Vec<Uuid> = query.build_query_scalar().fetch_all(&mut *conn).await?;
        let cards = cards(&mut conn, scope, &ids, filter).await?;
        Ok((cards, totals))
    }

    async fn detail(&self, scope: Scope, id: Uuid) -> Result<Option<DealDetail>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut conn = self.pool.acquire().await?;
        let Some(deal) = deals::find(&mut conn, scope, id).await? else {
            return Ok(None);
        };
        let alone = DealFilter::default();
        let Some(card) = cards(&mut conn, scope, &[id], &alone).await?.pop() else {
            return Ok(None);
        };
        let contact_ids: Vec<Uuid> = deal
            .data()
            .parties
            .iter()
            .map(|party| party.contact_id)
            .collect();
        let is_closed = deal.closing().is_some();
        let sees = sees_contact("contacts", 3);
        let name = shown_name("contacts", &is_closed.to_string(), scope);
        let people: Vec<PartyRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT coalesce({sees}, false) AS has_full_access, id, transferred_at, {name} AS name, \
             CASE WHEN transferred_at IS NULL THEN whatsapp END AS whatsapp, version, first_contact_on, contact_type, document_type, \
             rg IS NOT NULL AS has_rg, zip_code, street, street_number, complement, district, city, state \
             FROM customers.contacts WHERE workspace_id = $1 AND id = ANY ($2)"
        )))
        .bind(workspace_id)
        .bind(contact_ids)
        .bind(scope.only_member())
        .fetch_all(&mut *conn)
        .await?;
        let is_named = is_closed && scope.only_member().is_none();
        let hidden: Vec<Uuid> = people
            .iter()
            .filter(|row| row.transferred_at.is_some() && !is_named)
            .map(|row| row.id)
            .collect();
        let mut people: HashMap<Uuid, PartyRow> =
            people.into_iter().map(|row| (row.id, row)).collect();
        let parties = deal
            .data()
            .parties
            .iter()
            .filter_map(|party| {
                let row = people.remove(&party.contact_id)?;
                Some(row.into_detail(*party))
            })
            .collect::<Result<_, _>>()?;
        let created_at = sqlx::query_scalar(
            "SELECT created_at FROM customers.deals WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
        // What the person wrote when they arrived is theirs, as the name is.
        let mut leads = leads::list_by_deal(&mut conn, workspace_id, id).await?;
        leads.retain(|lead| !hidden.contains(&lead.data().contact_id));
        let manager = scope.agency_member().filter(|who| who.is_manager);
        let erasure_request_ids: Vec<Uuid> = match manager {
            Some(who) if deal.data().ending.is_none() => {
                // The owner of the property may not be in the deal, and closing it holds them too.
                let owner_ids = match deal.data().property.id {
                    Some(property_id) => {
                        let lock = &self.property_lock;
                        lock.owners(&mut conn, scope.workspace_id(), property_id)
                            .await?
                    }
                    None => Vec::new(),
                };
                sqlx::query_scalar(
                    "SELECT r.id FROM customers.erasure_requests r \
                     WHERE r.workspace_id = $1 AND (r.contact_id = ANY ($4) \
                     OR EXISTS (SELECT FROM customers.deal_parties p WHERE p.workspace_id = r.workspace_id \
                     AND p.contact_id = r.contact_id AND p.deal_id = $2)) \
                     AND r.status = 'open' AND r.closing_refused_at IS NULL AND r.broker_member_id <> $3 ORDER BY r.id",
                )
                .bind(workspace_id)
                .bind(id)
                .bind(who.id)
                .bind(owner_ids)
                .fetch_all(&mut *conn)
                .await?
            }
            _ => Vec::new(),
        };
        Ok(Some(DealDetail {
            deal,
            card,
            parties,
            leads,
            created_at,
            erasure_request_ids,
            hold: departure_hold::of_deal(&mut conn, self.properties.as_ref(), workspace_id, id)
                .await?,
        }))
    }
}

#[cfg(test)]
mod tests;
