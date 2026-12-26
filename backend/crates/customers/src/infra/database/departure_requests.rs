use shared_kernel::{Encryption, UseCaseError, clock};
use sqlx::PgConnection;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::data_facts;
use super::departure_package::request::{erase_item_that_waits, erase_what_waits};
use super::erasure::rented;
use super::owned_properties::OwnedProperties;
use super::postgres_departure_record_repository::short_name;
use super::postgres_erasure_request_repository::target;
use crate::application::repositories::traits::{CustomerRequestAnswer, Departed, KeptByRental};
use crate::enterprise::entities::{DataBlock, ErasureTarget, answered_after_leaving_until};

/// Who left has at least this long after the e-mail, unless the fifteenth day comes first.
const DAYS_AFTER_TELLING: i64 = 3;
/// How much longer the term gets while the e-mail does not go out: the customer never waits past the
/// fifteenth day [to confirm: LGPD, art. 18].
const MORE_DAYS_WITHOUT_TELLING: i64 = 5;

/// The customer of `r` is not held: what the broker takes is apart from the copy of the agency.
pub const IS_GONE: &str = "EXISTS (SELECT FROM customers.departure_contacts l \
     WHERE l.departure_id = r.departure_id AND l.contact_id = r.contact_id AND l.left_at IS NOT NULL)";

/// The last day to answer the request `r`: what the page and the e-mail show and what the routine
/// applies. While the e-mail does not go out it counts as going out `today`, so the day a person read
/// never comes earlier.
pub fn last_day(r: &str, today: &str) -> String {
    format!(
        "least(greatest({r}.answer_until, \
         coalesce(({r}.told_at AT TIME ZONE 'America/Sao_Paulo')::date, {today}::date) + {DAYS_AFTER_TELLING}), \
         coalesce({r}.answer_at_most, {r}.answer_until + {MORE_DAYS_WITHOUT_TELLING}))"
    )
}

/// The customer of the row `l` was asked to be erased from what this person takes, and is not yet: a rental in force,
/// or that ended less than 5 years ago, still keeps them. They do not arrive, and the routine erases them later.
pub fn waits_to_be_erased(l: &str) -> String {
    format!(
        "(NOT EXISTS (SELECT FROM customers.departure_packages gone WHERE gone.departure_id = {l}.departure_id \
         AND gone.contact_id = {l}.contact_id AND gone.content IS NULL) \
         AND EXISTS (SELECT FROM customers.departure_contacts own WHERE own.departure_id = {l}.departure_id \
         AND own.contact_id = {l}.contact_id AND own.left_at IS NOT NULL) \
         AND (EXISTS (SELECT FROM customers.departure_requests asked WHERE asked.workspace_id = {l}.workspace_id \
         AND asked.departure_id = {l}.departure_id AND asked.contact_id = {l}.contact_id AND asked.kind = 'erasure' \
         AND asked.block IS NULL AND asked.document_id IS NULL AND asked.answer IN ('done', 'expired')) \
         OR {}))",
        agreed_to_erase(l)
    )
}

/// The package of the row `k` was erased only because nobody answered: nobody said yes, so what becomes of the property
/// they own alone is not decided [to confirm], and it waits. The silence writes its answer before the erasure or in the
/// same transaction, with the same time. What a restore writes, of who was erased in the individual account, comes
/// before the answer that the routine gives later. `restore-keep.sql` and step 4 of `backup.md`, in `docs/ops`, repeat
/// this rule: change them together.
pub fn was_never_answered(k: &str) -> String {
    let asked = format!(
        "SELECT FROM customers.departure_requests asked WHERE asked.workspace_id = {k}.workspace_id \
         AND asked.departure_id = {k}.departure_id AND asked.contact_id = {k}.contact_id AND asked.kind = 'erasure' \
         AND asked.block IS NULL AND asked.document_id IS NULL"
    );
    format!(
        "({k}.erased_at IS NOT NULL AND EXISTS ({asked} AND asked.answer = 'expired' AND asked.answered_at <= {k}.erased_at) \
         AND NOT EXISTS ({asked} AND asked.answer = 'done') AND NOT {})",
        agreed_to_erase(k)
    )
}

/// The agency agreed, while the customer of `l` was held, to what this person recorded for them.
fn agreed_to_erase(l: &str) -> String {
    format!(
        "EXISTS (SELECT FROM customers.erasure_requests yes JOIN customers.departures e \
         ON e.workspace_id = yes.workspace_id AND e.member_id = yes.broker_member_id \
         WHERE yes.workspace_id = {l}.workspace_id AND e.id = {l}.departure_id AND yes.contact_id = {l}.contact_id \
         AND yes.agreed_at IS NOT NULL AND yes.status IN ('open', 'applied') AND yes.block IS NULL AND yes.document_id IS NULL)"
    )
}

/// The customers whom `waits_to_be_erased` says, and whether somebody said yes: without an answer, the property
/// they own alone stays [to confirm].
pub async fn list_waiting_to_be_erased(
    conn: &mut PgConnection,
) -> Result<Vec<(Departed, CustomerRequestAnswer)>, UseCaseError> {
    let rows: Vec<(Uuid, Uuid, Uuid, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT l.workspace_id, l.departure_id, l.contact_id, {} OR EXISTS (SELECT FROM customers.departure_requests r \
         WHERE r.workspace_id = l.workspace_id AND r.departure_id = l.departure_id AND r.contact_id = l.contact_id \
         AND r.kind = 'erasure' AND r.block IS NULL AND r.document_id IS NULL AND r.answer = 'done') \
         FROM customers.departure_contacts l JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
         WHERE {} AND (c.anonymized_at IS NULL OR EXISTS (SELECT FROM customers.departure_packages k \
         WHERE k.departure_id = l.departure_id AND k.contact_id = l.contact_id)) ORDER BY l.departure_id, l.contact_id",
        agreed_to_erase("l"),
        waits_to_be_erased("l")
    )))
    .fetch_all(conn)
    .await?;
    let rows = rows.into_iter();
    Ok(rows
        .map(|(workspace_id, departure_id, contact_id, is_agreed)| {
            let departed = Departed {
                workspace_id,
                departure_id,
                contact_id,
            };
            let answer = match is_agreed {
                true => CustomerRequestAnswer::Done,
                false => CustomerRequestAnswer::Expired,
            };
            (departed, answer)
        })
        .collect())
}

/// What the agency was asked about somebody who arrived in this account, also under a record that was merged into theirs.
pub struct AskedBeforeArriving {
    /// Who left did not answer yet.
    pub is_open: bool,
    /// About the whole customer, and it ended without the document of the person.
    pub has_fallen: bool,
}

pub async fn asked_before_arriving(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<AskedBeforeArriving, UseCaseError> {
    let (is_open, has_fallen): (bool, bool) = sqlx::query_as(
        "WITH origins AS (SELECT p.workspace_id, p.departure_id, p.contact_id FROM customers.arrivals a \
         JOIN customers.contacts c ON c.workspace_id = a.workspace_id AND c.id = a.contact_id \
         JOIN customers.departure_packages p ON p.id = a.package_id \
         WHERE a.workspace_id = $1 AND (c.id = $2 OR c.merged_into_id = $2)) \
         SELECT EXISTS (SELECT FROM origins o JOIN customers.departure_requests r \
         ON r.departure_id = o.departure_id AND r.contact_id = o.contact_id \
         WHERE r.kind = 'erasure' AND r.answer IS NULL), \
         EXISTS (SELECT FROM origins o JOIN customers.erasure_requests e \
         ON e.workspace_id = o.workspace_id AND e.contact_id = o.contact_id \
         WHERE e.target = 'contact' AND e.status = 'fallen')",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_one(conn)
    .await?;
    Ok(AskedBeforeArriving {
        is_open,
        has_fallen,
    })
}

pub fn name_context(request_id: Uuid) -> String {
    format!("customers.departure_request:{request_id}")
}

/// What is kept of a CPF or CNPJ after the term of the copy of the agency. Apart for each account.
pub fn document_hash(encryption: &Encryption, workspace_id: Uuid, number: &str) -> Vec<u8> {
    let context = format!("customers.departed_document:{workspace_id}");
    encryption.search_hash(&context, number)
}

/// The name the broker knows them by, and not one the agency wrote later.
pub async fn name_for_the_broker(
    conn: &mut PgConnection,
    encryption: &Encryption,
    departed: Departed,
    current: &str,
) -> Result<String, UseCaseError> {
    let kept: Option<Vec<u8>> = sqlx::query_scalar(
        "SELECT value FROM customers.departure_fields WHERE workspace_id = $1 AND departure_id = $2 \
         AND contact_id = $3 AND block = 'name' AND value IS NOT NULL",
    )
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_optional(conn)
    .await?;
    let Some(kept) = kept else {
        return Ok(short_name(current));
    };
    let kept = data_facts::decrypted(encryption, departed.contact_id, DataBlock::Name, &kept)?;
    Ok(short_name(kept.as_str().unwrap_or(current)))
}

/// One request open in the agency, which who left answers on the page of the departure.
pub struct OpenRequest {
    pub erasure_request_id: Uuid,
    pub answer_until: Date,
    pub waits_for_hold: bool,
}

pub async fn ask_who_left(
    conn: &mut PgConnection,
    encryption: &Encryption,
    departed: Departed,
    request: OpenRequest,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let current: String = sqlx::query_scalar(
        "SELECT name FROM customers.contacts WHERE workspace_id = $1 AND id = $2",
    )
    .bind(departed.workspace_id)
    .bind(departed.contact_id)
    .fetch_one(&mut *conn)
    .await?;
    let name = name_for_the_broker(conn, encryption, departed, &current).await?;
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, \
         customer_name, recorded_by_member_id, recorded_by_user_id, created_at, answer_until, block, document_id, \
         erasure_request_id, contested_before, waits_for_hold) \
         SELECT $1, o.workspace_id, $3, o.contact_id, 'erasure', $4, o.requested_by_member_id, \
         o.requested_by_user_id, $5, $6, o.block, o.document_id, o.id, o.contested_at IS NOT NULL, $7 \
         FROM customers.erasure_requests o WHERE o.workspace_id = $2 AND o.id = $8",
    )
    .bind(id)
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(encryption.encrypt(&name_context(id), &name)?)
    .bind(now)
    .bind(request.answer_until)
    .bind(request.waits_for_hold)
    .bind(request.erasure_request_id)
    .execute(conn)
    .await?;
    Ok(())
}

pub struct Leaving<'a> {
    pub workspace_id: Uuid,
    pub departure_id: Uuid,
    pub member_id: Uuid,
    pub held: &'a [Uuid],
    pub going: &'a [Uuid],
    pub properties: &'a dyn OwnedProperties,
}

/// Who has a request past its term that only a rental in force keeps: it has no date to say so. Read
/// without the properties held, because it only decides how long the broker has to answer.
async fn kept_by_a_rental_in_force(
    conn: &mut PgConnection,
    leaving: &Leaving<'_>,
    now: OffsetDateTime,
) -> Result<Vec<Uuid>, UseCaseError> {
    let late: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT contact_id FROM customers.erasure_requests WHERE workspace_id = $1 \
         AND broker_member_id = $2 AND status = 'open' AND contested_at IS NULL \
         AND retained_until IS NULL AND contest_until < $3",
    )
    .bind(leaving.workspace_id)
    .bind(leaving.member_id)
    .bind(clock::business_date(now))
    .fetch_all(&mut *conn)
    .await?;
    let mut kept = Vec::new();
    for contact_id in late {
        let (properties, workspace_id) = (leaving.properties, leaving.workspace_id);
        let rented = rented(conn, properties, workspace_id, contact_id, now).await?;
        if rented.refusal.is_some() {
            kept.push(contact_id);
        }
    }
    Ok(kept)
}

/// The transfer does not wait for a request of the person concerned, and the broker still answers it,
/// also about a customer already removed. The terms already running for the agency about who does not go
/// now stay: a contested request, the written request of a held customer, and what a rental in force or
/// the years after a closed deal or a rental keep.
pub async fn pass_on(
    conn: &mut PgConnection,
    encryption: &Encryption,
    leaving: Leaving<'_>,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let rented = kept_by_a_rental_in_force(conn, &leaving, now).await?;
    let Leaving {
        workspace_id,
        departure_id,
        member_id,
        held,
        going,
        ..
    } = leaving;
    let today = clock::business_date(now);
    let until = answered_after_leaving_until(today);
    let given: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE customers.erasure_requests SET contest_until = $4 WHERE workspace_id = $1 \
         AND broker_member_id = $2 AND status = 'open' AND contested_at IS NULL AND retained_until IS NULL \
         AND NOT (attached_at IS NOT NULL AND contact_id = ANY ($3)) \
         AND NOT (contest_until < $5 AND contact_id = ANY ($6)) RETURNING id",
    )
    .bind(workspace_id)
    .bind(member_id)
    .bind(held)
    .bind(until)
    .bind(today)
    .bind(&rented)
    .fetch_all(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE customers.erasure_requests SET departed_at = $4 WHERE workspace_id = $1 \
         AND broker_member_id = $2 AND status = 'open' AND contact_id = ANY ($3)",
    )
    .bind(workspace_id)
    .bind(member_id)
    .bind(going)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    let open: Vec<(Uuid, Uuid, Date, bool)> = sqlx::query_as(
        "SELECT o.id, o.contact_id, o.contest_until, o.contested_at IS NOT NULL \
         FROM customers.erasure_requests o JOIN customers.contacts c \
         ON c.workspace_id = o.workspace_id AND c.id = o.contact_id \
         WHERE o.workspace_id = $1 AND o.broker_member_id = $2 AND o.status = 'open' \
         AND c.owner_member_id = $2 AND c.anonymized_at IS NULL ORDER BY o.contact_id, o.id",
    )
    .bind(workspace_id)
    .bind(member_id)
    .fetch_all(&mut *conn)
    .await?;
    for (erasure_request_id, contact_id, contest_until, was_contested) in open {
        let is_answered_now = going.contains(&contact_id) || given.contains(&erasure_request_id);
        // A customer already removed goes nowhere, so there is no later moment to ask.
        if !is_answered_now && !held.contains(&contact_id) {
            continue;
        }
        let departed = Departed {
            workspace_id,
            departure_id,
            contact_id,
        };
        let request = OpenRequest {
            erasure_request_id,
            answer_until: if is_answered_now || was_contested {
                until
            } else {
                contest_until
            },
            waits_for_hold: !is_answered_now,
        };
        ask_who_left(conn, encryption, departed, request, now).await?;
    }
    Ok(())
}

/// The hold of these customers ended, and they go. The caller holds them. Only what the broker
/// answered after leaving counts for what they take.
pub async fn customers_left(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    departure_ids: &[Uuid],
    contact_ids: &[Uuid],
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    if contact_ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE customers.erasure_requests o SET departed_at = $4 FROM customers.departures e \
         WHERE o.workspace_id = $1 AND e.workspace_id = $1 AND e.id = ANY ($2) AND o.contact_id = ANY ($3) \
         AND o.broker_member_id = e.member_id AND o.status = 'open'",
    )
    .bind(workspace_id)
    .bind(departure_ids)
    .bind(contact_ids)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    // They answered that they erase it, or asked for it and the agency agreed.
    let agreed: Vec<(Uuid, Uuid, Option<String>, Option<Uuid>)> = sqlx::query_as(
        "SELECT e.id, o.contact_id, o.block, o.document_id FROM customers.erasure_requests o \
         JOIN customers.departures e ON e.workspace_id = o.workspace_id AND e.member_id = o.broker_member_id \
         WHERE o.workspace_id = $1 AND e.id = ANY ($2) AND o.contact_id = ANY ($3) AND o.status = 'open' \
         AND (o.agreed_at IS NOT NULL OR EXISTS (SELECT FROM customers.departure_requests r \
         WHERE r.erasure_request_id = o.id AND r.departure_id = e.id AND r.answer = 'done')) \
         ORDER BY o.contact_id, o.id",
    )
    .bind(workspace_id)
    .bind(departure_ids)
    .bind(contact_ids)
    .fetch_all(&mut *conn)
    .await?;
    for (departure_id, contact_id, block, document_id) in agreed {
        let departed = Departed {
            workspace_id,
            departure_id,
            contact_id,
        };
        let target = target_of(block.as_deref(), document_id)?;
        let answer = CustomerRequestAnswer::Done;
        erase_waiting(conn, properties, departed, target, answer, now).await?;
    }
    let today = clock::business_date(now);
    let until = answered_after_leaving_until(today);
    sqlx::query(
        "UPDATE customers.departure_requests SET waits_for_hold = false, \
         answer_until = CASE WHEN waits_for_hold AND contested_before THEN $4 ELSE answer_until END, \
         answer_at_most = $5, told_at = NULL, next_tell_at = NULL, tell_attempts = 0 \
         WHERE workspace_id = $1 AND departure_id = ANY ($2) AND contact_id = ANY ($3) \
         AND erasure_request_id IS NOT NULL AND answer IS NULL",
    )
    .bind(workspace_id)
    .bind(departure_ids)
    .bind(contact_ids)
    .bind(until)
    .bind(until + Duration::days(MORE_DAYS_WITHOUT_TELLING))
    .execute(conn)
    .await?;
    Ok(())
}

pub fn target_of(
    block: Option<&str>,
    document_id: Option<Uuid>,
) -> Result<ErasureTarget, UseCaseError> {
    let kind = match (block, document_id) {
        (Some(_), _) => "block",
        (None, Some(_)) => "file",
        (None, None) => "contact",
    };
    target(kind, block, document_id)
}

/// The rental that keeps the whole customer, as `erase_what_waits`.
pub async fn erase_waiting(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departed: Departed,
    target: ErasureTarget,
    answer: CustomerRequestAnswer,
    now: OffsetDateTime,
) -> Result<Option<KeptByRental>, UseCaseError> {
    match target {
        ErasureTarget::Contact => erase_what_waits(conn, properties, departed, answer, now).await,
        ErasureTarget::Block(_) | ErasureTarget::File(_) => {
            erase_item_that_waits(conn, departed, target).await?;
            Ok(None)
        }
    }
}

/// The request of the agency ended while its customer was held: nothing is left to answer.
/// Cancelled, what the broker agreed to erase is not erased either.
pub async fn end_with_the_request(
    conn: &mut PgConnection,
    erasure_request_id: Uuid,
    answer: CustomerRequestAnswer,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE customers.departure_requests SET answer = $2, answered_at = $3, customer_name = NULL \
         WHERE erasure_request_id = $1 AND (answer IS NULL OR (answer = 'done' AND $2 = 'cancelled'))",
    )
    .bind(erasure_request_id)
    .bind(answer.as_str())
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

/// What who left answered about a request that still waits for them, and until when they may.
pub struct Reply {
    pub answer: Option<CustomerRequestAnswer>,
    pub last_day: Date,
}

/// None: nobody who left answers this request, or not while the customer is held.
pub async fn reply_to(
    conn: &mut PgConnection,
    erasure_request_id: Uuid,
    today: Date,
) -> Result<Option<Reply>, UseCaseError> {
    let row: Option<(Option<String>, Date)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.answer, {} FROM customers.departure_requests r \
         WHERE r.erasure_request_id = $1 AND NOT r.waits_for_hold",
        last_day("r", "$2")
    )))
    .bind(erasure_request_id)
    .bind(today)
    .fetch_optional(conn)
    .await?;
    let Some((answer, last_day)) = row else {
        return Ok(None);
    };
    let parsed = |answer: String| {
        super::stored(
            "departure_requests.answer",
            CustomerRequestAnswer::parse(&answer),
        )
    };
    Ok(Some(Reply {
        answer: answer.map(parsed).transpose()?,
        last_day,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::encryption;

    #[test]
    fn the_same_document_in_two_accounts_keeps_values_that_do_not_match() {
        let [one, other] = [Uuid::now_v7(), Uuid::now_v7()];
        let of = |workspace_id, number| document_hash(&encryption(), workspace_id, number);
        assert_eq!(of(one, "52998224725"), of(one, "52998224725"));
        assert_ne!(of(one, "52998224725"), of(other, "52998224725"));
        assert_ne!(of(one, "52998224725"), of(one, "11144477735"));
    }
}
