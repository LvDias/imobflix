use std::collections::BTreeSet;

use shared_kernel::{UseCaseError, clock};
use sqlx::PgConnection;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::closing_owners;
use super::confirmed_erasures;
use super::departure_package::{self, finish_deals};
use super::hold_facts;
use super::owned_properties::OwnedProperties;
use super::owner_notices::tell_member;
use super::postgres_departure_repository::{PASSED_ON, people_of};
use super::property_searches;
use super::referrals;
use crate::application::repositories::traits::{DealUnit, Departed, Erased, ErasedProperties};
use crate::enterprise::entities::{DataBlock, OwnerNoticeKind};

const OPEN_ERASURE: &str =
    "Há um pedido aberto para apagar dados deste cliente. Espere o fim dele.";

pub const ONLY_PERSON: &str = "NOT EXISTS (SELECT 1 FROM customers.deal_parties o \
     JOIN customers.contacts c ON c.workspace_id = o.workspace_id AND c.id = o.contact_id \
     WHERE o.workspace_id = d.workspace_id AND o.deal_id = d.id AND o.contact_id <> $2 \
     AND c.anonymized_at IS NULL)";

/// A deal that goes with the customer when somebody asks: a removed one, or one without anybody else.
fn goes_with_them() -> String {
    format!("(d.deleted_at IS NOT NULL OR {ONLY_PERSON})")
}

const DEALS_OF_CONTACT: &str = "SELECT d.id FROM customers.deals d WHERE d.workspace_id = $1 \
     AND EXISTS (SELECT 1 FROM customers.deal_parties p \
     WHERE p.workspace_id = d.workspace_id AND p.deal_id = d.id AND p.contact_id = $2) \
     ORDER BY d.id";

/// Only to show: what decides to erase locks them.
pub async fn deals_of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(DEALS_OF_CONTACT)
        .bind(workspace_id)
        .bind(contact_id)
        .fetch_all(conn)
        .await?)
}

/// The units that the deals erased with the customer would leave today. Only to show or to compare.
pub async fn units_to_leave(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<DealUnit>, UseCaseError> {
    let going: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT d.id, d.unit_id FROM customers.deals d WHERE d.workspace_id = $1 \
         AND d.id IN ({DEALS_OF_CONTACT}) AND {}",
        goes_with_them()
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(&mut *conn)
    .await?;
    let deal_ids: Vec<Uuid> = going.iter().map(|(id, _)| *id).collect();
    let unit_ids: Vec<Uuid> = going.iter().filter_map(|(_, unit)| *unit).collect();
    if deal_ids.is_empty() {
        return Ok(Vec::new());
    }
    properties
        .units_of(conn, workspace_id, &deal_ids, &unit_ids)
        .await
}

pub async fn lock_deals(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "{DEALS_OF_CONTACT} FOR UPDATE"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?)
}

/// Also the ones they were taken out of.
pub async fn lock_deals_of_person(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT id FROM customers.deals WHERE workspace_id = $1 AND id IN ({DEALS_OF_PERSON}) \
         ORDER BY id FOR UPDATE"
    )))
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?)
}

pub enum Closings {
    Every,
    /// For a new request: not the ones recorded while another was open and that nobody confirmed.
    BeforeANewRequest,
    /// For a request already open. `erasure_closings` has the ones it asks about.
    Before {
        request_id: Uuid,
        asked_at: OffsetDateTime,
    },
}

/// Some closing without a confirmation says nothing. None at all is from before any request.
fn counts(is_same: &str) -> String {
    format!(
        "($6 OR (SELECT NOT coalesce(bool_or(h.request_id = $4), false) \
         AND coalesce(bool_or(h.confirmed_at IS NOT NULL), true) FROM customers.erasure_closings h \
         JOIN customers.erasure_requests r ON r.id = h.request_id \
         WHERE r.workspace_id = $1 AND r.contact_id = $3 AND {is_same}))"
    )
}

/// The day the last deal of this person closed, also of deals they were taken out of afterwards
/// and of properties they owned at the time.
pub async fn last_closing(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    deal_ids: &[Uuid],
    which: Closings,
) -> Result<Option<Date>, UseCaseError> {
    let (request_id, asked_at) = match which {
        Closings::Before {
            request_id,
            asked_at,
        } => (Some(request_id), Some(asked_at)),
        Closings::Every | Closings::BeforeANewRequest => (None, None),
    };
    let of_deal = counts("h.closing_id = d.closing_id");
    let of_record = counts("h.deal_id = a.deal_id AND h.recorded_at = a.occurred_at");
    let of_past = counts("h.deal_id = closed.deal_id AND h.recorded_at = closed.occurred_at");
    let of_owner = closing_owners::days_of(3);
    let of_owned = counts("h.closing_id = o.closing_id");
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT max(day) FROM ( \
             SELECT coalesce(CASE WHEN {of_deal} THEN d.closed_on END, (SELECT max(a.occurred_at AT TIME ZONE 'America/Sao_Paulo')::date \
             FROM customers.activities a WHERE a.workspace_id = d.workspace_id AND a.deal_id = d.id \
             AND a.kind = 'deal_closed' AND a.deleted_at IS NULL AND ($5::timestamptz IS NULL OR a.occurred_at <= $5) AND {of_record})) AS day \
             FROM customers.deals d WHERE d.workspace_id = $1 AND d.id = ANY ($2) \
             UNION ALL \
             SELECT (closed.occurred_at AT TIME ZONE 'America/Sao_Paulo')::date FROM customers.activities gone \
             JOIN customers.activities closed ON closed.workspace_id = gone.workspace_id \
             AND closed.deal_id = gone.deal_id AND closed.kind = 'deal_closed' AND closed.deleted_at IS NULL \
             AND closed.occurred_at <= gone.occurred_at \
             AND ($5 IS NULL OR closed.occurred_at <= $5) AND {of_past} \
             WHERE gone.workspace_id = $1 AND gone.contact_id = $3 AND gone.kind = 'party_removed' \
             AND gone.deleted_at IS NULL \
             UNION ALL {of_owner} AND ($5 IS NULL OR o.recorded_at <= $5) AND {of_owned}) AS closings"
        )))
        .bind(workspace_id)
        .bind(deal_ids)
        .bind(id)
        .bind(request_id)
        .bind(asked_at)
        .bind(matches!(which, Closings::Every))
        .fetch_one(conn)
        .await?)
}

const RENTED_ON_THE_WAY: &str = "Esta pessoa está na locação em vigor de um imóvel que ainda não chegou a esta conta. \
     Os dados dela só podem ser apagados depois que a locação acabar.";

/// Who a customer who arrived was in the accounts that the broker left, also after a merge here.
pub async fn came_from(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<Departed>, UseCaseError> {
    let rows: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        "SELECT p.workspace_id, p.departure_id, p.contact_id FROM customers.arrivals a \
         JOIN customers.departure_packages p ON p.id = a.package_id \
         JOIN customers.contacts own ON own.workspace_id = a.workspace_id AND own.id = a.contact_id \
         WHERE a.workspace_id = $1 AND (own.id = $2 OR own.merged_into_id = $2)",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    let rows = rows.into_iter();
    Ok(rows
        .map(|(workspace_id, departure_id, contact_id)| Departed {
            workspace_id,
            departure_id,
            contact_id,
        })
        .collect())
}

/// What the rentals of a person do to their data.
pub struct Rented {
    /// What to do first, while one is in force.
    pub refusal: Option<String>,
    /// The end of the last one that ended.
    pub ended_on: Option<Date>,
}

/// Also of the properties that did not arrive yet, for who came with a broker. Only to show, unless the caller holds the
/// properties: before that a rental may start or change.
pub async fn rented(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    contact_id: Uuid,
    now: OffsetDateTime,
) -> Result<Rented, UseCaseError> {
    let today = clock::business_date(now);
    let rentals = properties.list_rentals(conn, workspace_id, contact_id);
    let rentals = rentals.await?;
    let mut rented = Rented {
        refusal: rentals.iter().find_map(|one| one.refusal(today)),
        ended_on: rentals.iter().filter_map(|one| one.ended_on).max(),
    };
    for departed in came_from(conn, workspace_id, contact_id).await? {
        let waiting = properties.rentals_on_the_way(conn, departed).await?;
        if waiting.has_one_in_force && rented.refusal.is_none() {
            rented.refusal = Some(RENTED_ON_THE_WAY.into());
        }
        rented.ended_on = rented.ended_on.max(waiting.ended_on);
    }
    Ok(rented)
}

/// What waits for a broker who left is stored apart from the copy of the agency (criterion 72).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Everything,
    /// The package stays. Only after it was checked: before that, the original is all there is.
    OnlyTheAgency,
}

impl Reach {
    /// Of the list of a departure and the one of its package, in this order.
    fn lists(self) -> usize {
        match self {
            Self::Everything => 2,
            Self::OnlyTheAgency => 1,
        }
    }
}

/// Why a customer is erased.
#[derive(Debug, Clone, Copy)]
pub enum Cause<'a> {
    /// Somebody asked. `knows_already`: the members who are not told.
    Request {
        reach: Reach,
        knows_already: &'a [Uuid],
    },
    /// The copy of the agency of who left, after 30 days (criterion 74). Nobody asked for it, so nobody is
    /// told, and another customer who still goes with the broker loses nothing.
    Term,
}

impl Cause<'_> {
    fn reach(self) -> Reach {
        match self {
            Self::Request { reach, .. } => reach,
            Self::Term => Reach::OnlyTheAgency,
        }
    }

    fn is_request(self) -> bool {
        matches!(self, Self::Request { .. })
    }
}

/// The caller holds the contact and every deal of `deal_ids`, and deletes the files from the bucket.
pub async fn erase(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    id: Uuid,
    deal_ids: &[Uuid],
    cause: Cause<'_>,
    now: OffsetDateTime,
) -> Result<Erased, UseCaseError> {
    let reach = cause.reach();
    // By the term, a removed deal with a customer of the agency is still of the agency, also when that
    // customer was taken out of it.
    let is_erased = match cause {
        Cause::Request { .. } => goes_with_them(),
        Cause::Term => {
            let people = people_of("d.id");
            format!(
                "NOT EXISTS (SELECT FROM ({people}) AS person JOIN customers.contacts c \
                 ON c.workspace_id = $1 AND c.id = person.contact_id \
                 WHERE c.id <> $2 AND c.merged_into_id IS DISTINCT FROM $2 AND c.anonymized_at IS NULL)"
            )
        }
    };
    let erased_deals: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT d.id, d.unit_id FROM customers.deals d \
             WHERE d.workspace_id = $1 AND d.id = ANY ($3) AND {is_erased} \
             ORDER BY d.id"
    )))
    .bind(workspace_id)
    .bind(id)
    .bind(deal_ids)
    .fetch_all(&mut *conn)
    .await?;
    let unit_ids: Vec<Uuid> = erased_deals.iter().filter_map(|(_, unit)| *unit).collect();
    let erased_deals: Vec<Uuid> = erased_deals.into_iter().map(|(id, _)| id).collect();
    let erasure_request_ids = match cause {
        Cause::Request { knows_already, .. } => {
            confirmed_erasures::delete(conn, workspace_id, id).await?;
            cancel_requests(conn, workspace_id, id, knows_already, now).await?
        }
        Cause::Term => Vec::new(),
    };
    erase_contact(conn, workspace_id, id, cause, now).await?;
    erase_deals(conn, workspace_id, &erased_deals, reach, now).await?;
    let (contact_document_ids, mut storage_keys): (Vec<Uuid>, Vec<String>) = sqlx::query_as::<
        _,
        (Uuid, String),
    >(
        "UPDATE customers.contact_documents SET file_name = '', deleted_at = $4, updated_at = $4 \
             WHERE workspace_id = $1 AND deleted_at IS NULL \
             AND (contact_id = $2 OR ($5 AND contact_id IS NULL AND deal_id = ANY ($3))) \
             RETURNING id, storage_key",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(&erased_deals)
    .bind(now)
    // By the term, a file that names nobody waits for everyone it goes with.
    .bind(cause.is_request())
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .unzip();
    // A file without a name in a removed deal may be listed for another customer too.
    delete_from_departures(conn, workspace_id, &contact_document_ids, reach).await?;
    // Nobody asked for the term, and a property of the agency stays with it. What who left passed on goes on
    // while the person is in one, because only a yes takes them out.
    let erased_properties = match cause {
        Cause::Request { .. } => properties.erase_owner(conn, workspace_id, id, now).await?,
        Cause::Term => {
            if !properties.is_named(conn, workspace_id, id).await? {
                end_erasure_passed_on(conn, workspace_id, id, "expired", now).await?;
            }
            properties.erase_referrer(conn, workspace_id, id).await?;
            ErasedProperties::default()
        }
    };
    storage_keys.extend(erased_properties.storage_keys);
    let left = properties
        .leave_units(conn, workspace_id, &erased_deals, &unit_ids)
        .await?;
    Ok(Erased {
        property_ids: erased_properties.ids,
        authorization_ids: erased_properties.authorization_ids,
        rental_file_ids: erased_properties.rental_file_ids,
        erasure_request_ids,
        unit_ids: left.unit_ids,
        reservation_ids: left.reservation_ids,
        deal_ids: erased_deals,
        contact_document_ids,
        storage_keys,
    })
}

async fn delete_from_departures(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    document_ids: &[Uuid],
    reach: Reach,
) -> Result<(), UseCaseError> {
    let lists = [
        "DELETE FROM customers.departure_files WHERE workspace_id = $1 AND document_id = ANY ($2)",
        "DELETE FROM customers.departure_package_files WHERE workspace_id = $1 AND document_id = ANY ($2)",
    ];
    for sql in &lists[..reach.lists()] {
        sqlx::query(*sql)
            .bind(workspace_id)
            .bind(document_ids)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// What the other open requests asked for is gone with the customer. Each side hears it once.
async fn cancel_requests(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    knows_already: &[Uuid],
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, UseCaseError> {
    let cancelled: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        "UPDATE customers.erasure_requests SET status = 'cancelled', closed_at = $3, \
         attachment_key = NULL, attachment_sha256 = NULL, attached_at = NULL, \
         attached_by_member_id = NULL \
         WHERE workspace_id = $1 AND contact_id = $2 AND status = 'open' \
         RETURNING id, broker_member_id, requested_by_member_id",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .bind(now)
    .fetch_all(&mut *conn)
    .await?;
    let sides: BTreeSet<Uuid> = cancelled
        .iter()
        .flat_map(|(_, broker, asked_by)| [*broker, *asked_by])
        .filter(|member| !knows_already.contains(member))
        .collect();
    for member_id in sides {
        let about = (OwnerNoticeKind::ErasureApplied, None);
        tell_member(conn, workspace_id, contact_id, member_id, about, now).await?;
    }
    Ok(cancelled.into_iter().map(|(id, ..)| id).collect())
}

pub async fn erase_contact(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    cause: Cause<'_>,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    departure_package::referrals::hold(conn, workspace_id, id).await?;
    referrals::erase(conn, workspace_id, id).await?;
    referrals::erase_history(conn, workspace_id, id, now).await?;
    property_searches::erase(conn, workspace_id, id).await?;
    for sql in [
        "UPDATE customers.contacts SET name = 'Pessoa removida', whatsapp = '', email = NULL, \
         document_type = NULL, document = NULL, rg = NULL, rg_issuer = NULL, birth_date = NULL, \
         marital_status = NULL, profession = NULL, zip_code = NULL, street = NULL, \
         street_number = NULL, complement = NULL, district = NULL, city = NULL, state = NULL, \
         profiles = '{}', notes = NULL, external_reference = NULL, anonymized_at = $3, \
         deleted_at = coalesce(deleted_at, $3), updated_at = $3, version = version + 1 \
         WHERE workspace_id = $1 AND (id = $2 OR merged_into_id = $2)",
        "UPDATE customers.leads SET campaign = NULL, utm_source = NULL, utm_medium = NULL, \
         utm_campaign = NULL, utm_term = NULL, utm_content = NULL, property_of_interest = NULL, \
         down_payment_cents = NULL, desired_installment_cents = NULL, message = NULL, \
         external_reference = NULL, version = version + 1, updated_at = $3 \
         WHERE workspace_id = $1 AND contact_id = $2",
        "UPDATE customers.follow_ups SET action = '', note = NULL, updated_at = $3, \
         deleted_at = CASE WHEN completed_at IS NULL THEN coalesce(deleted_at, $3) ELSE deleted_at END \
         WHERE workspace_id = $1 AND contact_id = $2",
        // Who arrived with a broker: what they asked the agency for ends here, and loses its words.
        "UPDATE customers.departure_requests r SET answer = coalesce(r.answer, 'done'), \
         answered_at = coalesce(r.answered_at, $3), customer_name = NULL, note = NULL, contest_reason = NULL \
         FROM customers.contacts c JOIN customers.arrivals a ON a.workspace_id = c.workspace_id AND a.contact_id = c.id \
         JOIN customers.departure_packages p ON p.id = a.package_id \
         WHERE c.workspace_id = $1 AND (c.id = $2 OR c.merged_into_id = $2) \
         AND r.departure_id = p.departure_id AND r.contact_id = p.contact_id",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(id)
            .bind(now)
            .execute(&mut *conn)
            .await?;
    }
    // What who left recorded that they asked for: nothing is left to answer. Nobody said yes to the term, and
    // `erase` decides whether an open request to erase ends with it.
    sqlx::query(
        "UPDATE customers.broker_requests SET answer = coalesce(answer, $4), \
         answered_at = coalesce(answered_at, $3), customer_name = NULL, note = NULL, refuse_reason = NULL \
         WHERE workspace_id = $1 AND contact_id = $2 AND ($5 OR kind <> 'erasure' OR answer IS NOT NULL)",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(now)
    .bind(if cause.is_request() { "done" } else { "expired" })
    .bind(cause.is_request())
    .execute(&mut *conn)
    .await?;
    if cause.is_request() {
        erase_what_may_be_of(conn, workspace_id, id).await?;
    } else {
        // Asked through the broker, the words about this person do not wait for the answer to a contest.
        let contests = contests_of_person();
        let sql = format!(
            "{contests} AND EXISTS (SELECT FROM customers.contacts c WHERE c.workspace_id = $1 AND c.id = $2 \
             AND {PASSED_ON})"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    for sql in [
        "UPDATE customers.lead_submissions s SET page_url = NULL FROM customers.leads l \
         WHERE s.workspace_id = $1 AND l.workspace_id = $1 AND l.id = s.lead_id AND l.contact_id = $2",
        "DELETE FROM customers.contact_labels WHERE workspace_id = $1 AND contact_id = $2",
        "UPDATE customers.ownership_requests SET reason = NULL WHERE workspace_id = $1 AND contact_id = $2",
        "UPDATE customers.owner_notices SET previous_value = NULL WHERE workspace_id = $1 AND contact_id = $2",
        "UPDATE customers.erasure_requests SET reason = NULL, contest_reason = NULL \
         WHERE workspace_id = $1 AND contact_id = $2",
        "DELETE FROM customers.contact_data_facts f USING customers.contacts c \
         WHERE f.workspace_id = $1 AND c.workspace_id = $1 AND c.id = f.contact_id \
         AND (c.id = $2 OR c.merged_into_id = $2)",
        "DELETE FROM customers.departure_fields WHERE workspace_id = $1 AND contact_id = $2",
        // While one of the two is on the way, it still goes with them.
        "DELETE FROM customers.departure_referrals l WHERE l.workspace_id = $1 AND $2 IN (l.contact_id, l.referrer_id) \
         AND 2 = (SELECT count(*) FROM customers.departure_packages k WHERE k.departure_id = l.departure_id \
         AND k.contact_id IN (l.contact_id, l.referrer_id) AND k.arrived_at IS NOT NULL)",
        // Who arrived with a broker and is erased there: the other one may never come.
        "DELETE FROM customers.departure_referrals l USING customers.departure_packages k \
         JOIN customers.arrivals a ON a.package_id = k.id \
         JOIN customers.contacts c ON c.workspace_id = a.workspace_id AND c.id = a.contact_id \
         WHERE c.workspace_id = $1 AND (c.id = $2 OR c.merged_into_id = $2) \
         AND l.departure_id = k.departure_id AND k.contact_id IN (l.contact_id, l.referrer_id)",
        "UPDATE customers.arrivals a SET missing_files = '{}' FROM customers.contacts c \
         WHERE a.workspace_id = $1 AND c.workspace_id = $1 AND c.id = a.contact_id \
         AND (c.id = $2 OR c.merged_into_id = $2)",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
            .bind(workspace_id)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    if cause.reach() == Reach::Everything {
        erase_package(conn, workspace_id, id, now).await?;
    }
    Ok(())
}

/// Without anybody who answered. The caller holds the customer.
pub async fn end_erasure_passed_on(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    answer: &str,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE customers.broker_requests SET answer = $3, answered_at = $4, customer_name = NULL \
         WHERE workspace_id = $1 AND contact_id = $2 AND kind = 'erasure' AND answer IS NULL",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .bind(answer)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn erase_what_may_be_of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), UseCaseError> {
    for sql in [
        contests_of_person(),
        "DELETE FROM customers.departure_files WHERE workspace_id = $1 AND contact_id = $2".into(),
        unnamed_files("departure_files"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// What waits for the broker who left. The files leave the bucket with the leftovers of the departure.
pub async fn erase_package(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE customers.departure_packages SET content = NULL, erased_at = $3 \
         WHERE workspace_id = $1 AND contact_id = $2 AND content IS NOT NULL",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    for sql in [
        // Contested after the copy of the agency was erased by its term. While the agency keeps its copy the
        // reason stays with it: gone from its page, it would tell what who left answered.
        &format!(
            "{} AND EXISTS (SELECT FROM customers.contacts c \
             WHERE c.workspace_id = $1 AND c.id = $2 AND c.anonymized_at IS NOT NULL)",
            contests_of_person()
        ),
        &unnamed_files("departure_package_files"),
        "DELETE FROM customers.departure_package_fields f USING customers.departure_packages p \
         WHERE p.workspace_id = $1 AND p.contact_id = $2 AND f.package_id = p.id",
        "DELETE FROM customers.departure_package_files f USING customers.departure_packages p \
         WHERE p.workspace_id = $1 AND p.contact_id = $2 AND f.package_id = p.id",
        "DELETE FROM customers.departure_referrals WHERE workspace_id = $1 AND $2 IN (contact_id, referrer_id)",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql.to_string()))
            .bind(workspace_id)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    // Every request to erase ends with it, also the ones about one item.
    sqlx::query(
        "UPDATE customers.departure_requests SET customer_name = NULL, note = NULL, contest_reason = NULL, \
         answer = CASE WHEN kind = 'erasure' THEN coalesce(answer, 'expired') ELSE answer END, \
         answered_at = CASE WHEN kind = 'erasure' THEN coalesce(answered_at, $3) ELSE answered_at END \
         WHERE workspace_id = $1 AND contact_id = $2",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    finish_deals(conn, workspace_id, id).await
}

/// The deals the person `$2` is or was in, also under a record that was merged into theirs. The history
/// is never removed, so `deleted_at` only lets the index of the activities be used.
const DEALS_OF_PERSON: &str = "SELECT p.deal_id FROM customers.deal_parties p \
     WHERE p.workspace_id = $1 AND p.contact_id = $2 \
     UNION ALL SELECT gone.deal_id FROM customers.activities gone JOIN customers.contacts c \
     ON c.workspace_id = $1 AND c.id = gone.contact_id AND (c.id = $2 OR c.merged_into_id = $2) \
     WHERE gone.workspace_id = $1 AND gone.kind = 'party_removed' AND gone.deleted_at IS NULL";

fn contests_of_person() -> String {
    format!(
        "UPDATE customers.departure_contests SET reason = NULL \
         WHERE workspace_id = $1 AND deal_id IN ({DEALS_OF_PERSON})"
    )
}

/// Takes out of a list of a departure what may be of this person, in a deal they are or were in,
/// also when the file is going with somebody else.
fn unnamed_files(list: &str) -> String {
    format!(
        "DELETE FROM customers.{list} l USING customers.contact_documents t \
         WHERE l.workspace_id = $1 AND t.workspace_id = $1 AND t.id = l.document_id AND t.contact_id IS NULL \
         AND t.deal_id IN ({DEALS_OF_PERSON})"
    )
}

async fn erase_deals(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    ids: &[Uuid],
    reach: Reach,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    for sql in [
        "UPDATE customers.deals SET description = NULL, contract_url = NULL, \
         external_reference = NULL, unit_id = NULL, version = version + 1, updated_at = $3 \
         WHERE workspace_id = $1 AND id = ANY ($2)",
        "UPDATE customers.deal_checklist_items SET text = '', version = version + 1, \
         deleted_at = coalesce(deleted_at, $3), updated_at = $3 \
         WHERE workspace_id = $1 AND deal_id = ANY ($2)",
        "UPDATE customers.activities SET body = NULL, version = version + 1, updated_at = $3 \
         WHERE workspace_id = $1 AND deal_id = ANY ($2)",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(ids)
            .bind(now)
            .execute(&mut *conn)
            .await?;
    }
    if reach == Reach::Everything {
        sqlx::query(
            "DELETE FROM customers.departure_package_deals WHERE workspace_id = $1 AND deal_id = ANY ($2)",
        )
        .bind(workspace_id)
        .bind(ids)
        .execute(&mut *conn)
        .await?;
    }
    hold_facts::end_all(conn, workspace_id, ids, None, now).await
}

/// Also in the records merged into this one, and with what the broker kept of it.
pub async fn erase_block(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    block: DataBlock,
    reach: Reach,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let emptied = match block {
        DataBlock::Name | DataBlock::Whatsapp | DataBlock::Email => {
            return Err(UseCaseError::Internal(
                "a contact is never erased one item at a time".into(),
            ));
        }
        DataBlock::Document => "document_type = NULL, document = NULL",
        DataBlock::Rg => "rg = NULL, rg_issuer = NULL",
        DataBlock::Address => {
            "zip_code = NULL, street = NULL, street_number = NULL, complement = NULL, \
             district = NULL, city = NULL, state = NULL"
        }
        DataBlock::BirthDate => "birth_date = NULL",
        DataBlock::MaritalStatus => "marital_status = NULL",
        DataBlock::Profession => "profession = NULL",
    };
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE customers.contacts SET {emptied}, version = version + 1, updated_at = $3 \
         WHERE workspace_id = $1 AND (id = $2 OR merged_into_id = $2)"
    )))
    .bind(workspace_id)
    .bind(id)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM customers.contact_data_facts f USING customers.contacts c \
         WHERE f.workspace_id = $1 AND c.workspace_id = $1 AND c.id = f.contact_id AND f.block = $3 \
         AND (c.id = $2 OR c.merged_into_id = $2)",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(block.as_str())
    .execute(&mut *conn)
    .await?;
    let lists = [
        "DELETE FROM customers.departure_fields \
         WHERE workspace_id = $1 AND contact_id = $2 AND block = $3",
        "DELETE FROM customers.departure_package_fields f USING customers.departure_packages p \
         WHERE p.workspace_id = $1 AND p.contact_id = $2 AND f.package_id = p.id AND f.block = $3",
    ];
    for sql in &lists[..reach.lists()] {
        sqlx::query(*sql)
            .bind(workspace_id)
            .bind(id)
            .bind(block.as_str())
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

pub async fn erase_file(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    document_id: Uuid,
    reach: Reach,
    now: OffsetDateTime,
) -> Result<Erased, UseCaseError> {
    let storage_keys: Vec<String> = sqlx::query_scalar(
        "UPDATE customers.contact_documents SET file_name = '', deleted_at = $3, updated_at = $3 \
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL RETURNING storage_key",
    )
    .bind(workspace_id)
    .bind(document_id)
    .bind(now)
    .fetch_all(&mut *conn)
    .await?;
    delete_from_departures(conn, workspace_id, &[document_id], reach).await?;
    let contact_document_ids = storage_keys.iter().map(|_| document_id).collect();
    Ok(Erased {
        contact_document_ids,
        storage_keys,
        ..Erased::default()
    })
}

/// What the person asked for is still waiting: the record stays where the request finds it.
pub async fn refuse_open_erasure(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_ids: &[Uuid],
    also_retained: bool,
) -> Result<(), UseCaseError> {
    let is_open: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.erasure_requests \
         WHERE workspace_id = $1 AND contact_id = ANY ($2) AND status = 'open' \
         AND ($3 OR (retained_until IS NULL AND question_since IS NULL)))",
    )
    .bind(workspace_id)
    .bind(contact_ids)
    .bind(also_retained)
    .fetch_one(conn)
    .await?;
    if is_open {
        return Err(UseCaseError::Refused(OPEN_ERASURE.into()));
    }
    Ok(())
}
