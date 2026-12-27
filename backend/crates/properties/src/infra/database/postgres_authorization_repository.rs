use std::sync::Arc;

use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::{FileType, OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgExecutor, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::captor_notice::{Told, tell_captor};
use super::catalogue_epoch;
use super::owner_lock::{OwnerLock, has_all, refuse_brought_by_another};
use super::postgres_document_repository::{find_property, hold_property};
use super::property_row::stored;
use super::seen_by::{bind_seen, seen as seen_by};
use super::write_door::WriteDoor;
use crate::application::repositories::traits::{
    AuthorizationChange, AuthorizationEvent, AuthorizationNotice, AuthorizationRepository,
    AuthorizationUpdate,
};
use crate::application::scope::SeenBy;
use crate::enterprise::entities::{
    Authorization, AuthorizationRecord, Fee, SignedFile, Terms, noticed_until, property_code,
};
use crate::enterprise::value_objects::{
    AuthorizationEventKind, AuthorizationField, PriceKind, Purpose,
};

const MAX_AUTHORIZATIONS: i64 = 100;
const SELECT: &str = "SELECT a.*, ARRAY(SELECT s.contact_id FROM properties.authorization_signers s \
     WHERE s.workspace_id = a.workspace_id AND s.authorization_id = a.id) AS signer_ids \
     FROM properties.authorizations a";

pub struct PostgresAuthorizationRepository {
    pool: PgPool,
    door: WriteDoor,
    owner_lock: Arc<dyn OwnerLock>,
}

impl PostgresAuthorizationRepository {
    pub fn new(door: impl Into<WriteDoor>, owner_lock: Arc<dyn OwnerLock>) -> Self {
        let door = door.into();
        Self {
            pool: door.pool.clone(),
            door,
            owner_lock,
        }
    }

    /// After the door, the customers first and then the property (ADR 0004).
    async fn hold(
        &self,
        conn: &mut PgConnection,
        update: &AuthorizationUpdate<'_>,
    ) -> Result<(), UseCaseError> {
        let (writer, entering) = (update.writer, update.entering);
        let record = update.authorization.record();
        let held = self.owner_lock.hold(conn, writer.actor, entering).await?;
        if !has_all(&held, &entering.seen) {
            return Err(UseCaseError::validation("signer_ids", GONE));
        }
        if !has_all(&held, &entering.referred) {
            return Err(UseCaseError::Refused(NOT_NOW.into()));
        }
        hold_property(conn, writer, record.property_id).await?;
        refuse_brought_by_another(writer, &held, ("signer_ids", &entering.ids()), OF_ANOTHER)?;
        check_signers(conn, update).await?;
        if update.is_new_purpose {
            check_purpose(conn, record).await?;
        }
        Ok(())
    }

    async fn hold_room(
        &self,
        conn: &mut PgConnection,
        update: &AuthorizationUpdate<'_>,
    ) -> Result<(), UseCaseError> {
        self.hold(conn, update).await?;
        let record = update.authorization.record();
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.authorizations \
             WHERE workspace_id = $1 AND property_id = $2",
        )
        .bind(record.workspace_id)
        .bind(record.property_id)
        .fetch_one(conn)
        .await?;
        if count >= MAX_AUTHORIZATIONS {
            return Err(UseCaseError::Refused(
                "Este imóvel já tem 100 autorizações e não recebe outra.".into(),
            ));
        }
        Ok(())
    }
}

const GONE: &str = "Este cliente não está mais cadastrado.";
/// One text for every reason: the person does not see who it is about.
const NOT_NOW: &str = "Este proprietário não pode entrar na autorização agora. Fale com o titular ou um administrador.";
const OF_ANOTHER: &str = "Este cliente não foi trazido pelo corretor deste imóvel. A autorização de um imóvel de corretor só aceita clientes que ele trouxe.";
const NOT_AN_OWNER: &str =
    "Esta pessoa não é mais proprietária deste imóvel. Confira quem deu a autorização.";

async fn check_signers(
    conn: &mut PgConnection,
    update: &AuthorizationUpdate<'_>,
) -> Result<(), UseCaseError> {
    let (added, referred) = (update.entering.ids(), &update.entering.referred);
    if added.is_empty() {
        return Ok(());
    }
    let record = update.authorization.record();
    let owners: Vec<Uuid> = sqlx::query_scalar(
        "SELECT contact_id FROM properties.owners WHERE workspace_id = $1 AND property_id = $2",
    )
    .bind(record.workspace_id)
    .bind(record.property_id)
    .fetch_all(conn)
    .await?;
    let refuse = |message| Err(UseCaseError::validation("signer_ids", message));
    // They were an owner when the page gave their reference.
    if !referred.iter().all(|id| owners.contains(id)) {
        return Err(UseCaseError::Refused(NOT_AN_OWNER.into()));
    }
    if owners.is_empty() {
        return refuse("Adicione um proprietário ao imóvel antes de registrar a autorização.");
    }
    if !added.iter().all(|id| owners.contains(id)) {
        return refuse("Escolha entre os proprietários deste imóvel.");
    }
    Ok(())
}

async fn check_purpose(
    conn: &mut PgConnection,
    record: &AuthorizationRecord,
) -> Result<(), UseCaseError> {
    let purpose: String = sqlx::query_scalar(
        "SELECT purpose FROM properties.properties WHERE workspace_id = $1 AND id = $2",
    )
    .bind(record.workspace_id)
    .bind(record.property_id)
    .fetch_one(conn)
    .await?;
    let of_property = stored("properties.purpose", Purpose::parse(&purpose))?;
    let given = record.terms.purpose;
    if PriceKind::ALL
        .iter()
        .any(|kind| given.has(*kind) && !of_property.has(*kind))
    {
        return Err(UseCaseError::validation(
            "purpose",
            "A autorização tem de ser para uma finalidade do imóvel.",
        ));
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct AuthorizationRow {
    id: Uuid,
    workspace_id: Uuid,
    property_id: Uuid,
    action_id: Uuid,
    purpose: String,
    given_to: String,
    is_exclusive: bool,
    exclusive_until: Option<Date>,
    starts_on: Date,
    ends_on: Option<Date>,
    ended_on: Option<Date>,
    fee_cents: Option<i64>,
    fee_percentage: Option<Decimal>,
    file_name: Option<String>,
    storage_key: Option<String>,
    content_type: Option<String>,
    size_bytes: Option<i64>,
    sent_at: Option<OffsetDateTime>,
    anonymized_signers: i16,
    registered_by_member_id: Uuid,
    version: i64,
    created_at: OffsetDateTime,
    signer_ids: Vec<Uuid>,
}

impl TryFrom<AuthorizationRow> for Authorization {
    type Error = UseCaseError;

    fn try_from(row: AuthorizationRow) -> Result<Self, UseCaseError> {
        let file = match (
            row.file_name,
            row.storage_key,
            row.content_type,
            row.size_bytes,
            row.sent_at,
        ) {
            (
                Some(file_name),
                Some(storage_key),
                Some(file_type),
                Some(size_bytes),
                Some(sent_at),
            ) => Some(SignedFile {
                file_name,
                storage_key,
                file_type: stored("authorizations.content_type", FileType::parse(&file_type))?,
                size_bytes,
                sent_at,
            }),
            _ => None,
        };
        let of_percentage = |percentage: Decimal| Fee::Percentage(percentage.normalize());
        Ok(Self::restore(AuthorizationRecord {
            id: row.id,
            workspace_id: row.workspace_id,
            property_id: row.property_id,
            action_id: row.action_id,
            terms: Terms {
                purpose: stored("authorizations.purpose", Purpose::parse(&row.purpose))?,
                given_to: row.given_to,
                is_exclusive: row.is_exclusive,
                exclusive_until: row.exclusive_until,
                starts_on: row.starts_on,
                ends_on: row.ends_on,
                fee: (row.fee_cents.map(Fee::Amount)).or(row.fee_percentage.map(of_percentage)),
            },
            signer_ids: row.signer_ids,
            anonymized_signers: row.anonymized_signers,
            file,
            ended_on: row.ended_on,
            registered_by_member_id: row.registered_by_member_id,
            version: row.version,
            created_at: row.created_at,
        }))
    }
}

#[derive(sqlx::FromRow)]
struct ChangeRow {
    kind: String,
    fields: Vec<String>,
    member_id: Option<Uuid>,
    occurred_at: OffsetDateTime,
}

impl TryFrom<ChangeRow> for AuthorizationChange {
    type Error = UseCaseError;

    fn try_from(row: ChangeRow) -> Result<Self, UseCaseError> {
        let field = |name: &String| {
            stored(
                "authorization_events.fields",
                AuthorizationField::parse(name),
            )
        };
        let kind = AuthorizationEventKind::parse(&row.kind);
        Ok(Self {
            event: AuthorizationEvent {
                kind: stored("authorization_events.kind", kind)?,
                fields: row.fields.iter().map(field).collect::<Result<_, _>>()?,
            },
            member_id: row.member_id,
            occurred_at: row.occurred_at,
        })
    }
}

async fn repeated(
    executor: impl PgExecutor<'_>,
    record: &AuthorizationRecord,
) -> Result<Option<Authorization>, UseCaseError> {
    let row: Option<AuthorizationRow> = sqlx::query_as(AssertSqlSafe(format!(
        "{SELECT} WHERE a.workspace_id = $1 AND a.property_id = $2 \
         AND a.registered_by_member_id = $3 AND a.action_id = $4"
    )))
    .bind(record.workspace_id)
    .bind(record.property_id)
    .bind(record.registered_by_member_id)
    .bind(record.action_id)
    .fetch_optional(executor)
    .await?;
    row.map(TryInto::try_into).transpose()
}

/// What may change after it was registered, in the order of the columns of both statements.
macro_rules! bind_changeable {
    ($query:expr, $record:expr) => {{
        let (terms, file) = (&$record.terms, $record.file.as_ref());
        let (cents, percentage) = match terms.fee {
            Some(Fee::Amount(cents)) => (Some(cents), None),
            Some(Fee::Percentage(percentage)) => (None, Some(percentage)),
            None => (None, None),
        };
        $query
            .bind(terms.purpose.as_str())
            .bind(&terms.given_to)
            .bind(terms.is_exclusive)
            .bind(terms.exclusive_until)
            .bind(terms.starts_on)
            .bind(terms.ends_on)
            .bind($record.ended_on)
            .bind(cents)
            .bind(percentage)
            .bind(file.map(|file| &file.file_name))
            .bind(file.map(|file| &file.storage_key))
            .bind(file.map(|file| file.file_type.as_str()))
            .bind(file.map(|file| file.size_bytes))
            .bind(file.map(|file| file.sent_at))
    }};
}

async fn insert_signers(
    conn: &mut PgConnection,
    record: &AuthorizationRecord,
    ids: &[Uuid],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO properties.authorization_signers (workspace_id, authorization_id, contact_id) \
         SELECT $1, $2, contact_id FROM unnest($3::uuid[]) AS contact_id",
    )
    .bind(record.workspace_id)
    .bind(record.id)
    .bind(ids)
    .execute(conn)
    .await?;
    Ok(())
}

async fn record_event(
    conn: &mut PgConnection,
    update: &AuthorizationUpdate<'_>,
) -> Result<(), UseCaseError> {
    let record = update.authorization.record();
    let fields = update.event.fields.iter().map(|field| field.as_str());
    sqlx::query(
        "INSERT INTO properties.authorization_events \
         (id, workspace_id, authorization_id, kind, fields, member_id, occurred_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::now_v7())
    .bind(record.workspace_id)
    .bind(record.id)
    .bind(update.event.kind.as_str())
    .bind(fields.collect::<Vec<_>>())
    .bind(update.member_id)
    .bind(clock::now())
    .execute(&mut *conn)
    .await?;
    let told = [Told::Authorization];
    tell_captor(&mut *conn, update.writer, record.property_id, &told).await?;
    outbox::publish(conn, &update.audit).await
}

/// The one that counts is the one of `situations`: the last to start of the ones that started.
fn noticed() -> String {
    format!(
        "SELECT property_id, code_number, title, ends_on, \
     array_agg(kind ORDER BY kind DESC) AS kinds FROM (\
     SELECT DISTINCT ON (p.id, kind.name) a.id, a.ends_on, a.ended_on, kind.name AS kind, \
     p.id AS property_id, p.code_number, p.title \
     FROM properties.authorizations a JOIN properties.properties p \
     ON p.workspace_id = a.workspace_id AND p.id = a.property_id \
     JOIN (VALUES ('sale'), ('rent')) AS kind (name) \
     ON a.purpose IN (kind.name, 'sale_and_rent') AND p.purpose IN (kind.name, 'sale_and_rent') \
     WHERE a.workspace_id = $1 AND a.starts_on <= $2 AND p.deleted_at IS NULL \
     AND p.status IN ('available', 'reserved') AND {} \
     ORDER BY p.id, kind.name, a.starts_on DESC, a.created_at DESC, a.id DESC) current \
     WHERE ended_on IS NULL AND ends_on <= $3 \
     GROUP BY id, property_id, code_number, title, ends_on",
        seen_by("p", 4)
    )
}

#[derive(sqlx::FromRow)]
struct NoticeRow {
    property_id: Uuid,
    code_number: i32,
    title: String,
    ends_on: Date,
    kinds: Vec<String>,
}

impl TryFrom<NoticeRow> for AuthorizationNotice {
    type Error = UseCaseError;

    fn try_from(row: NoticeRow) -> Result<Self, UseCaseError> {
        let kind = |name: &String| stored("authorizations.purpose", PriceKind::parse(name));
        Ok(Self {
            property_id: row.property_id,
            code: property_code(row.code_number),
            title: row.title,
            kinds: row.kinds.iter().map(kind).collect::<Result<_, _>>()?,
            ends_on: row.ends_on,
        })
    }
}

#[async_trait]
impl AuthorizationRepository for PostgresAuthorizationRepository {
    async fn list(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Vec<Authorization>, UseCaseError> {
        find_property(&self.pool, workspace_id, property_id).await?;
        let rows: Vec<AuthorizationRow> = sqlx::query_as(AssertSqlSafe(format!(
            "{SELECT} WHERE a.workspace_id = $1 AND a.property_id = $2 \
             ORDER BY a.starts_on DESC, a.created_at DESC, a.id DESC"
        )))
        .bind(workspace_id)
        .bind(property_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(TryInto::try_into).collect()
    }

    async fn find_repeated(
        &self,
        one: &Authorization,
    ) -> Result<Option<Authorization>, UseCaseError> {
        repeated(&self.pool, one.record()).await
    }

    async fn check(&self, update: &AuthorizationUpdate<'_>) -> Result<(), UseCaseError> {
        let mut tx = self.door.open(update.writer.actor).await?;
        self.hold_room(&mut tx, update).await?;
        tx.rollback().await?;
        Ok(())
    }

    async fn register(
        &self,
        update: AuthorizationUpdate<'_>,
    ) -> Result<Authorization, UseCaseError> {
        let record = update.authorization.record();
        let mut tx = self.door.open(update.writer.actor).await?;
        self.hold_room(&mut tx, &update).await?;
        if let Some(earlier) = repeated(&mut *tx, record).await? {
            return Ok(earlier);
        }
        let query = sqlx::query(
            "INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, \
             registered_by_member_id, version, created_at, purpose, given_to, is_exclusive, \
             exclusive_until, starts_on, ends_on, ended_on, fee_cents, fee_percentage, file_name, \
             storage_key, content_type, size_bytes, sent_at) VALUES ($1, $2, $3, $4, $5, $6, $7, \
             $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21)",
        )
        .bind(record.id)
        .bind(record.workspace_id)
        .bind(record.property_id)
        .bind(record.action_id)
        .bind(record.registered_by_member_id)
        .bind(record.version)
        .bind(record.created_at);
        bind_changeable!(query, record).execute(&mut *tx).await?;
        insert_signers(&mut tx, record, &record.signer_ids).await?;
        catalogue_epoch::raise_replaced(&mut tx, record.workspace_id, &[record.property_id])
            .await?;
        record_event(&mut tx, &update).await?;
        tx.commit().await?;
        Ok(update.authorization.clone())
    }

    async fn save(&self, update: AuthorizationUpdate<'_>) -> Result<(), UseCaseError> {
        let record = update.authorization.record();
        let mut tx = self.door.open(update.writer.actor).await?;
        self.hold(&mut tx, &update).await?;
        // Also before: one that took the place by its first day leaves no trace when this puts the confirmed one back.
        let of_property = [record.property_id];
        catalogue_epoch::raise_replaced(&mut tx, record.workspace_id, &of_property).await?;
        let query = sqlx::query(
            "UPDATE properties.authorizations SET version = $3, purpose = $4, given_to = $5, \
             is_exclusive = $6, exclusive_until = $7, starts_on = $8, ends_on = $9, ended_on = $10, \
             fee_cents = $11, fee_percentage = $12, file_name = $13, storage_key = $14, \
             content_type = $15, size_bytes = $16, sent_at = $17 \
             WHERE workspace_id = $1 AND id = $2 AND version = $3 - 1",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(record.version);
        let saved = bind_changeable!(query, record).execute(&mut *tx).await?;
        if saved.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("property authorization".into()));
        }
        sqlx::query(
            "DELETE FROM properties.authorization_signers \
             WHERE workspace_id = $1 AND authorization_id = $2 AND contact_id <> ALL ($3)",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(&record.signer_ids)
        .execute(&mut *tx)
        .await?;
        insert_signers(&mut tx, record, &update.entering.ids()).await?;
        catalogue_epoch::raise_replaced(&mut tx, record.workspace_id, &of_property).await?;
        record_event(&mut tx, &update).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_changes(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<AuthorizationChange>, u64), UseCaseError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.authorization_events \
             WHERE workspace_id = $1 AND authorization_id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<ChangeRow> = sqlx::query_as(
            "SELECT kind, fields, member_id, occurred_at FROM properties.authorization_events \
             WHERE workspace_id = $1 AND authorization_id = $2 \
             ORDER BY occurred_at DESC, id DESC LIMIT $3 OFFSET $4",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let changes = rows.into_iter().map(TryInto::try_into);
        Ok((changes.collect::<Result<_, _>>()?, total.unsigned_abs()))
    }

    async fn list_notices(
        &self,
        seen: SeenBy,
        today: Date,
        page: PageRequest,
    ) -> Result<(Vec<AuthorizationNotice>, u64), UseCaseError> {
        let noticed = noticed();
        let sql = format!("SELECT count(*) FROM ({noticed}) noticed");
        let total = sqlx::query_scalar(AssertSqlSafe(sql))
            .bind(seen.workspace_id)
            .bind(today)
            .bind(noticed_until(today));
        let total: i64 = bind_seen!(total, seen).fetch_one(&self.pool).await?;
        let sql = format!("{noticed} ORDER BY ends_on, property_id, id LIMIT $6 OFFSET $7");
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(seen.workspace_id)
            .bind(today)
            .bind(noticed_until(today));
        let rows: Vec<NoticeRow> = bind_seen!(rows, seen)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let notices = rows.into_iter().map(TryInto::try_into);
        Ok((notices.collect::<Result<_, _>>()?, total.unsigned_abs()))
    }

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        outbox::publish(&mut conn, &audit).await
    }
}
