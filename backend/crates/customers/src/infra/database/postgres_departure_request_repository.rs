use async_trait::async_trait;
use shared_kernel::{Actor, Encryption, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::departure_package::request::{erase_copy, erase_what_waits, hold};
use super::postgres_departure_record_repository::short_name;
use super::{data_facts, membership, stored};
use crate::application::audit::{customer_request_recorded, departed_customers_searched};
use crate::application::repositories::traits::{
    CustomerRequest, CustomerRequestAnswer, CustomerRequestKey, CustomerRequestKind,
    CustomerRequestReply, Departed, DepartedCustomer, DepartureRequestRepository, DueRequest,
    NewCustomerRequest, SearchedNumber, UntoldRequest,
};
use crate::enterprise::entities::DataBlock;

/// [to confirm: LGPD, art. 18, § 6]
const DAYS_TO_ANSWER: i64 = 10;
/// Who left has at least this long after the e-mail, unless the fifteenth day comes first.
const DAYS_AFTER_TELLING: i64 = 3;
/// How much longer the term gets while the e-mail does not go out: the customer never waits past the
/// fifteenth day [to confirm: LGPD, art. 18].
const MORE_DAYS_WITHOUT_TELLING: i64 = 5;
// shortcut: one page has the first 500 requests of a departure; page them if there are ever more.
const MAX_REQUESTS: i64 = 500;

pub struct PostgresDepartureRequestRepository {
    pool: PgPool,
    encryption: Encryption,
}

impl PostgresDepartureRequestRepository {
    pub fn new(pool: PgPool, encryption: Encryption) -> Self {
        Self { pool, encryption }
    }
}

fn name_context(request_id: Uuid) -> String {
    format!("customers.departure_request:{request_id}")
}

/// The last day to answer the request `r`: what the page and the e-mail show and what the routine
/// applies. While the e-mail does not go out it counts as going out `today`, so the day a person read
/// never comes earlier.
fn last_day(today: &str) -> String {
    format!(
        "least(greatest(r.answer_until, \
         coalesce((r.told_at AT TIME ZONE 'America/Sao_Paulo')::date, {today}::date) + {DAYS_AFTER_TELLING}), \
         r.answer_until + {MORE_DAYS_WITHOUT_TELLING})"
    )
}

fn refused(message: &str) -> UseCaseError {
    UseCaseError::Refused(message.into())
}

/// The name the broker knows them by, and not one the agency wrote later.
async fn name_for_the_broker(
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
}

impl RequestRow {
    fn into_request(self, encryption: &Encryption) -> Result<CustomerRequest, UseCaseError> {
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
            contest_reason: self.contest_reason,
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
        }
    }
}

#[async_trait]
impl DepartureRequestRepository for PostgresDepartureRequestRepository {
    async fn search(
        &self,
        actor: &Actor,
        number: &SearchedNumber,
    ) -> Result<Vec<DepartedCustomer>, UseCaseError> {
        let mut tx = membership::begin(&self.pool, actor.into(), &[]).await?;
        let rows: Vec<(Uuid, Uuid, Uuid, OffsetDateTime)> = sqlx::query_as(
            "SELECT l.departure_id, l.contact_id, e.user_id, l.left_at FROM customers.contacts c \
             JOIN customers.departure_contacts l ON l.workspace_id = c.workspace_id AND l.contact_id = c.id \
             JOIN customers.departures e ON e.workspace_id = l.workspace_id AND e.id = l.departure_id \
             WHERE c.workspace_id = $1 AND c.anonymized_at IS NULL AND l.left_at IS NOT NULL \
             AND (c.document = ANY ($2) OR c.whatsapp = $3) \
             AND NOT EXISTS (SELECT FROM customers.departure_requests r WHERE r.kind = 'erasure' \
             AND r.departure_id = l.departure_id AND r.contact_id = l.contact_id) \
             ORDER BY l.left_at DESC, l.contact_id",
        )
        .bind(actor.workspace_id())
        .bind(&number.documents)
        .bind(&number.whatsapp)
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
        // The same condition as the search: who asked to be erased is not here any more.
        let current: String = sqlx::query_scalar(
            "SELECT c.name FROM customers.departure_contacts l \
             JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
             WHERE l.workspace_id = $1 AND l.departure_id = $2 AND l.contact_id = $3 \
             AND l.left_at IS NOT NULL AND c.anonymized_at IS NULL \
             AND NOT EXISTS (SELECT FROM customers.departure_requests r WHERE r.kind = 'erasure' \
             AND r.departure_id = l.departure_id AND r.contact_id = l.contact_id)",
        )
        .bind(departed.workspace_id)
        .bind(departed.departure_id)
        .bind(departed.contact_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("contact"))?;
        let name = name_for_the_broker(&mut tx, &self.encryption, departed, &current).await?;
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
        .bind(self.encryption.encrypt(&name_context(id), &name)?)
        .bind(new.note)
        .bind(author)
        .bind(actor.user_id())
        .bind(now)
        .bind(clock::business_date(now) + Duration::days(DAYS_TO_ANSWER))
        .execute(&mut *tx)
        .await?;
        // A new id also when the same words were still open: the agency reads the audit, and the same
        // id twice would tell that the broker did not answer yet.
        let audit = customer_request_recorded(actor, departed.contact_id, id, new.kind)?;
        outbox::publish(&mut tx, &audit).await?;
        let storage_keys = match new.kind {
            CustomerRequestKind::Correction => Vec::new(),
            CustomerRequestKind::Erasure => {
                erase_copy(&mut tx, departed, (id, actor.user_id()), now).await?
            }
        };
        tx.commit().await?;
        Ok(storage_keys)
    }

    async fn list(
        &self,
        user_id: Uuid,
        departure_id: Uuid,
        today: Date,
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
        // One without words and without an answer was about somebody who was already erased.
        // The ones with a term first, so that no other pushes them out of the page.
        let last_day = last_day("$3");
        let rows: Vec<RequestRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT r.id, r.kind, r.customer_name, r.note, r.created_at, {last_day} AS answer_until, r.answer, r.answered_at, \
             r.contest_reason, p.arrived_at IS NOT NULL AS has_arrived, there.id AS arrived_contact_id \
             FROM customers.departure_requests r \
             LEFT JOIN customers.departure_packages p ON p.departure_id = r.departure_id AND p.contact_id = r.contact_id \
             LEFT JOIN customers.arrivals a ON a.package_id = p.id \
             LEFT JOIN customers.contacts there ON there.id = a.contact_id AND there.deleted_at IS NULL \
             WHERE r.departure_id = $1 AND (r.answer IS NOT NULL OR r.customer_name IS NOT NULL) \
             ORDER BY r.answer IS NOT NULL, \
             CASE WHEN r.kind = 'erasure' AND r.answer IS NULL AND p.arrived_at IS NULL THEN {last_day} END, \
             r.created_at DESC, r.id LIMIT $2"
        )))
        .bind(departure_id)
        .bind(MAX_REQUESTS)
        .bind(today)
        .fetch_all(&self.pool)
        .await?;
        let rows = rows.into_iter();
        let requests = rows.map(|row| row.into_request(&self.encryption));
        requests.collect::<Result<_, _>>().map(Some)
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
    ) -> Result<(), UseCaseError> {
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
        let (kind, last_day, is_open): (String, Date, bool) =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT r.kind, {}, r.answer IS NULL AND r.customer_name IS NOT NULL \
                 FROM customers.departure_requests r WHERE r.id = $1 FOR UPDATE",
                last_day("$2")
            )))
            .bind(key.request_id)
            .bind(today)
            .fetch_one(&mut *tx)
            .await?;
        let is_erasure = kind == CustomerRequestKind::Erasure.as_str();
        if !is_open {
            return Err(refused("Este pedido já foi respondido."));
        }
        let (answer, reason) = match &reply {
            CustomerRequestReply::Done
                if is_erasure && has_arrived && !is_erased_there(&mut tx, departed).await? =>
            {
                return Err(refused(
                    "Este cliente já está na sua conta. Responda a ele e, se for o caso, anonimize no cadastro.",
                ));
            }
            CustomerRequestReply::Done => (CustomerRequestAnswer::Done, None),
            CustomerRequestReply::Contested { .. } if !is_erasure => {
                return Err(UseCaseError::validation(
                    "answer",
                    "Um pedido para corrigir dados não é contestado.",
                ));
            }
            CustomerRequestReply::Contested { .. } if !has_arrived && today > last_day => {
                return Err(refused("O prazo para contestar terminou."));
            }
            CustomerRequestReply::Contested { reason } => {
                (CustomerRequestAnswer::Contested, Some(reason.as_str()))
            }
        };
        if is_erasure && answer == CustomerRequestAnswer::Done {
            erase_what_waits(&mut tx, departed, now).await?;
        }
        close(&mut tx, key.request_id, answer, reason, now).await?;
        // No event: the audit of the agency would tell that the customer waited, and the answer.
        tx.commit().await?;
        Ok(())
    }

    async fn untold(&self, today: Date) -> Result<Vec<UntoldRequest>, UseCaseError> {
        // Another day, or none after the customer arrives, is another text, which needs another id.
        let rows: Vec<UntoldRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT md5(concat_ws(' ', u.id, u.answer_until))::uuid AS email_id, u.* FROM ( \
             SELECT r.id, r.created_at, e.user_id, e.workspace_id, e.member_id, e.id AS departure_id, \
             CASE WHEN r.kind = 'erasure' AND p.arrived_at IS NULL THEN {} END AS answer_until \
             FROM customers.departure_requests r JOIN customers.departures e ON e.id = r.departure_id \
             LEFT JOIN customers.departure_packages p ON p.departure_id = r.departure_id AND p.contact_id = r.contact_id \
             WHERE r.told_at IS NULL AND r.answer IS NULL AND r.customer_name IS NOT NULL) u \
             WHERE u.answer_until IS NULL OR u.answer_until >= $1 ORDER BY u.created_at, u.id",
            last_day("$1")
        )))
        .bind(today)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn is_someone_unreached(&self, since: OffsetDateTime) -> Result<bool, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM customers.departure_requests WHERE told_at IS NULL \
             AND created_at <= $1 AND answer IS NULL AND customer_name IS NOT NULL)",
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
             AND (r.copy_erased_at IS NULL OR ({} < $1 AND p.arrived_at IS NULL)) \
             ORDER BY r.answer_until, r.id",
            last_day("$1")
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
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let has_arrived = hold(&mut tx, due.departed).await?;
        let today = clock::business_date(now);
        let (is_open, last_day, has_copy, recorded_by): (bool, Date, bool, Uuid) =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT r.answer IS NULL, {}, r.copy_erased_at IS NULL, r.recorded_by_user_id \
                 FROM customers.departure_requests r WHERE r.id = $1 FOR UPDATE",
                last_day("$2")
            )))
            .bind(due.request_id)
            .bind(today)
            .fetch_one(&mut *tx)
            .await?;
        if is_open && !has_arrived && today > last_day {
            erase_what_waits(&mut tx, due.departed, now).await?;
            let answer = CustomerRequestAnswer::Expired;
            close(&mut tx, due.request_id, answer, None, now).await?;
        }
        let storage_keys = if has_copy {
            erase_copy(&mut tx, due.departed, (due.request_id, recorded_by), now).await?
        } else {
            Vec::new()
        };
        tx.commit().await?;
        Ok(storage_keys)
    }
}
