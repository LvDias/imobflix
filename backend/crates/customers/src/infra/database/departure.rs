use std::collections::{HashMap, HashSet};

use shared_kernel::{Actor, Encryption, OutboxEvent, UseCaseError, clock, outbox};
use sqlx::PgConnection;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::owner_notices::Notice;
use super::ownership_requests::add_history;
use super::postgres_departure_repository::{MINE, deals_of_the_departure, files_of, read_snapshot};
use super::{activities, contacts, data_facts, membership, owner_notices, stored};
use crate::application::audit::{
    ContactAtDeparture, contact_assigned, contact_departed, deal_left_by, with_cancelled_request,
};
use crate::application::ports::Member;
use crate::application::repositories::traits::Leaver;
use crate::application::scope::Scope;
use crate::application::usecases::departure::preview::contestable;
use crate::application::usecases::departure::{Plan, version_of};
use crate::enterprise::entities::{
    Activity, ActivityContent, ActivityData, BlockAtDeparture, BlockFate, DataBlock, DealFate,
    HistoryChange, HoldFact, HoldReason, OwnerNoticeKind, RequestStatus,
    answered_after_leaving_until,
};
use crate::enterprise::value_objects::Ownership;

pub struct Leaving<'a> {
    /// Who ends the membership: the person, or a manager.
    pub actor: &'a Actor,
    pub member: &'a Member,
    /// Of the rule this person accepted last.
    pub hold_days: Option<i64>,
    /// Of the preview the actor confirmed.
    pub version: &'a str,
}

struct Field {
    contact_id: Uuid,
    block: DataBlock,
    changed_on: Option<Date>,
    value: Option<Vec<u8>>,
}

/// The locks of a departure in `customers`. The caller takes them before the ones of `auth`: who
/// answers about a closed deal holds the customer and only then the members (ADR 0003).
pub async fn hold_for_departure(
    conn: &mut PgConnection,
    actor: &Actor,
    member: &Member,
) -> Result<(), UseCaseError> {
    let author = actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
    let workspace_id = actor.workspace_id();
    let leaver = Leaver::from(member);
    membership::hold_for_departure(conn, workspace_id, leaver.member_id, author).await?;
    lock_records(conn, workspace_id, leaver).await
}

/// The part of `customers` in a departure, in the transaction that also ends the membership
/// (ADR 0003), after `hold_for_departure`. Nothing is copied here: it hides what goes and writes
/// down what it was.
pub async fn depart(
    conn: &mut PgConnection,
    encryption: &Encryption,
    leaving: Leaving<'_>,
) -> Result<(), UseCaseError> {
    let Leaving {
        actor,
        member,
        hold_days,
        version,
    } = leaving;
    let author = actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
    let workspace_id = actor.workspace_id();
    let leaver = Leaver::from(member);
    let now = clock::now();
    let today = clock::business_date(now);
    let confirmed = read_snapshot(conn, actor.into(), leaver, None).await?;
    if version_of(&confirmed, hold_days, today) != version {
        return Err(UseCaseError::Conflict("departure".into()));
    }
    // Only by a write outside the API: nobody but the owner, who never leaves, enters without it.
    let hold_days = hold_days.ok_or_else(|| {
        UseCaseError::Refused("Falta o aceite da regra da imobiliária, que dá o prazo.".into())
    })?;
    // Who removes someone may see more than they do: what goes is what they could open.
    let own = Scope::of_member(workspace_id, member);
    let plan = Plan::new(read_snapshot(conn, own, leaver, None).await?, today);
    let mine: Vec<Uuid> = plan.mine().map(|contact| contact.id).collect();
    let (held, going): (Vec<Uuid>, Vec<Uuid>) = mine.iter().partition(|id| plan.held.contains(*id));
    let fields = fields_of(conn, encryption, workspace_id, leaver, &mine, &held, today).await?;
    let files: Vec<(Uuid, Uuid)> = files_of(conn, own, leaver, &mine)
        .await?
        .into_iter()
        .filter(|(_, file)| file.at_departure.stays().is_none())
        .map(|(contact_id, file)| (contact_id, file.id))
        .collect();

    let departure_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, \
         left_at, hold_days) VALUES ($1, $2, $3, $4, $5, $6, $7::int8::int2)",
    )
    .bind(departure_id)
    .bind(workspace_id)
    .bind(leaver.member_id)
    .bind(leaver.user_id)
    .bind(author)
    .bind(now)
    .bind(hold_days)
    .execute(&mut *conn)
    .await?;
    let departure = (workspace_id, departure_id);
    insert_contacts(conn, departure, &mine, &going, now).await?;
    insert_fields(conn, departure, &fields).await?;
    insert_files(conn, departure, &files).await?;
    insert_follow_ups(conn, departure, leaver, &mine).await?;
    let held_until = today + Duration::days(hold_days);
    let left_deals = insert_deals(conn, departure, &plan, held_until).await?;
    insert_settlements(conn, departure, &plan, today).await?;

    for (sql, ids) in [
        (
            "UPDATE customers.contacts SET transferred_at = $3, version = version + 1, updated_at = $3 \
             WHERE workspace_id = $1 AND id = ANY ($2)",
            &going,
        ),
        (
            "UPDATE customers.deals SET transferred_at = $3, version = version + 1, updated_at = $3 \
             WHERE workspace_id = $1 AND id = ANY ($2)",
            &left_deals,
        ),
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(ids)
            .bind(now)
            .execute(&mut *conn)
            .await?;
    }
    let mut events = end_assignments(conn, actor, leaver, &left_deals, &mine, now).await?;
    let cancelled = cancel_ownership_requests(conn, workspace_id, leaver.member_id, now).await?;
    end_notices(conn, workspace_id, leaver.member_id).await?;
    give_time_to_answer(conn, workspace_id, leaver.member_id, &held, today).await?;

    let mut listed: HashMap<Uuid, ContactAtDeparture<'_>> = mine
        .iter()
        .map(|id| {
            let contact = ContactAtDeparture {
                contact_id: *id,
                is_held: plan.held.contains(id),
                fields: Vec::new(),
                document_ids: Vec::new(),
                deal_ids: Vec::new(),
            };
            (*id, contact)
        })
        .collect();
    for field in &fields {
        if let Some(contact) = listed.get_mut(&field.contact_id) {
            contact.fields.push(field.block.as_str());
        }
    }
    for (contact_id, document_id) in &files {
        if let Some(contact) = listed.get_mut(contact_id) {
            contact.document_ids.push(*document_id);
        }
    }
    for (deal, fate) in &plan.deals {
        if *fate == DealFate::Goes {
            for contact_id in &deal.contact_ids {
                if let Some(contact) = listed.get_mut(contact_id) {
                    contact.deal_ids.push(deal.id);
                }
            }
        }
    }
    for id in &mine {
        let event = contact_departed(actor, &listed[id])?;
        let is_cancelled = cancelled.contains(id);
        events.push(if is_cancelled {
            with_cancelled_request(event)
        } else {
            event
        });
    }
    outbox::publish_all(conn, &events).await
}

/// The order of every other write: the customers, the stages and then the deals, each by id. Who
/// moves a card holds the stage before its deals, so the two never wait for each other.
async fn lock_records(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    leaver: Leaver,
) -> Result<(), UseCaseError> {
    let deals = deals_of_the_departure();
    for sql in [
        format!(
            "SELECT FROM customers.contacts c WHERE c.workspace_id = $1 AND $3::uuid IS NOT NULL \
             AND (({MINE}) OR c.assignee_member_id = $2 OR c.id IN ( \
             SELECT r.contact_id FROM customers.ownership_requests r WHERE r.workspace_id = $1 \
             AND r.status = 'open' AND $2 IN (r.from_member_id, r.to_member_id)) OR c.id IN ( \
             SELECT r.contact_id FROM customers.erasure_requests r WHERE r.workspace_id = $1 \
             AND r.status = 'open' AND r.broker_member_id = $2)) \
             ORDER BY c.id FOR NO KEY UPDATE"
        ),
        "SELECT FROM customers.stages WHERE workspace_id = $1 AND $2::uuid IS NOT NULL \
         AND $3::uuid IS NOT NULL ORDER BY id FOR SHARE"
            .into(),
        format!("SELECT FROM customers.deals d WHERE {deals} ORDER BY d.id FOR NO KEY UPDATE"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(leaver.member_id)
            .bind(leaver.user_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// A value is stored only when the one of the customer will not serve: the agency changed it a
/// short time ago, or may still change it during the hold.
async fn fields_of(
    conn: &mut PgConnection,
    encryption: &Encryption,
    workspace_id: Uuid,
    leaver: Leaver,
    mine: &[Uuid],
    held: &[Uuid],
    today: Date,
) -> Result<Vec<Field>, UseCaseError> {
    type Row = (
        Uuid,
        String,
        bool,
        bool,
        Option<OffsetDateTime>,
        Option<Vec<u8>>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT c.id, b.block, b.has_value, f.contact_id IS NOT NULL, f.replaced_at, f.kept_value \
         FROM customers.contacts c CROSS JOIN LATERAL (VALUES \
         ('name', true), ('whatsapp', true), ('email', c.email IS NOT NULL), \
         ('document', c.document IS NOT NULL), ('rg', num_nonnulls(c.rg, c.rg_issuer) > 0), \
         ('address', num_nonnulls(c.zip_code, c.street, c.street_number, c.complement, c.district, \
          c.city, c.state) > 0), \
         ('birth_date', c.birth_date IS NOT NULL), ('marital_status', c.marital_status IS NOT NULL), \
         ('profession', c.profession IS NOT NULL)) AS b (block, has_value) \
         LEFT JOIN customers.contact_data_facts f ON f.workspace_id = c.workspace_id \
         AND f.contact_id = c.id AND f.block = b.block AND f.member_id = $2 \
         WHERE c.workspace_id = $1 AND c.id = ANY ($3) AND (b.has_value OR f.kept_value IS NOT NULL) \
         ORDER BY c.id, b.block",
    )
    .bind(workspace_id)
    .bind(leaver.member_id)
    .bind(mine)
    .fetch_all(&mut *conn)
    .await?;
    let mut current = HashMap::new();
    for id in held {
        let everything = Scope::everything_in(workspace_id);
        let contact = contacts::find(conn, encryption, everything, *id).await?;
        current.insert(*id, contact.ok_or(UseCaseError::NotFound("contact"))?);
    }
    let mut fields = Vec::new();
    for (contact_id, block, has_value, has_fact, replaced_at, kept_value) in rows {
        let block = stored("contact_data_facts.block", DataBlock::parse(&block))?;
        let at_departure = BlockAtDeparture {
            block,
            has_fact,
            replaced_at,
            has_kept_value: kept_value.is_some(),
        };
        let (changed_on, value) = match at_departure.fate(today) {
            BlockFate::Stays(_) => continue,
            // Emptied by the agency long ago: there is nothing left to take.
            BlockFate::Goes { .. } if !has_value => continue,
            BlockFate::GoesAsTheBrokerRecorded { changed_on } => (Some(changed_on), kept_value),
            BlockFate::Goes { changed_on } => {
                let value = current
                    .get(&contact_id)
                    .and_then(|contact| block.value_in(contact.data()))
                    .map(|value| data_facts::encrypted(encryption, contact_id, block, &value))
                    .transpose()?;
                (changed_on, value)
            }
        };
        fields.push(Field {
            contact_id,
            block,
            changed_on,
            value,
        });
    }
    Ok(fields)
}

type Departure = (Uuid, Uuid);

async fn insert_contacts(
    conn: &mut PgConnection,
    (workspace_id, departure_id): Departure,
    mine: &[Uuid],
    going: &[Uuid],
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at) \
         SELECT $1, $2, id, CASE WHEN id = ANY ($4) THEN $5::timestamptz END FROM unnest($3::uuid[]) AS id",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(mine)
    .bind(going)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

async fn insert_fields(
    conn: &mut PgConnection,
    (workspace_id, departure_id): Departure,
    fields: &[Field],
) -> Result<(), UseCaseError> {
    let contact_ids: Vec<Uuid> = fields.iter().map(|field| field.contact_id).collect();
    let blocks: Vec<&str> = fields.iter().map(|field| field.block.as_str()).collect();
    let changed_on: Vec<Option<Date>> = fields.iter().map(|field| field.changed_on).collect();
    let values: Vec<Option<&[u8]>> = fields.iter().map(|field| field.value.as_deref()).collect();
    sqlx::query(
        "INSERT INTO customers.departure_fields (workspace_id, departure_id, contact_id, block, changed_on, value) \
         SELECT $1, $2, * FROM unnest($3::uuid[], $4::text[], $5::date[], $6::bytea[])",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(contact_ids)
    .bind(blocks)
    .bind(changed_on)
    .bind(values)
    .execute(conn)
    .await?;
    Ok(())
}

async fn insert_files(
    conn: &mut PgConnection,
    (workspace_id, departure_id): Departure,
    files: &[(Uuid, Uuid)],
) -> Result<(), UseCaseError> {
    let (contact_ids, document_ids): (Vec<Uuid>, Vec<Uuid>) = files.iter().copied().unzip();
    sqlx::query(
        "INSERT INTO customers.departure_files (workspace_id, departure_id, contact_id, document_id) \
         SELECT $1, $2, * FROM unnest($3::uuid[], $4::uuid[])",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(contact_ids)
    .bind(document_ids)
    .execute(conn)
    .await?;
    Ok(())
}

async fn insert_follow_ups(
    conn: &mut PgConnection,
    (workspace_id, departure_id): Departure,
    leaver: Leaver,
    mine: &[Uuid],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.departure_follow_ups (workspace_id, departure_id, follow_up_id) \
         SELECT $1, $2, id FROM customers.follow_ups WHERE workspace_id = $1 AND assignee_id = $3 \
         AND contact_id = ANY ($4) AND deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(departure_id)
    .bind(leaver.user_id)
    .bind(mine)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns the ones that leave the agency now.
async fn insert_deals(
    conn: &mut PgConnection,
    (workspace_id, departure_id): Departure,
    plan: &Plan,
    held_until: Date,
) -> Result<Vec<Uuid>, UseCaseError> {
    let none: &[HoldFact] = &[];
    let mut left = Vec::new();
    for (deal, fate) in &plan.deals {
        let (status, facts) = match fate {
            DealFate::Goes => {
                left.push(deal.id);
                ("left", none)
            }
            DealFate::Held(facts) => ("held", &facts[..]),
            DealFate::StaysClosed if deal.is_attended || !deal.contact_ids.is_empty() => {
                ("closed", none)
            }
            DealFate::StaysClosed | DealFate::StaysOfTheAgency | DealFate::Removed => continue,
        };
        let is_held_by = |reason| facts.iter().any(|fact| fact.reason == reason);
        sqlx::query(
            "INSERT INTO customers.departure_deals (workspace_id, departure_id, deal_id, status, \
             was_seen, held_by_proposal, held_by_documentation, held_until, follows_the_broker) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(workspace_id)
        .bind(departure_id)
        .bind(deal.id)
        .bind(status)
        .bind(deal.is_seen)
        .bind(is_held_by(HoldReason::Proposal))
        .bind(is_held_by(HoldReason::Documentation))
        .bind((status == "held").then_some(held_until))
        .bind(deal.at_departure.is_main_customer_of_the_broker)
        .execute(&mut *conn)
        .await?;
    }
    Ok(left)
}

/// What takes a commission, whoever the customer is of, and what the person may contest.
async fn insert_settlements(
    conn: &mut PgConnection,
    (workspace_id, departure_id): Departure,
    plan: &Plan,
    today: Date,
) -> Result<(), UseCaseError> {
    for (deal, fate) in &plan.deals {
        let is_held = matches!(fate, DealFate::Held(_));
        let at_departure = &deal.at_departure;
        let is_in_progress = at_departure.stage.is_open() && !at_departure.is_removed;
        let takes_commission = is_held || (deal.is_attended && is_in_progress);
        let contest = Some(deal)
            .filter(|_| !is_held)
            .and_then(|deal| contestable(deal, today));
        if !takes_commission && contest.is_none() {
            continue;
        }
        sqlx::query(
            "INSERT INTO customers.departure_settlements (workspace_id, departure_id, deal_id, \
             property_title, was_seen, takes_commission, contestable_as, contestable_on) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(workspace_id)
        .bind(departure_id)
        .bind(deal.id)
        .bind(&deal.property_title)
        .bind(deal.is_seen)
        .bind(takes_commission)
        .bind(contest.as_ref().map(|contest| contest.reason.as_str()))
        .bind(contest.as_ref().map(|contest| contest.happened_on))
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// A person who comes back has a new membership, but is the same user: nothing may still name them.
async fn end_assignments(
    conn: &mut PgConnection,
    actor: &Actor,
    leaver: Leaver,
    left_deals: &[Uuid],
    mine: &[Uuid],
    now: OffsetDateTime,
) -> Result<Vec<OutboxEvent>, UseCaseError> {
    let workspace_id = actor.workspace_id();
    let mut events = Vec::new();
    let contact_ids: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE customers.contacts SET assignee_member_id = NULL, version = version + 1, updated_at = $3 \
         WHERE workspace_id = $1 AND assignee_member_id = $2 RETURNING id",
    )
    .bind(workspace_id)
    .bind(leaver.member_id)
    .bind(now)
    .fetch_all(&mut *conn)
    .await?;
    let mine: HashSet<&Uuid> = mine.iter().collect();
    for id in contact_ids.iter().filter(|id| !mine.contains(id)) {
        let (kind, notice) = (OwnerNoticeKind::ContactAssigned, Notice::default());
        if owner_notices::tell_owner(conn, actor.into(), *id, kind, notice, now).await? {
            let change = HistoryChange::ContactAssigned { contact_id: *id };
            add_history(conn, workspace_id, Some(actor.user_id()), change).await?;
        }
        events.push(contact_assigned(actor, *id, Some(leaver.member_id), None)?);
    }

    let deal_ids: Vec<Uuid> = sqlx::query_scalar(
        "DELETE FROM customers.deal_assignees WHERE workspace_id = $1 AND user_id = $2 RETURNING deal_id",
    )
    .bind(workspace_id)
    .bind(leaver.user_id)
    .fetch_all(&mut *conn)
    .await?;
    let left: HashSet<&Uuid> = left_deals.iter().collect();
    let staying: Vec<Uuid> = deal_ids
        .into_iter()
        .filter(|id| !left.contains(id))
        .collect();
    sqlx::query(
        "UPDATE customers.deals SET version = version + 1, updated_at = $3 \
         WHERE workspace_id = $1 AND id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(&staying)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    for deal_id in staying {
        let data = ActivityData {
            author_id: Some(actor.user_id()),
            occurred_at: now,
            content: ActivityContent::History {
                deal_id: Some(deal_id),
                change: HistoryChange::AssigneeRemoved {
                    user_id: leaver.user_id,
                },
            },
        };
        activities::insert(conn, &Activity::new(workspace_id, data, now)?).await?;
        events.push(deal_left_by(actor, deal_id, leaver.user_id)?);
    }

    // A completed one keeps who did it: it opens nothing.
    sqlx::query(
        "UPDATE customers.follow_ups SET assignee_id = NULL, updated_at = $3 WHERE workspace_id = $1 \
         AND assignee_id = $2 AND completed_at IS NULL AND deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(leaver.user_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(events)
}

/// With no author, as in every cancellation of the system. Returns the customers of the requests.
async fn cancel_ownership_requests(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    member_id: Uuid,
    now: OffsetDateTime,
) -> Result<HashSet<Uuid>, UseCaseError> {
    let cancelled: Vec<(Uuid, bool)> = sqlx::query_as(
        "UPDATE customers.ownership_requests SET status = 'cancelled', answered_at = $3 \
         WHERE workspace_id = $1 AND status = 'open' AND $2 IN (from_member_id, to_member_id) \
         RETURNING contact_id, to_member_id IS NOT NULL",
    )
    .bind(workspace_id)
    .bind(member_id)
    .bind(now)
    .fetch_all(&mut *conn)
    .await?;
    for (contact_id, is_to_broker) in &cancelled {
        let to = if *is_to_broker {
            Ownership::Broker
        } else {
            Ownership::Agency
        };
        let change = HistoryChange::OwnershipAnswered {
            contact_id: *contact_id,
            to,
            status: RequestStatus::Cancelled,
        };
        add_history(conn, workspace_id, None, change).await?;
    }
    Ok(cancelled
        .into_iter()
        .map(|(contact_id, _)| contact_id)
        .collect())
}

/// The lists of a departure are what the broker confirmed: a merge would change them. One who left
/// is answered as a customer that does not exist, before this.
pub async fn refuse_held(
    conn: &mut PgConnection,
    scope: Scope,
    contact_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    let is_held: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM customers.departure_contacts \
         WHERE workspace_id = $1 AND contact_id = ANY ($2) AND left_at IS NULL)",
    )
    .bind(scope.workspace_id())
    .bind(contact_ids)
    .fetch_one(conn)
    .await?;
    if !is_held {
        return Ok(());
    }
    let message = if scope.only_member().is_none() {
        "Este cliente está em um negócio retido e não pode ser unido."
    } else {
        "Este cliente não pode ser unido agora."
    };
    Err(UseCaseError::Refused(message.into()))
}

/// The old values of the notices are erased: what goes comes from the lists of the departure.
async fn end_notices(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    member_id: Uuid,
) -> Result<(), UseCaseError> {
    for sql in [
        "UPDATE customers.owner_notices SET previous_value = NULL \
         WHERE workspace_id = $1 AND member_id = $2 AND previous_value IS NOT NULL",
        "DELETE FROM customers.owner_notice_emails \
         WHERE workspace_id = $1 AND member_id = $2 AND sent_at IS NULL",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(member_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// The transfer does not wait for a request of the person concerned, and the broker still answers
/// it, also about a customer already removed. The terms already running for the agency stay: a
/// contested request, the written request of a held customer, and the years a closed deal keeps
/// the data.
async fn give_time_to_answer(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    member_id: Uuid,
    held: &[Uuid],
    today: Date,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE customers.erasure_requests SET contest_until = $4 WHERE workspace_id = $1 \
         AND broker_member_id = $2 AND status = 'open' \
         AND contested_at IS NULL AND retained_until IS NULL \
         AND NOT (attached_at IS NOT NULL AND contact_id = ANY ($3))",
    )
    .bind(workspace_id)
    .bind(member_id)
    .bind(held)
    .bind(answered_after_leaving_until(today))
    .execute(conn)
    .await?;
    Ok(())
}
