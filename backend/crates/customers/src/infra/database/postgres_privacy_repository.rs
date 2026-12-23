use async_trait::async_trait;
use shared_kernel::{Encryption, OutboxEvent, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use super::postgres_contact_document_repository::{ContactDocumentRow, SELECT as DOCUMENTS};
use super::postgres_contact_repository::labels_of;
use super::postgres_site_lead_repository::consents;
use super::targets::LIVE;
use super::{contacts, deals, leads};
use crate::application::repositories::traits::{
    AnonymizeResult, ContactExport, ContactMerge, Erased, ErasureAudit, ExportedActivity,
    ExportedDeal, ExportedFollowUp, MergeResult, PrivacyRepository,
};
use crate::enterprise::entities::{Contact, ContactDocument};
use crate::enterprise::value_objects::retention;

const ONLY_PERSON: &str = "NOT EXISTS (SELECT 1 FROM customers.deal_parties o \
     JOIN customers.contacts c ON c.workspace_id = o.workspace_id AND c.id = o.contact_id \
     WHERE o.workspace_id = d.workspace_id AND o.deal_id = d.id AND o.contact_id <> $2 \
     AND c.anonymized_at IS NULL)";

pub struct PostgresPrivacyRepository {
    pool: PgPool,
    encryption: Encryption,
}

impl PostgresPrivacyRepository {
    pub fn new(pool: PgPool, encryption: Encryption) -> Self {
        Self { pool, encryption }
    }
}

async fn lock_unchanged(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    seen: [&Contact; 2],
) -> Result<(), UseCaseError> {
    let locked: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, version FROM customers.contacts \
         WHERE workspace_id = $1 AND id = ANY ($2) AND deleted_at IS NULL ORDER BY id FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(seen.map(Contact::id))
    .fetch_all(conn)
    .await?;
    if seen
        .iter()
        .all(|contact| locked.contains(&(contact.id(), contact.version())))
    {
        Ok(())
    } else {
        Err(UseCaseError::Conflict("contact".into()))
    }
}

async fn lock_deals(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT d.id FROM customers.deals d WHERE d.workspace_id = $1 \
         AND EXISTS (SELECT 1 FROM customers.deal_parties p \
         WHERE p.workspace_id = d.workspace_id AND p.deal_id = d.id AND p.contact_id = $2) \
         ORDER BY d.id FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?)
}

async fn move_to(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    kept: Uuid,
    removed: Uuid,
) -> Result<(), UseCaseError> {
    for sql in [
        "WITH gone AS (DELETE FROM customers.deal_parties WHERE workspace_id = $1 AND contact_id = $3 \
         RETURNING deal_id, role, position) \
         INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) \
         SELECT $1, deal_id, $2, role, position FROM gone ON CONFLICT DO NOTHING",
        "WITH gone AS (DELETE FROM customers.contact_labels WHERE workspace_id = $1 AND contact_id = $3 \
         RETURNING label_id) \
         INSERT INTO customers.contact_labels (workspace_id, contact_id, label_id) \
         SELECT $1, $2, label_id FROM gone ON CONFLICT DO NOTHING",
        "UPDATE customers.leads SET contact_id = $2, updated_at = now() \
         WHERE workspace_id = $1 AND contact_id = $3",
        "UPDATE customers.activities SET contact_id = $2, updated_at = now() \
         WHERE workspace_id = $1 AND contact_id = $3",
        "UPDATE customers.follow_ups SET contact_id = $2, updated_at = now() \
         WHERE workspace_id = $1 AND contact_id = $3",
        "UPDATE customers.contact_documents SET contact_id = $2, updated_at = now() \
         WHERE workspace_id = $1 AND contact_id = $3",
        "UPDATE customers.contacts SET merged_into_id = $2 \
         WHERE workspace_id = $1 AND merged_into_id = $3",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(kept)
            .bind(removed)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn erase_contact(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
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
        "UPDATE customers.activities SET body = NULL, updated_at = $3 \
         WHERE workspace_id = $1 AND contact_id = $2",
        "UPDATE customers.follow_ups SET action = '', updated_at = $3, \
         deleted_at = CASE WHEN completed_at IS NULL THEN coalesce(deleted_at, $3) ELSE deleted_at END \
         WHERE workspace_id = $1 AND contact_id = $2",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(id)
            .bind(now)
            .execute(&mut *conn)
            .await?;
    }
    for sql in [
        "UPDATE customers.lead_submissions s SET page_url = NULL FROM customers.leads l \
         WHERE s.workspace_id = $1 AND l.workspace_id = $1 AND l.id = s.lead_id AND l.contact_id = $2",
        "DELETE FROM customers.contact_labels WHERE workspace_id = $1 AND contact_id = $2",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

async fn erase_deals(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    ids: &[Uuid],
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    for sql in [
        "UPDATE customers.deals SET description = NULL, contract_url = NULL, \
         external_reference = NULL, version = version + 1, updated_at = $3 \
         WHERE workspace_id = $1 AND id = ANY ($2)",
        "UPDATE customers.deal_checklist_items SET text = '', version = version + 1, \
         deleted_at = coalesce(deleted_at, $3), updated_at = $3 \
         WHERE workspace_id = $1 AND deal_id = ANY ($2)",
        "UPDATE customers.activities SET body = NULL, updated_at = $3 \
         WHERE workspace_id = $1 AND deal_id = ANY ($2)",
    ] {
        sqlx::query(sql)
            .bind(workspace_id)
            .bind(ids)
            .bind(now)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

#[async_trait]
impl PrivacyRepository for PostgresPrivacyRepository {
    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Contact>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        contacts::find(&mut conn, &self.encryption, workspace_id, id).await
    }

    async fn merge(&self, merge: ContactMerge<'_>) -> Result<MergeResult, UseCaseError> {
        let ContactMerge {
            before,
            after,
            removed,
            author_id,
            events,
            deal_audit,
        } = merge;
        let (workspace_id, kept_id, removed_id) =
            (before.workspace_id(), before.id(), removed.id());
        let now = clock::now();
        let mut tx = self.pool.begin().await?;
        lock_unchanged(&mut tx, workspace_id, [before, removed]).await?;
        for deal_id in lock_deals(&mut tx, workspace_id, removed_id).await? {
            let Some(deal) = deals::find(&mut tx, workspace_id, deal_id).await? else {
                continue;
            };
            let Some(merged) = deal.with_merged_contact(kept_id, removed_id)? else {
                return Ok(MergeResult::OppositeSides {
                    deal_id,
                    property_title: deal.data().property.title.clone(),
                });
            };
            deals::save_merged_parties(&mut tx, &deal, &merged, author_id, now).await?;
            outbox::publish(&mut tx, &deal_audit(&deal, &merged)?).await?;
        }
        sqlx::query(
            "UPDATE customers.contacts SET deleted_at = $4, updated_at = $4, version = version + 1, \
             merged_into_id = $3 WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(removed_id)
        .bind(kept_id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        contacts::update(&mut tx, &self.encryption, before, after).await?;
        move_to(&mut tx, workspace_id, kept_id, removed_id).await?;
        for event in events {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(MergeResult::Merged)
    }

    async fn export(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        audit: OutboxEvent,
    ) -> Result<ContactExport, UseCaseError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ")
            .await?;
        let contact = contacts::find(&mut tx, &self.encryption, workspace_id, id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        let merged_contacts =
            contacts::list_merged_into(&mut tx, &self.encryption, workspace_id, id).await?;
        let labels = labels_of(&mut tx, workspace_id, &[id])
            .await?
            .remove(&id)
            .unwrap_or_default();

        let takes_part: Vec<(Uuid, String, bool)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT d.id, s.name, {ONLY_PERSON} FROM customers.deals d \
                 JOIN customers.stages s ON s.workspace_id = d.workspace_id AND s.id = d.stage_id \
                 JOIN customers.deal_parties p ON p.workspace_id = d.workspace_id AND p.deal_id = d.id \
                 WHERE d.workspace_id = $1 AND p.contact_id = $2 AND d.deleted_at IS NULL ORDER BY d.id"
            )))
            .bind(workspace_id)
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
        let mut exported_deals = Vec::new();
        let mut own_deals = Vec::new();
        for (deal_id, stage, is_only_person) in takes_part {
            let Some(deal) = deals::find(&mut tx, workspace_id, deal_id).await? else {
                continue;
            };
            let mut checklist = Vec::new();
            if is_only_person {
                own_deals.push(deal_id);
                checklist = sqlx::query_as(
                    "SELECT text, done FROM customers.deal_checklist_items \
                     WHERE workspace_id = $1 AND deal_id = $2 AND deleted_at IS NULL ORDER BY position, id",
                )
                .bind(workspace_id)
                .bind(deal_id)
                .fetch_all(&mut *tx)
                .await?;
            }
            exported_deals.push(ExportedDeal {
                deal,
                stage,
                is_only_person,
                checklist,
            });
        }

        type ActivityColumns = (
            String,
            Option<Uuid>,
            OffsetDateTime,
            Option<String>,
            Option<i64>,
        );
        let activities: Vec<ActivityColumns> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT t.kind, t.deal_id, t.occurred_at, t.body, t.amount_cents FROM customers.activities t \
             WHERE t.workspace_id = $1 AND t.deleted_at IS NULL \
             AND (t.contact_id = $2 OR t.deal_id = ANY ($3)) AND {LIVE} ORDER BY t.occurred_at, t.id"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(&own_deals)
        .fetch_all(&mut *tx)
        .await?;
        type FollowUpColumns = (
            String,
            Option<Uuid>,
            Date,
            Option<Time>,
            Option<OffsetDateTime>,
        );
        let follow_ups: Vec<FollowUpColumns> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT t.action, t.deal_id, t.due_on, t.due_time, t.completed_at FROM customers.follow_ups t \
             WHERE t.workspace_id = $1 AND t.contact_id = $2 AND t.deleted_at IS NULL AND {LIVE} \
             ORDER BY t.due_on, t.due_time, t.id"
        )))
        .bind(workspace_id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        let documents: Vec<ContactDocumentRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{DOCUMENTS} AND (f.contact_id = $2 OR (f.contact_id IS NULL AND f.deal_id = ANY ($3))) \
             ORDER BY f.created_at, f.id"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(&own_deals)
        .fetch_all(&mut *tx)
        .await?;

        let export = ContactExport {
            contact,
            merged_contacts,
            labels,
            leads: leads::list_by_contact(&mut tx, workspace_id, id).await?,
            consents: consents(&mut tx, workspace_id, id, None).await?,
            deals: exported_deals,
            activities: activities
                .into_iter()
                .map(
                    |(kind, deal_id, occurred_at, text, amount_cents)| ExportedActivity {
                        kind,
                        deal_id,
                        occurred_at,
                        text,
                        amount_cents,
                    },
                )
                .collect(),
            follow_ups: follow_ups
                .into_iter()
                .map(
                    |(action, deal_id, due_on, due_time, completed_at)| ExportedFollowUp {
                        action,
                        deal_id,
                        due_on,
                        due_time,
                        completed_at,
                    },
                )
                .collect(),
            documents: documents
                .into_iter()
                .map(TryInto::try_into)
                .collect::<Result<Vec<ContactDocument>, _>>()?,
        };
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(export)
    }

    async fn anonymize(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        typed_name: &str,
        now: OffsetDateTime,
        audit: ErasureAudit<'_>,
    ) -> Result<AnonymizeResult, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let same_name: bool = sqlx::query_scalar(
            "SELECT name_key = customers.search_key($3) FROM customers.contacts \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL FOR UPDATE",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(typed_name)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("contact"))?;

        let deal_ids = lock_deals(&mut tx, workspace_id, id).await?;
        let closed_on: Option<Date> = sqlx::query_scalar(
            "SELECT max(closed_on) FROM customers.deals WHERE workspace_id = $1 AND id = ANY ($2)",
        )
        .bind(workspace_id)
        .bind(&deal_ids)
        .fetch_one(&mut *tx)
        .await?;
        if let Some(closed_on) = closed_on
            && clock::business_date(now) < retention::may_erase_from(closed_on)
        {
            return Ok(AnonymizeResult::Retained { closed_on });
        }
        if !same_name {
            return Ok(AnonymizeResult::OtherName);
        }

        let own_deals: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT d.id FROM customers.deals d \
             WHERE d.workspace_id = $1 AND d.id = ANY ($3) AND {ONLY_PERSON} ORDER BY d.id"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(&deal_ids)
        .fetch_all(&mut *tx)
        .await?;
        erase_contact(&mut tx, workspace_id, id, now).await?;
        erase_deals(&mut tx, workspace_id, &own_deals, now).await?;
        let (contact_document_ids, storage_keys) = sqlx::query_as::<_, (Uuid, String)>(
            "UPDATE customers.contact_documents SET file_name = '', deleted_at = $4, updated_at = $4 \
             WHERE workspace_id = $1 AND deleted_at IS NULL \
             AND (contact_id = $2 OR (contact_id IS NULL AND deal_id = ANY ($3))) \
             RETURNING id, storage_key",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(&own_deals)
        .bind(now)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .unzip();
        let erased = Erased {
            deal_ids: own_deals,
            contact_document_ids,
            storage_keys,
        };
        outbox::publish(&mut tx, &audit(&erased)?).await?;
        tx.commit().await?;
        Ok(AnonymizeResult::Anonymized(erased))
    }
}

#[cfg(test)]
mod tests;
