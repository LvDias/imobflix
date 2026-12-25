use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Encryption, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::departure_package::arrival::GIVEN_UP;
use super::departure_package::request;
use super::departure_requests::document_hash;
use super::erasure::{Cause, deals_of, erase, lock_deals_of_person};
use super::owned_properties::OwnedProperties;
use super::postgres_departure_repository::people_of;
use super::postgres_departure_request_repository::copied_since;
use crate::application::audit::original_erased;
use crate::application::repositories::traits::{
    CopyOutside, Departed, FileOutside, KeptOriginals, LostSharedFile, OriginalTermRepository,
    PropertyToCopy, SharedFiles, StoredFile,
};
use crate::enterprise::entities::found_since;
use crate::enterprise::value_objects::original_term;

pub struct PostgresOriginalTermRepository {
    pool: PgPool,
    encryption: Encryption,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresOriginalTermRepository {
    pub fn new(pool: PgPool, encryption: Encryption, properties: Arc<dyn OwnedProperties>) -> Self {
        Self {
            pool,
            encryption,
            properties,
        }
    }
}

/// Of a line `l`: no request to erase the customer or one item, also one that a closed deal keeps or that the agency
/// already accepted. Each is resolved by its own routine: here it would lose who asked.
const NOT_ASKED: &str = "NOT EXISTS (SELECT FROM customers.erasure_requests r WHERE r.workspace_id = l.workspace_id \
     AND r.contact_id = l.contact_id AND r.status = 'open') \
     AND NOT EXISTS (SELECT FROM customers.departure_requests r WHERE r.workspace_id = l.workspace_id \
     AND r.contact_id = l.contact_id AND r.kind = 'erasure' AND r.erasure_request_id IS NULL \
     AND r.copy_erased_at IS NULL) \
     AND NOT EXISTS (SELECT FROM customers.broker_requests r WHERE r.workspace_id = l.workspace_id \
     AND r.contact_id = l.contact_id AND r.waits_for_copy)";

/// Of a line `l`, a customer `c` and a package `k`. $1 is the day of `left_before` and $2 the instant of
/// `checked_until`.
fn is_due() -> String {
    format!(
        "(l.left_at AT TIME ZONE 'America/Sao_Paulo')::date < $1 AND l.original_erased_at IS NULL \
         AND k.checked_at <= $2 AND c.anonymized_at IS NULL AND {NOT_ASKED}"
    )
}

const LEFT: &str = "customers.departure_contacts l \
     JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
     JOIN customers.departure_packages k ON k.departure_id = l.departure_id AND k.contact_id = l.contact_id";

/// Of an arrival `a` and its package `k`: a file was missing, and nobody decided to go on without it. $2 is the
/// instant of `loss_decided_until`.
const ARRIVED_WITHOUT: &str = "coalesce(cardinality(a.missing_files), 0) > (SELECT coalesce(sum(x.files), 0) \
     FROM customers.departure_losses x WHERE x.departure_id = k.departure_id AND x.contact_id = k.contact_id \
     AND x.ended_at IS NULL AND x.decided_at <= $2)";

/// Of a document `t`, a package `k` and its arrival `a`: decided as lost by its id, or by the name of a file missing
/// when they arrived, which has no id any more. $2 as above.
const SAID_LOST: &str = "EXISTS (SELECT FROM customers.departure_losses x WHERE x.departure_id = k.departure_id \
     AND x.contact_id = k.contact_id AND x.reason = 'lost' AND x.ended_at IS NULL AND x.decided_at <= $2 \
     AND (x.document_id = t.id OR (x.document_id IS NULL AND t.file_name = ANY (a.missing_files))))";

/// A line `l` of the list of files, with the `t`, `k` and `a` of `SAID_LOST`, of who arrived without a file.
const LISTED: &str = "customers.departure_files l \
     JOIN customers.contact_documents t ON t.workspace_id = l.workspace_id AND t.id = l.document_id \
     AND t.deleted_at IS NULL \
     JOIN customers.departure_packages k ON k.departure_id = l.departure_id AND k.contact_id = l.contact_id \
     JOIN customers.arrivals a ON a.package_id = k.id AND a.missing_files <> '{}'";

#[derive(sqlx::FromRow)]
struct FileRow {
    storage_key: Option<String>,
    sha256: Option<Vec<u8>>,
    is_given_up: bool,
    lost_original: Option<String>,
}

async fn copy_outside(
    conn: &mut PgConnection,
    departed: Departed,
    now: OffsetDateTime,
) -> Result<CopyOutside, UseCaseError> {
    let decided_until = original_term::loss_decided_until(now);
    let files: Vec<FileRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT f.storage_key, f.sha256, {GIVEN_UP} AS is_given_up, \
         CASE WHEN {SAID_LOST} THEN t.storage_key END AS lost_original \
         FROM customers.departure_package_files f JOIN customers.departure_packages k ON k.id = f.package_id \
         LEFT JOIN customers.arrivals a ON a.package_id = k.id \
         LEFT JOIN customers.contact_documents t ON t.workspace_id = f.workspace_id AND t.id = f.document_id \
         AND t.deleted_at IS NULL \
         WHERE k.workspace_id = $1 AND k.departure_id = $3 AND k.contact_id = $4 ORDER BY f.id"
    )))
    .bind(departed.workspace_id)
    .bind(decided_until)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_all(&mut *conn)
    .await?;
    let lost_originals = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT t.storage_key FROM {LISTED} \
         WHERE l.workspace_id = $1 AND l.departure_id = $3 AND l.contact_id = $4 AND {SAID_LOST} ORDER BY t.id"
    )))
    .bind(departed.workspace_id)
    .bind(decided_until)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_all(&mut *conn)
    .await?;
    let arrived_without_a_file = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT FROM customers.arrivals a JOIN customers.departure_packages k ON k.id = a.package_id \
         WHERE k.workspace_id = $1 AND k.departure_id = $3 AND k.contact_id = $4 AND {ARRIVED_WITHOUT})"
    )))
    .bind(departed.workspace_id)
    .bind(decided_until)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .fetch_one(conn)
    .await?;
    let files = files.into_iter().map(|row| FileOutside {
        stored: row
            .storage_key
            .zip(row.sha256)
            .map(|(storage_key, sha256)| StoredFile {
                storage_key,
                sha256,
            }),
        is_given_up: row.is_given_up,
        lost_original: row.lost_original,
    });
    Ok(CopyOutside {
        files: files.collect(),
        arrived_without_a_file,
        lost_originals,
    })
}

/// Whether nobody asked to erase any of these people.
async fn is_free(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_ids: &[Uuid],
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT coalesce(bool_and({NOT_ASKED}), true) \
         FROM (SELECT $1::uuid AS workspace_id, unnest($2::uuid[]) AS contact_id) AS l"
    )))
    .bind(workspace_id)
    .bind(contact_ids)
    .fetch_one(conn)
    .await?)
}

impl PostgresOriginalTermRepository {
    async fn people(
        &self,
        conn: &mut PgConnection,
        property: &PropertyToCopy,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let people = self.properties.people_to_copy(conn, property).await?;
        Ok(people.into_iter().map(|(id, _)| id).collect())
    }
}

#[async_trait]
impl OriginalTermRepository for PostgresOriginalTermRepository {
    async fn due(&self, now: OffsetDateTime) -> Result<Vec<Departed>, UseCaseError> {
        let today = clock::business_date(now);
        let is_due = is_due();
        // The closed deals are read again with the customer locked, also the ones they were taken out of.
        // Here they only keep thousands of customers from being locked each hour for 5 years.
        let rows: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT l.workspace_id, l.departure_id, l.contact_id FROM {LEFT} WHERE {is_due} \
             AND NOT EXISTS (SELECT FROM customers.deal_parties p JOIN customers.deals d \
             ON d.workspace_id = p.workspace_id AND d.id = p.deal_id WHERE p.workspace_id = l.workspace_id \
             AND p.contact_id = l.contact_id AND d.closed_on + interval '5 years' > $3) \
             ORDER BY l.left_at, l.departure_id, l.contact_id"
        )))
        .bind(original_term::left_before(today))
        .bind(original_term::checked_until(now))
        .bind(today)
        .fetch_all(&self.pool)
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

    async fn properties_due(
        &self,
        now: OffsetDateTime,
    ) -> Result<Vec<PropertyToCopy>, UseCaseError> {
        let left_before = original_term::left_before(clock::business_date(now));
        let checked_until = original_term::checked_until(now);
        let mut conn = self.pool.acquire().await?;
        let listed = self
            .properties
            .originals_due(&mut conn, left_before, checked_until)
            .await?;
        let mut due = Vec::new();
        for property in listed {
            let people = self.people(&mut conn, &property).await?;
            if is_free(&mut conn, property.workspace_id, &people).await? {
                due.push(property);
            }
        }
        Ok(due)
    }

    async fn property_outside(
        &self,
        property: &PropertyToCopy,
        now: OffsetDateTime,
    ) -> Result<CopyOutside, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let decided_until = original_term::loss_decided_until(now);
        self.properties
            .property_outside(&mut conn, property, decided_until)
            .await
    }

    async fn erase_property(
        &self,
        property: &PropertyToCopy,
        checked: &CopyOutside,
        now: OffsetDateTime,
    ) -> Result<Option<Vec<String>>, UseCaseError> {
        let left_before = original_term::left_before(clock::business_date(now));
        let checked_until = original_term::checked_until(now);
        let mut tx = self.pool.begin().await?;
        let held = self.people(&mut tx, property).await?;
        // A request to erase holds its customer too: it is written before this, or finds the property empty.
        sqlx::query(
            "SELECT FROM customers.contacts WHERE workspace_id = $1 AND id = ANY ($2) \
             ORDER BY id FOR NO KEY UPDATE",
        )
        .bind(property.workspace_id)
        .bind(&held)
        .execute(&mut *tx)
        .await?;
        let properties = self.properties.as_ref();
        let is_due = properties
            .hold_original(&mut tx, property, left_before, checked_until)
            .await?;
        let people = self.people(&mut tx, property).await?;
        if !is_due
            || people.iter().any(|id| !held.contains(id))
            || !is_free(&mut tx, property.workspace_id, &people).await?
        {
            return Ok(None);
        }
        let decided_until = original_term::loss_decided_until(now);
        let outside = properties.property_outside(&mut tx, property, decided_until);
        if outside.await? != *checked {
            return Ok(None);
        }
        let storage_keys = properties.erase_original(&mut tx, property, now).await?;
        tx.commit().await?;
        Ok(Some(storage_keys))
    }

    async fn kept_properties(&self, now: OffsetDateTime) -> Result<KeptOriginals, UseCaseError> {
        let left_before = original_term::left_before(clock::business_date(now));
        let mut conn = self.pool.acquire().await?;
        self.properties
            .count_kept_originals(&mut conn, left_before)
            .await
    }

    async fn is_in_a_property(&self, departed: Departed) -> Result<bool, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let (workspace_id, contact_id) = (departed.workspace_id, departed.contact_id);
        self.properties
            .is_named(&mut conn, workspace_id, contact_id)
            .await
    }

    async fn copy_outside(
        &self,
        departed: Departed,
        now: OffsetDateTime,
    ) -> Result<CopyOutside, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        copy_outside(&mut conn, departed, now).await
    }

    async fn erase(
        &self,
        departed: Departed,
        checked: &CopyOutside,
        now: OffsetDateTime,
    ) -> Result<Option<Vec<String>>, UseCaseError> {
        let Departed {
            workspace_id,
            departure_id,
            contact_id,
        } = departed;
        let today = clock::business_date(now);
        let mut tx = self.pool.begin().await?;
        request::hold(&mut tx, departed).await?;
        let due = is_due();
        let is_due: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT FROM {LEFT} WHERE l.workspace_id = $3 AND l.departure_id = $4 \
             AND l.contact_id = $5 AND {due})"
        )))
        .bind(original_term::left_before(today))
        .bind(original_term::checked_until(now))
        .bind(workspace_id)
        .bind(departure_id)
        .bind(contact_id)
        .fetch_one(&mut *tx)
        .await?;
        if !is_due || copy_outside(&mut tx, departed, now).await? != *checked {
            return Ok(None);
        }
        let deal_ids = lock_deals_of_person(&mut tx, workspace_id, contact_id).await?;
        let own_ids = deals_of(&mut tx, workspace_id, contact_id).await?;
        let properties = self.properties.as_ref();
        if request::is_kept(&mut tx, properties, departed, &own_ids, now).await? {
            return Ok(None);
        }
        // Again, with the customer and the properties held: they may have entered one since the first reading.
        if properties
            .is_named(&mut tx, workspace_id, contact_id)
            .await?
        {
            return Ok(None);
        }
        let document: Option<String> = sqlx::query_scalar(
            "SELECT document FROM customers.contacts WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(contact_id)
        .fetch_one(&mut *tx)
        .await?;
        let since = found_since(today);
        let copied = copied_since(&mut tx, properties, Some(workspace_id), since).await?;
        let hash = document.map(|number| document_hash(&self.encryption, workspace_id, &number));
        let cause = Cause::Term;
        let erased = erase(
            &mut tx,
            properties,
            workspace_id,
            contact_id,
            &deal_ids,
            cause,
            now,
        )
        .await?;
        sqlx::query(
            "UPDATE customers.departure_contacts SET original_erased_at = $4, document_hash = \
             CASE WHEN (left_at AT TIME ZONE 'America/Sao_Paulo')::date >= $6 OR $7 THEN $5::bytea END \
             WHERE workspace_id = $1 AND departure_id = $2 AND contact_id = $3",
        )
        .bind(workspace_id)
        .bind(departure_id)
        .bind(contact_id)
        .bind(now)
        .bind(hash)
        .bind(since)
        .bind(copied.contains(&contact_id))
        .execute(&mut *tx)
        .await?;
        let event = original_erased(workspace_id, contact_id, &erased)?;
        outbox::publish(&mut tx, &event).await?;
        tx.commit().await?;
        Ok(Some(erased.storage_keys))
    }

    async fn shared_files(&self) -> Result<Vec<SharedFiles>, UseCaseError> {
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT t.workspace_id, t.deal_id FROM customers.departure_contacts l \
             JOIN customers.deal_parties p ON p.workspace_id = l.workspace_id AND p.contact_id = l.contact_id \
             JOIN customers.contact_documents t ON t.workspace_id = p.workspace_id AND t.deal_id = p.deal_id \
             WHERE l.original_erased_at IS NOT NULL AND t.contact_id IS NULL AND t.deleted_at IS NULL \
             AND NOT EXISTS (SELECT FROM customers.deal_parties o JOIN customers.contacts c \
             ON c.workspace_id = o.workspace_id AND c.id = o.contact_id WHERE o.workspace_id = t.workspace_id \
             AND o.deal_id = t.deal_id AND c.anonymized_at IS NULL) \
             ORDER BY t.workspace_id, t.deal_id",
        )
        .fetch_all(&self.pool)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(|(workspace_id, deal_id)| SharedFiles {
                workspace_id,
                deal_id,
            })
            .collect())
    }

    async fn lost_shared_files(
        &self,
        of: SharedFiles,
        now: OffsetDateTime,
    ) -> Result<Vec<LostSharedFile>, UseCaseError> {
        let rows: Vec<(Uuid, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT DISTINCT t.id, t.storage_key FROM {LISTED} \
             WHERE l.workspace_id = $1 AND t.deal_id = $3 AND t.contact_id IS NULL AND {SAID_LOST} ORDER BY t.id"
        )))
        .bind(of.workspace_id)
        .bind(original_term::loss_decided_until(now))
        .bind(of.deal_id)
        .fetch_all(&self.pool)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(|(document_id, storage_key)| LostSharedFile {
                document_id,
                storage_key,
            })
            .collect())
    }

    /// Only in the log: the agency reads the audit, and the day would tell when the last one arrived.
    async fn erase_shared_files(
        &self,
        of: SharedFiles,
        gone: &[Uuid],
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        let people = people_of("$4");
        let mut tx = self.pool.begin().await?;
        // Nobody joins the deal meanwhile.
        sqlx::query("SELECT FROM customers.deals WHERE workspace_id = $1 AND id = $2 FOR UPDATE")
            .bind(of.workspace_id)
            .bind(of.deal_id)
            .execute(&mut *tx)
            .await?;
        let gone: Vec<(Uuid, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "UPDATE customers.contact_documents t SET file_name = '', deleted_at = $3, updated_at = $3 \
             WHERE t.workspace_id = $1 AND t.deal_id = $4 AND t.contact_id IS NULL AND t.deleted_at IS NULL \
             AND NOT EXISTS (SELECT FROM ({people}) AS person JOIN customers.contacts c \
             ON c.workspace_id = $1 AND c.id = person.contact_id WHERE c.anonymized_at IS NULL) \
             AND NOT EXISTS (SELECT FROM customers.departure_files l LEFT JOIN customers.departure_packages k \
             ON k.departure_id = l.departure_id AND k.contact_id = l.contact_id \
             LEFT JOIN customers.arrivals a ON a.package_id = k.id \
             WHERE l.workspace_id = $1 AND l.document_id = t.id \
             AND (num_nonnulls(k.arrived_at, k.erased_at, k.documents_erased_on) = 0 OR {ARRIVED_WITHOUT})) \
             AND (t.id = ANY ($5) OR t.id NOT IN (SELECT t.id FROM {LISTED} WHERE l.workspace_id = $1 \
             AND t.deal_id = $4 AND {SAID_LOST})) \
             RETURNING t.id, t.storage_key"
        )))
        .bind(of.workspace_id)
        .bind(original_term::loss_decided_until(now))
        .bind(now)
        .bind(of.deal_id)
        .bind(gone)
        .fetch_all(&mut *tx)
        .await?;
        let (ids, storage_keys): (Vec<Uuid>, Vec<String>) = gone.into_iter().unzip();
        sqlx::query(
            "DELETE FROM customers.departure_files WHERE workspace_id = $1 AND document_id = ANY ($2)",
        )
        .bind(of.workspace_id)
        .bind(&ids)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        if !ids.is_empty() {
            tracing::info!(workspace_id = %of.workspace_id, deal_id = %of.deal_id, document_ids = ?ids, "files of a deal of who left were erased by the term");
        }
        Ok(storage_keys)
    }

    async fn forget_answered_contests(&self) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE customers.departure_contests t SET reason = NULL \
             WHERE t.answer IS NOT NULL AND t.reason IS NOT NULL AND EXISTS ( \
             SELECT FROM customers.departure_contacts l JOIN customers.contacts c \
             ON c.workspace_id = l.workspace_id AND (c.id = l.contact_id OR c.merged_into_id = l.contact_id) \
             WHERE l.workspace_id = t.workspace_id AND l.original_erased_at IS NOT NULL \
             AND (EXISTS (SELECT FROM customers.deal_parties p WHERE p.workspace_id = c.workspace_id \
             AND p.deal_id = t.deal_id AND p.contact_id = c.id) \
             OR EXISTS (SELECT FROM customers.activities gone WHERE gone.workspace_id = c.workspace_id \
             AND gone.deal_id = t.deal_id AND gone.contact_id = c.id AND gone.kind = 'party_removed' \
             AND gone.deleted_at IS NULL)))",
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
