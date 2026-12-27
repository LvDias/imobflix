use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::postgres::PgRow;
use sqlx::{AssertSqlSafe, FromRow, PgConnection, PgPool, Postgres, Row, Transaction};
use time::{Date, Duration, OffsetDateTime};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use uuid::Uuid;

use crate::application::repositories::traits::{
    Asked, Change, Ending, LockedRequest, NewRequest, Party, RequestRepository, Situation,
};
use crate::enterprise::entities::{
    AddressRequest, EndCause, Reason, Status, first_day_after_refusal,
};

/// Whoever may wait for a lock holds a connection of the pool of the whole API, and who has a request locked asks the
/// numbers through one more. So few wait at a time, and the others wait here, without a connection.
const WAITING_AT_A_TIME: usize = 2;
const PER_DAY: i64 = 10;
const WAITING_FOR_ONE_CAPTOR: i64 = 5;

pub(super) const COLUMNS: &str = "r.id, r.offer_id, r.property_code, r.captor_workspace_id, r.asker_workspace_id, r.asker_name, \
     r.asker_creci, r.asker_whatsapp, r.reason, r.status, r.asked_at, r.expires_at, r.answered_at, \
     r.answered_by_member_id, r.released_until, r.reader_epoch, r.captor_epoch, r.asker_epoch, r.ended_at, r.end_cause, \
     r.version, ARRAY(SELECT o.opened_on FROM catalogue.address_openings o WHERE o.request_id = r.id ORDER BY 1) AS opened_on";

/// Live and past its date. `$1` is now.
const PAST_DATE: &str = "(r.status = 'open' AND r.expires_at <= $1::timestamptz OR r.status = 'released' \
     AND r.released_until < ($1::timestamptz AT TIME ZONE 'America/Sao_Paulo')::date)";

pub struct PostgresRequestRepository {
    pool: PgPool,
    turns: Arc<Semaphore>,
}

impl PostgresRequestRepository {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            turns: Arc::new(Semaphore::new(WAITING_AT_A_TIME)),
        }
    }

    /// Before the connection. Never asked for by who already has one.
    async fn turn(&self) -> Result<OwnedSemaphorePermit, UseCaseError> {
        let turn = self.turns.clone().acquire_owned().await;
        turn.map_err(|error| UseCaseError::Internal(error.to_string()))
    }
}

fn unknown_word(column: &str) -> sqlx::Error {
    sqlx::Error::ColumnDecode {
        index: column.into(),
        source: "unknown word".into(),
    }
}

impl FromRow<'_, PgRow> for AddressRequest {
    fn from_row(row: &PgRow) -> Result<Self, sqlx::Error> {
        let reason: String = row.try_get("reason")?;
        let status: String = row.try_get("status")?;
        let end_cause: Option<String> = row.try_get("end_cause")?;
        Ok(Self {
            id: row.try_get("id")?,
            offer_id: row.try_get("offer_id")?,
            property_code: row.try_get("property_code")?,
            captor_workspace_id: row.try_get("captor_workspace_id")?,
            asker_workspace_id: row.try_get("asker_workspace_id")?,
            asker_name: row.try_get("asker_name")?,
            asker_creci: row.try_get("asker_creci")?,
            asker_whatsapp: row.try_get("asker_whatsapp")?,
            reason: Reason::parse(&reason).ok_or_else(|| unknown_word("reason"))?,
            status: Status::parse(&status).ok_or_else(|| unknown_word("status"))?,
            asked_at: row.try_get("asked_at")?,
            expires_at: row.try_get("expires_at")?,
            answered_at: row.try_get("answered_at")?,
            answered_by_member_id: row.try_get("answered_by_member_id")?,
            released_until: row.try_get("released_until")?,
            reader_epoch: row.try_get("reader_epoch")?,
            captor_epoch: row.try_get("captor_epoch")?,
            asker_epoch: row.try_get("asker_epoch")?,
            ended_at: row.try_get("ended_at")?,
            end_cause: end_cause
                .map(|cause| EndCause::parse(&cause).ok_or_else(|| unknown_word("end_cause")))
                .transpose()?,
            version: row.try_get("version")?,
            opened_on: row.try_get("opened_on")?,
        })
    }
}

impl Party {
    /// The column of the own account, and never the other one.
    fn column(self) -> (&'static str, Uuid) {
        match self {
            Party::Asker(id) => ("r.asker_workspace_id", id),
            Party::Captor(id) => ("r.captor_workspace_id", id),
        }
    }
}

fn selected(condition: &str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM catalogue.address_requests r WHERE {condition}"
    ))
}

/// Every ending that is not of a person. `$1` is now and `$2` the cause.
fn ending(condition: &str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!(
        "UPDATE catalogue.address_requests r SET status = CASE r.status WHEN 'open' THEN 'cancelled' ELSE 'ended' END, \
         end_cause = CASE WHEN {PAST_DATE} THEN 'date' ELSE $2::text END, \
         ended_at = CASE WHEN NOT {PAST_DATE} THEN $1::timestamptz WHEN r.status = 'open' THEN r.expires_at \
         ELSE ((r.released_until + 1)::timestamp AT TIME ZONE 'America/Sao_Paulo') - interval '1 microsecond' END, \
         asker_whatsapp = NULL, version = r.version + 1 \
         WHERE r.status IN ('open', 'released') AND ({condition})"
    ))
}

async fn end_in(
    conn: &mut PgConnection,
    which: Ending<'_>,
    now: OffsetDateTime,
) -> Result<u64, UseCaseError> {
    let query = match which {
        Ending::Request(id, cause) => sqlx::query(ending("r.id = $3"))
            .bind(now)
            .bind(cause.as_str())
            .bind(id),
        Ending::Offer(offer_id) => sqlx::query(ending("r.offer_id = $3"))
            .bind(now)
            .bind(EndCause::OfferClosed.as_str())
            .bind(offer_id),
        Ending::Reader {
            offer_id,
            workspace_id,
            epoch,
            cause,
        } => sqlx::query(ending(
            "r.offer_id = $3 AND r.asker_workspace_id = $4 AND r.reader_epoch < $5",
        ))
        .bind(now)
        .bind(cause.as_str())
        .bind(offer_id)
        .bind(workspace_id)
        .bind(epoch),
        Ending::PastDate => sqlx::query(ending(PAST_DATE))
            .bind(now)
            .bind(EndCause::Date.as_str()),
        Ending::Accounts(accounts, at) => sqlx::query(ending(
            "(r.captor_workspace_id = ANY ($3) OR r.asker_workspace_id = ANY ($3)) AND r.asked_at <= $4",
        ))
        .bind(now)
        .bind(EndCause::Participation.as_str())
        .bind(accounts.to_vec())
        .bind(at),
        Ending::OldNumbers(numbers) => {
            let (accounts, epochs): (Vec<Uuid>, Vec<i64>) = numbers.iter().unzip();
            sqlx::query(ending(
                "EXISTS (SELECT 1 FROM unnest($3::uuid[], $4::bigint[]) AS account (id, epoch) \
                 WHERE account.id = r.captor_workspace_id AND account.epoch > r.captor_epoch \
                 OR account.id = r.asker_workspace_id AND account.epoch > r.asker_epoch)",
            ))
            .bind(now)
            .bind(EndCause::Participation.as_str())
            .bind(accounts)
            .bind(epochs)
        }
    };
    Ok(query.execute(conn).await?.rows_affected())
}

struct PostgresLockedRequest {
    tx: Transaction<'static, Postgres>,
    request: AddressRequest,
    _turn: OwnedSemaphorePermit,
}

#[async_trait]
impl LockedRequest for PostgresLockedRequest {
    fn request(&self) -> &AddressRequest {
        &self.request
    }

    async fn change(self: Box<Self>, change: Change) -> Result<AddressRequest, UseCaseError> {
        let mut locked = *self;
        let answer = change.answer.as_ref();
        let released = answer.and_then(|answer| answer.released);
        let end_cause = change.ended.and_then(|(_, cause)| cause);
        let changed: AddressRequest = sqlx::query_as(AssertSqlSafe(format!(
            "UPDATE catalogue.address_requests r SET status = $2::text, \
             asker_whatsapp = CASE WHEN $2::text = 'released' THEN r.asker_whatsapp END, \
             answered_at = coalesce($3, r.answered_at), \
             answered_by_member_id = coalesce($4, r.answered_by_member_id), \
             owner_agreed_version = coalesce($5, r.owner_agreed_version), \
             released_until = coalesce($6, r.released_until), \
             ended_at = $7, end_cause = $8, version = r.version + 1 \
             WHERE r.id = $1 AND r.status IN ('open', 'released') RETURNING {COLUMNS}"
        )))
        .bind(locked.request.id)
        .bind(change.status.as_str())
        .bind(answer.map(|answer| answer.at))
        .bind(answer.map(|answer| answer.member_id))
        .bind(released.map(|(version, _)| version))
        .bind(released.map(|(_, until)| until))
        .bind(change.ended.map(|(at, _)| at))
        .bind(end_cause.map(EndCause::as_str))
        .fetch_one(&mut *locked.tx)
        .await?;
        outbox::publish(&mut locked.tx, &change.record).await?;
        locked.tx.commit().await?;
        Ok(changed)
    }

    async fn open_address(
        self: Box<Self>,
        now: OffsetDateTime,
        member_id: Uuid,
        record: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut locked = *self;
        sqlx::query(
            "INSERT INTO catalogue.address_openings (request_id, opened_on, opened_by_member_id) \
             VALUES ($1, $2, $3) ON CONFLICT (request_id, opened_on) DO NOTHING",
        )
        .bind(locked.request.id)
        .bind(clock::business_date(now))
        .bind(member_id)
        .execute(&mut *locked.tx)
        .await?;
        sqlx::query(
            "UPDATE catalogue.address_requests SET asker_seen_at = $2 WHERE id = $1 AND asker_seen_at IS NULL",
        )
        .bind(locked.request.id)
        .bind(now)
        .execute(&mut *locked.tx)
        .await?;
        outbox::publish(&mut locked.tx, &record).await?;
        locked.tx.commit().await?;
        Ok(())
    }
}

#[async_trait]
impl RequestRepository for PostgresRequestRepository {
    async fn find(&self, party: Party, id: Uuid) -> Result<Option<AddressRequest>, UseCaseError> {
        let (column, workspace_id) = party.column();
        let found = sqlx::query_as(selected(&format!("r.id = $1 AND {column} = $2")))
            .bind(id)
            .bind(workspace_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(found)
    }

    async fn by_action(
        &self,
        asker_workspace_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<AddressRequest>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        Ok(of_action(&mut conn, asker_workspace_id, action_id).await?)
    }

    async fn latest(
        &self,
        asker_workspace_id: Uuid,
        offer_id: Uuid,
    ) -> Result<Option<AddressRequest>, UseCaseError> {
        let found = sqlx::query_as(selected(
            "r.asker_workspace_id = $1 AND r.offer_id = $2 ORDER BY r.asked_at DESC, r.id DESC LIMIT 1",
        ))
        .bind(asker_workspace_id)
        .bind(offer_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(found)
    }

    async fn list(
        &self,
        party: Party,
        situation: Option<Situation>,
        page: PageRequest,
        now: OffsetDateTime,
    ) -> Result<(Vec<AddressRequest>, u64), UseCaseError> {
        let (column, workspace_id) = party.column();
        let live = |status: &str| format!("r.status = '{status}' AND NOT {PAST_DATE}");
        let situation = match situation {
            None => "$1::timestamptz IS NOT NULL".into(),
            Some(Situation::Open) => live("open"),
            Some(Situation::Released) => live("released"),
            Some(Situation::Closed) => {
                format!("(r.status NOT IN ('open', 'released') OR {PAST_DATE})")
            }
        };
        let condition = format!("{column} = $2 AND {situation}");
        let requests = sqlx::query_as(selected(&format!(
            "{condition} ORDER BY r.asked_at DESC, r.id DESC LIMIT $3 OFFSET $4"
        )))
        .bind(now)
        .bind(workspace_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let total: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT count(*) FROM catalogue.address_requests r WHERE {condition}"
        )))
        .bind(now)
        .bind(workspace_id)
        .fetch_one(&self.pool)
        .await?;
        Ok((requests, total.unsigned_abs()))
    }

    async fn waiting(
        &self,
        captor_workspace_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<u64, UseCaseError> {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM catalogue.address_requests \
             WHERE captor_workspace_id = $1 AND status = 'open' AND expires_at > $2",
        )
        .bind(captor_workspace_id)
        .bind(now)
        .fetch_one(&self.pool)
        .await?;
        Ok(waiting.unsigned_abs())
    }

    async fn unseen(
        &self,
        party: Party,
        now: OffsetDateTime,
    ) -> Result<Vec<AddressRequest>, UseCaseError> {
        let (column, workspace_id) = party.column();
        let news = match party {
            Party::Asker(_) => "r.status = 'released' AND r.asker_seen_at IS NULL",
            Party::Captor(_) => "r.status = 'open' AND r.captor_seen_at IS NULL",
        };
        let requests = sqlx::query_as(selected(&format!(
            "{column} = $2 AND {news} AND NOT {PAST_DATE} \
             ORDER BY coalesce(r.answered_at, r.asked_at), r.id LIMIT 5"
        )))
        .bind(now)
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(requests)
    }

    /// It never waits for a row that somebody is changing: that one is marked by the next reading.
    async fn mark_seen(
        &self,
        party: Party,
        ids: &[Uuid],
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let (sql, workspace_id) = match party {
            Party::Asker(id) => (
                "UPDATE catalogue.address_requests SET asker_seen_at = $3 WHERE id IN \
                 (SELECT id FROM catalogue.address_requests WHERE id = ANY ($1) AND asker_workspace_id = $2 \
                 AND asker_seen_at IS NULL AND status = 'released' FOR UPDATE SKIP LOCKED)",
                id,
            ),
            Party::Captor(id) => (
                "UPDATE catalogue.address_requests SET captor_seen_at = $3 WHERE id IN \
                 (SELECT id FROM catalogue.address_requests WHERE id = ANY ($1) AND captor_workspace_id = $2 \
                 AND captor_seen_at IS NULL AND status = 'open' FOR UPDATE SKIP LOCKED)",
                id,
            ),
        };
        sqlx::query(sql)
            .bind(ids)
            .bind(workspace_id)
            .bind(now)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn ask(&self, new: NewRequest) -> Result<Asked, UseCaseError> {
        let request = &new.request;
        let Some(asker) = request.asker_workspace_id else {
            return Err(UseCaseError::Internal("a request without an asker".into()));
        };
        let now = request.asked_at;
        let _turn = self.turn().await?;
        let mut tx = self.pool.begin().await?;
        // Two of the same account at the same instant never pass a number together.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('catalogue.asking:' || $1::text, 0))",
        )
        .bind(asker)
        .execute(&mut *tx)
        .await?;
        if let Some(first) = of_action(&mut tx, asker, new.action_id).await? {
            return Ok(Asked::Stored(Box::new(first)));
        }
        if let Some((id, cause)) = new.dead {
            end_in(&mut tx, Ending::Request(id, cause), now).await?;
        }
        sqlx::query(ending(&format!(
            "r.asker_workspace_id = $3 AND r.offer_id = $4 AND {PAST_DATE}"
        )))
        .bind(now)
        .bind(EndCause::Date.as_str())
        .bind(asker)
        .bind(request.offer_id)
        .execute(&mut *tx)
        .await?;

        let (is_live, refused_on): (bool, Option<Date>) = sqlx::query_as(
            "SELECT coalesce(bool_or(status IN ('open', 'released')), false), \
             max((answered_at AT TIME ZONE 'America/Sao_Paulo')::date) FILTER (WHERE status = 'refused') \
             FROM catalogue.address_requests WHERE asker_workspace_id = $1 AND offer_id = $2",
        )
        .bind(asker)
        .bind(request.offer_id)
        .fetch_one(&mut *tx)
        .await?;
        if is_live {
            return Ok(Asked::AlreadyLive);
        }
        let today = clock::business_date(now);
        if let Some(from) = refused_on.map(first_day_after_refusal)
            && today < from
        {
            return Ok(Asked::OnlyFrom(from));
        }
        let day_start = clock::next_business_day_start(now) - Duration::DAY;
        let (of_day, waiting): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE asked_at >= $2), \
             count(*) FILTER (WHERE captor_workspace_id = $3 AND status = 'open' AND expires_at > $4) \
             FROM catalogue.address_requests WHERE asker_workspace_id = $1",
        )
        .bind(asker)
        .bind(day_start)
        .bind(request.captor_workspace_id)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        if of_day >= PER_DAY {
            return Ok(Asked::DayIsFull);
        }
        if waiting >= WAITING_FOR_ONE_CAPTOR {
            return Ok(Asked::CaptorHasTooMany);
        }

        sqlx::query(
            "INSERT INTO catalogue.address_requests (id, action_id, offer_id, property_code, captor_workspace_id, \
             asker_workspace_id, asked_by_member_id, asker_name, asker_creci, asker_whatsapp, reason, status, asked_at, \
             expires_at, reader_epoch, captor_epoch, asker_epoch, version) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'open', $12, $13, $14, $15, $16, 1)",
        )
        .bind(request.id)
        .bind(new.action_id)
        .bind(request.offer_id)
        .bind(request.property_code)
        .bind(request.captor_workspace_id)
        .bind(asker)
        .bind(new.asked_by_member_id)
        .bind(&request.asker_name)
        .bind(&request.asker_creci)
        .bind(&request.asker_whatsapp)
        .bind(request.reason.as_str())
        .bind(request.asked_at)
        .bind(request.expires_at)
        .bind(request.reader_epoch)
        .bind(request.captor_epoch)
        .bind(request.asker_epoch)
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, &new.record).await?;
        tx.commit().await?;
        Ok(Asked::Stored(Box::new(new.request)))
    }

    async fn lock(
        &self,
        party: Party,
        id: Uuid,
    ) -> Result<Option<Box<dyn LockedRequest>>, UseCaseError> {
        let turn = self.turn().await?;
        let (column, workspace_id) = party.column();
        let mut tx = self.pool.begin().await?;
        let found: Option<AddressRequest> = sqlx::query_as(selected(&format!(
            "r.id = $1 AND {column} = $2 FOR UPDATE OF r"
        )))
        .bind(id)
        .bind(workspace_id)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(request) = found else {
            return Ok(None);
        };
        Ok(Some(Box::new(PostgresLockedRequest {
            tx,
            request,
            _turn: turn,
        })))
    }

    async fn end(&self, which: Ending<'_>, now: OffsetDateTime) -> Result<u64, UseCaseError> {
        let _turn = self.turn().await?;
        let mut tx = self.pool.begin().await?;
        // Two servers that end many rows in two orders would wait for each other.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('catalogue.endings', 0))")
            .execute(&mut *tx)
            .await?;
        let ended = end_in(&mut tx, which, now).await?;
        tx.commit().await?;
        Ok(ended)
    }

    async fn live_accounts(&self) -> Result<BTreeSet<Uuid>, UseCaseError> {
        let accounts: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT side.id FROM catalogue.address_requests r \
             CROSS JOIN LATERAL (VALUES (r.captor_workspace_id), (r.asker_workspace_id)) AS side (id) \
             WHERE r.status IN ('open', 'released')",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(accounts.into_iter().collect())
    }
}

async fn of_action(
    conn: &mut PgConnection,
    asker_workspace_id: Uuid,
    action_id: Uuid,
) -> Result<Option<AddressRequest>, sqlx::Error> {
    sqlx::query_as(selected("r.asker_workspace_id = $1 AND r.action_id = $2"))
        .bind(asker_workspace_id)
        .bind(action_id)
        .fetch_optional(conn)
        .await
}
