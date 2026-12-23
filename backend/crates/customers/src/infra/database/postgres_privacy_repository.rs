use async_trait::async_trait;
use shared_kernel::{Encryption, OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use super::contacts::STILL_STORED;
use super::owner_notices::{self, Notice};
use super::ownership_requests::{Cancelled, add_history};
use super::postgres_contact_document_repository::ContactDocumentRow;
use super::postgres_contact_repository::phone_digits;
use super::postgres_site_lead_repository::consents;
use super::scope::{sees_contact, sees_deal, sees_deal_of};
use super::targets::LIVE;
use super::{contacts, data_facts, deals, hold_facts, leads, ownership_requests};
use crate::application::repositories::traits::{
    AnonymizeResult, ContactExport, ContactMerge, Erased, ErasureAudit, Exported, ExportedActivity,
    ExportedDeal, ExportedFollowUp, LabelTag, MergeResult, PrivacyRepository, RemovedContact,
    SharedDeal,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, ContactDocument, HistoryChange, OwnerNoticeKind};
use crate::enterprise::value_objects::retention;

const ONLY_PERSON: &str = "NOT EXISTS (SELECT 1 FROM customers.deal_parties o \
     JOIN customers.contacts c ON c.workspace_id = o.workspace_id AND c.id = o.contact_id \
     WHERE o.workspace_id = d.workspace_id AND o.deal_id = d.id AND o.contact_id <> $2 \
     AND c.anonymized_at IS NULL)";

const HIDDEN_DEAL: &str = "Não dá para unir estes cadastros. Fale com quem administra a conta.";

pub struct PostgresPrivacyRepository {
    pool: PgPool,
    encryption: Encryption,
}

impl PostgresPrivacyRepository {
    pub fn new(pool: PgPool, encryption: Encryption) -> Self {
        Self { pool, encryption }
    }
}

#[derive(sqlx::FromRow)]
struct ActivityRow {
    kind: String,
    deal_id: Option<Uuid>,
    occurred_at: OffsetDateTime,
    body: Option<String>,
    amount_cents: Option<i64>,
    is_removed: bool,
}

#[derive(sqlx::FromRow)]
struct FollowUpRow {
    action: String,
    deal_id: Option<Uuid>,
    due_on: Date,
    due_time: Option<Time>,
    completed_at: Option<OffsetDateTime>,
    is_removed: bool,
}

#[derive(sqlx::FromRow)]
struct DocumentRow {
    #[sqlx(flatten)]
    document: ContactDocumentRow,
    is_removed: bool,
    is_out_of_reach: bool,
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
        "UPDATE customers.ownership_requests SET contact_id = $2 \
         WHERE workspace_id = $1 AND contact_id = $3",
        "UPDATE customers.owner_notices SET contact_id = $2 \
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
        "UPDATE customers.activities SET body = NULL, version = version + 1, updated_at = $3 \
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
        "UPDATE customers.ownership_requests SET reason = NULL WHERE workspace_id = $1 AND contact_id = $2",
        "UPDATE customers.owner_notices SET previous_value = NULL WHERE workspace_id = $1 AND contact_id = $2",
        "DELETE FROM customers.contact_data_facts f USING customers.contacts c \
         WHERE f.workspace_id = $1 AND c.workspace_id = $1 AND c.id = f.contact_id \
         AND (c.id = $2 OR c.merged_into_id = $2)",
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
    hold_facts::end_all(conn, workspace_id, ids, None, now).await
}

#[async_trait]
impl PrivacyRepository for PostgresPrivacyRepository {
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<Contact>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        contacts::find(&mut conn, &self.encryption, scope, id).await
    }

    async fn erase_kept_before(&self, limit: OffsetDateTime) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        data_facts::erase_kept_before(&mut conn, limit).await
    }

    async fn merge(&self, merge: ContactMerge<'_>) -> Result<MergeResult, UseCaseError> {
        let ContactMerge {
            scope,
            before,
            after,
            removed,
            author_id,
            audit,
            deal_audit,
        } = merge;
        let (workspace_id, kept_id, removed_id) =
            (before.workspace_id(), before.id(), removed.id());
        let now = clock::now();
        let mut tx = self.pool.begin().await?;
        lock_unchanged(&mut tx, workspace_id, [before, removed]).await?;
        ownership_requests::refuse_open(&mut tx, workspace_id, [kept_id, removed_id]).await?;
        data_facts::merge(&mut tx, &self.encryption, scope, [before, after, removed]).await?;
        for deal_id in lock_deals(&mut tx, workspace_id, removed_id).await? {
            let Some(deal) =
                deals::find(&mut tx, Scope::everything_in(workspace_id), deal_id).await?
            else {
                continue;
            };
            let Some(merged) = deal.with_merged_contact(kept_id, removed_id)? else {
                if deals::find(&mut tx, scope, deal_id).await?.is_none() {
                    return Err(UseCaseError::Refused(HIDDEN_DEAL.into()));
                }
                return Ok(MergeResult::OppositeSides {
                    deal_id,
                    property_title: deal.data().property.title.clone(),
                });
            };
            let saved = deals::save_merged_parties(
                &mut tx,
                &deal,
                &merged,
                [kept_id, removed_id],
                author_id,
                now,
            )
            .await;
            if matches!(saved, Err(UseCaseError::Refused(_)))
                && deals::find(&mut tx, scope, deal_id).await?.is_none()
            {
                return Err(UseCaseError::Refused(HIDDEN_DEAL.into()));
            }
            saved?;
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
        contacts::update_row(&mut tx, &self.encryption, before, after).await?;
        let new_assignee: Option<Uuid> = sqlx::query_scalar(
            "UPDATE customers.contacts kept SET assignee_member_id = removed.assignee_member_id \
             FROM customers.contacts removed WHERE kept.workspace_id = $1 AND kept.id = $2 \
             AND removed.workspace_id = $1 AND removed.id = $3 AND kept.ownership IS NOT NULL \
             AND kept.assignee_member_id IS NULL AND removed.assignee_member_id IS NOT NULL \
             RETURNING kept.assignee_member_id",
        )
        .bind(workspace_id)
        .bind(kept_id)
        .bind(removed_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(contacts::document_taken)?;
        move_to(&mut tx, workspace_id, kept_id, removed_id).await?;
        let notice = Notice {
            previous: Some((
                &self.encryption,
                owner_notices::lost([before, removed], after),
            )),
            ..Notice::default()
        };
        let kind = OwnerNoticeKind::ContactMerged;
        if owner_notices::tell_owner(&mut tx, scope, kept_id, kind, notice, now).await? {
            let change = HistoryChange::ContactMerged {
                contact_id: kept_id,
            };
            add_history(&mut tx, workspace_id, Some(author_id), change).await?;
        }
        for event in audit(new_assignee)? {
            outbox::publish(&mut tx, &event).await?;
        }
        tx.commit().await?;
        Ok(MergeResult::Merged)
    }

    async fn export(
        &self,
        scope: Scope,
        id: Uuid,
        audit: OutboxEvent,
    ) -> Result<ContactExport, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut tx = self
            .pool
            .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ")
            .await?;
        let contact = contacts::find_even_removed(&mut tx, &self.encryption, scope, id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        let merged_contacts =
            contacts::list_merged_into(&mut tx, &self.encryption, workspace_id, id).await?;
        let labels: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
            "SELECT l.id, l.name, l.color, l.deleted_at IS NOT NULL FROM customers.contact_labels cl \
             JOIN customers.labels l ON l.workspace_id = cl.workspace_id AND l.id = cl.label_id \
             WHERE cl.workspace_id = $1 AND cl.contact_id = $2 ORDER BY l.name_key, l.id",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;

        let sees = sees_deal("d", 3);
        let takes_part: Vec<(Uuid, String, bool, bool)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT d.id, s.name, {ONLY_PERSON}, d.deleted_at IS NOT NULL FROM customers.deals d \
                 JOIN customers.stages s ON s.workspace_id = d.workspace_id AND s.id = d.stage_id \
                 JOIN customers.deal_parties p ON p.workspace_id = d.workspace_id AND p.deal_id = d.id \
                 WHERE d.workspace_id = $1 AND p.contact_id = $2 AND {sees} ORDER BY d.id"
            )))
            .bind(workspace_id)
            .bind(id)
            .bind(scope.only_user())
            .fetch_all(&mut *tx)
            .await?;
        let mut exported_deals = Vec::new();
        let mut own_deals = Vec::new();
        for (deal_id, stage, is_only_person, is_removed) in takes_part {
            let Some(deal) = deals::find_even_removed(&mut tx, workspace_id, deal_id).await? else {
                continue;
            };
            let mut checklist: Vec<(String, bool, bool)> = Vec::new();
            if is_only_person {
                own_deals.push(deal_id);
                checklist = sqlx::query_as(
                    "SELECT text, done, deleted_at IS NOT NULL FROM customers.deal_checklist_items \
                     WHERE workspace_id = $1 AND deal_id = $2 ORDER BY position, id",
                )
                .bind(workspace_id)
                .bind(deal_id)
                .fetch_all(&mut *tx)
                .await?;
            }
            let checklist = checklist
                .into_iter()
                .map(|(text, done, is_removed)| Exported {
                    item: (text, done),
                    is_removed,
                })
                .collect();
            exported_deals.push(Exported {
                item: ExportedDeal {
                    deal,
                    stage,
                    is_only_person,
                    checklist,
                },
                is_removed,
            });
        }

        let sees = sees_deal_of("t", 4);
        let activities: Vec<ActivityRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT t.kind, t.deal_id, t.occurred_at, t.body, t.amount_cents, \
             t.deleted_at IS NOT NULL OR NOT {LIVE} AS is_removed FROM customers.activities t \
             WHERE t.workspace_id = $1 AND (t.contact_id = $2 OR t.deal_id = ANY ($3)) \
             AND {sees} ORDER BY t.occurred_at, t.id"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(&own_deals)
        .bind(scope.only_user())
        .fetch_all(&mut *tx)
        .await?;
        let sees = sees_deal_of("t", 3);
        let follow_ups: Vec<FollowUpRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT t.action, t.deal_id, t.due_on, t.due_time, t.completed_at, \
             t.deleted_at IS NOT NULL OR NOT {LIVE} AS is_removed FROM customers.follow_ups t \
             WHERE t.workspace_id = $1 AND t.contact_id = $2 AND {sees} \
             ORDER BY t.due_on, t.due_time, t.id"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(scope.only_user())
        .fetch_all(&mut *tx)
        .await?;
        let sees = sees_deal_of("f", 4);
        let documents: Vec<DocumentRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT f.id, f.workspace_id, f.contact_id, f.deal_id, f.kind, f.file_name, f.storage_key, \
             f.content_type, f.size_bytes, f.created_at, f.deleted_at IS NOT NULL \
             OR (f.contact_id IS NULL AND d.deleted_at IS NOT NULL) AS is_removed, \
             f.deleted_at IS NULL AND f.contact_id IS NULL AND d.deleted_at IS NOT NULL AS is_out_of_reach \
             FROM customers.contact_documents f \
             LEFT JOIN customers.deals d ON d.workspace_id = f.workspace_id AND d.id = f.deal_id \
             WHERE f.workspace_id = $1 \
             AND (f.contact_id = $2 OR (f.contact_id IS NULL AND f.deal_id = ANY ($3))) \
             AND {sees} ORDER BY f.created_at, f.id"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(&own_deals)
        .bind(scope.only_user())
        .fetch_all(&mut *tx)
        .await?;

        let export = ContactExport {
            ownership_requests: ownership_requests::list_of(&mut tx, workspace_id, id).await?,
            previous_contacts: owner_notices::list_previous(
                &mut tx,
                &self.encryption,
                workspace_id,
                id,
            )
            .await?,
            kept_values: data_facts::list_kept(&mut tx, &self.encryption, workspace_id, id).await?,
            contact,
            merged_contacts,
            labels: labels
                .into_iter()
                .map(|(id, name, color, is_removed)| Exported {
                    item: LabelTag { id, name, color },
                    is_removed,
                })
                .collect(),
            leads: leads::list_even_removed(&mut tx, scope, id).await?,
            consents: consents(&mut tx, workspace_id, id, None).await?,
            deals: exported_deals,
            activities: activities
                .into_iter()
                .map(|row| Exported {
                    item: ExportedActivity {
                        kind: row.kind,
                        deal_id: row.deal_id,
                        occurred_at: row.occurred_at,
                        text: row.body,
                        amount_cents: row.amount_cents,
                    },
                    is_removed: row.is_removed,
                })
                .collect(),
            follow_ups: follow_ups
                .into_iter()
                .map(|row| Exported {
                    item: ExportedFollowUp {
                        action: row.action,
                        deal_id: row.deal_id,
                        due_on: row.due_on,
                        due_time: row.due_time,
                        completed_at: row.completed_at,
                    },
                    is_removed: row.is_removed,
                })
                .collect(),
            files_of_removed_deals: documents.iter().filter(|row| row.is_out_of_reach).count(),
            documents: documents
                .into_iter()
                .map(|row| {
                    Ok(Exported {
                        item: ContactDocument::try_from(row.document)?,
                        is_removed: row.is_removed,
                    })
                })
                .collect::<Result<_, UseCaseError>>()?,
        };
        let kind = OwnerNoticeKind::ContactExported;
        owner_notices::tell_owner(&mut tx, scope, id, kind, Notice::default(), clock::now())
            .await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(export)
    }

    async fn list_removed(
        &self,
        scope: Scope,
        text: Option<&str>,
        page: PageRequest,
    ) -> Result<(Vec<RemovedContact>, u64), UseCaseError> {
        let sees = sees_contact("contacts", 4);
        let filtered = format!(
            "FROM customers.contacts WHERE workspace_id = $1 AND deleted_at IS NOT NULL \
             AND {STILL_STORED} AND ($2::text IS NULL \
             OR strpos(name_key, (SELECT customers.search_key($2))) > 0 \
             OR strpos(whatsapp, $3) > 0) AND {sees}"
        );
        let digits = text.and_then(phone_digits);
        let mut conn = self.pool.acquire().await?;
        let total: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {filtered}")))
                .bind(scope.workspace_id())
                .bind(text)
                .bind(&digits)
                .bind(scope.only_member())
                .fetch_one(&mut *conn)
                .await?;
        let removed: Vec<(Uuid, String, Option<String>, OffsetDateTime)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT id, name, nullif(right(whatsapp, 4), ''), deleted_at {filtered} \
                 ORDER BY deleted_at DESC, id DESC LIMIT $5 OFFSET $6"
            )))
            .bind(scope.workspace_id())
            .bind(text)
            .bind(&digits)
            .bind(scope.only_member())
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&mut *conn)
            .await?;
        let removed = removed
            .into_iter()
            .map(
                |(id, name, whatsapp_last_digits, removed_at)| RemovedContact {
                    id,
                    name,
                    whatsapp_last_digits,
                    removed_at,
                },
            )
            .collect();
        Ok((removed, total.unsigned_abs()))
    }

    async fn list_shared_deals(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Vec<SharedDeal>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut conn = self.pool.acquire().await?;
        contacts::find_even_removed(&mut conn, &self.encryption, scope, id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        let deals: Vec<(Uuid, Option<String>, bool)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT d.id, d.property_title, d.deleted_at IS NOT NULL FROM customers.deals d \
                 JOIN customers.deal_parties p ON p.workspace_id = d.workspace_id AND p.deal_id = d.id \
                 WHERE d.workspace_id = $1 AND p.contact_id = $2 AND NOT {ONLY_PERSON} ORDER BY d.id DESC"
            )))
            .bind(workspace_id)
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
        Ok(deals
            .into_iter()
            .map(|(id, property_title, is_removed)| SharedDeal {
                id,
                property_title,
                is_removed,
            })
            .collect())
    }

    async fn anonymize(
        &self,
        scope: Scope,
        id: Uuid,
        typed_name: &str,
        now: OffsetDateTime,
        audit: ErasureAudit<'_>,
    ) -> Result<AnonymizeResult, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut tx = self.pool.begin().await?;
        let sees = sees_contact("contacts", 4);
        let same_name: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT name_key = customers.search_key($3) FROM customers.contacts \
             WHERE workspace_id = $1 AND id = $2 AND {STILL_STORED} AND {sees} FOR UPDATE"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(typed_name)
        .bind(scope.only_member())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("contact"))?;

        let deal_ids = lock_deals(&mut tx, workspace_id, id).await?;
        let closed_on: Option<Date> = sqlx::query_scalar(
            "SELECT max(day) FROM ( \
             SELECT coalesce(d.closed_on, (SELECT max(a.occurred_at AT TIME ZONE 'America/Sao_Paulo')::date \
             FROM customers.activities a WHERE a.workspace_id = d.workspace_id AND a.deal_id = d.id \
             AND a.kind = 'deal_closed')) AS day \
             FROM customers.deals d WHERE d.workspace_id = $1 AND d.id = ANY ($2) \
             UNION ALL \
             SELECT (closed.occurred_at AT TIME ZONE 'America/Sao_Paulo')::date FROM customers.activities gone \
             JOIN customers.activities closed ON closed.workspace_id = gone.workspace_id \
             AND closed.deal_id = gone.deal_id AND closed.kind = 'deal_closed' \
             AND closed.occurred_at <= gone.occurred_at \
             WHERE gone.workspace_id = $1 AND gone.contact_id = $3 AND gone.kind = 'party_removed') AS closings",
        )
        .bind(workspace_id)
        .bind(&deal_ids)
        .bind(id)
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

        let erased_deals: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT d.id FROM customers.deals d \
             WHERE d.workspace_id = $1 AND d.id = ANY ($3) AND (d.deleted_at IS NOT NULL OR {ONLY_PERSON}) \
             ORDER BY d.id"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(&deal_ids)
        .fetch_all(&mut *tx)
        .await?;
        erase_contact(&mut tx, workspace_id, id, now).await?;
        erase_deals(&mut tx, workspace_id, &erased_deals, now).await?;
        let (contact_document_ids, storage_keys) = sqlx::query_as::<_, (Uuid, String)>(
            "UPDATE customers.contact_documents SET file_name = '', deleted_at = $4, updated_at = $4 \
             WHERE workspace_id = $1 AND deleted_at IS NULL \
             AND (contact_id = $2 OR (contact_id IS NULL AND deal_id = ANY ($3))) \
             RETURNING id, storage_key",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(&erased_deals)
        .bind(now)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .unzip();
        let erased = Erased {
            deal_ids: erased_deals,
            contact_document_ids,
            storage_keys,
        };
        let audit = audit(&erased)?;
        let audit =
            ownership_requests::cancel_open(&mut tx, scope, id, Cancelled::Any, audit).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(AnonymizeResult::Anonymized(erased))
    }
}

#[cfg(test)]
mod tests;
