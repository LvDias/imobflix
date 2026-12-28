use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Encryption, OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime, Time};
use uuid::Uuid;

use super::activities::ProposalDetails;
use super::contacts::{LEFT_BEHIND, STILL_STORED, Strength};
use super::departure::refuse_held;
use super::departure_package::request::kept_by_rental;
use super::departure_requests::asked_before_arriving;
use super::erasure::{
    Cause, Closings, ONLY_PERSON, Reach, came_from, deals_of, erase, last_closing, lock_deals,
    refuse_open_erasure, rented, units_to_leave,
};
use super::membership;
use super::owned_properties::{OwnedProperties, refuse_named_by_another_captor};
use super::owner_notices::{self, Notice};
use super::ownership_requests::{Cancelled, add_history};
use super::postgres_contact_document_repository::ContactDocumentRow;
use super::postgres_contact_repository::phone_digits;
use super::postgres_site_lead_repository::consents;
use super::scope::{sees_contact, sees_deal, sees_deal_of};
use super::stored;
use super::targets::LIVE;
use super::{
    closing_owners, contacts, data_facts, deals, leads, ownership_requests,
    postgres_erasure_request_repository, property_searches, referrals,
};
use crate::application::repositories::traits::{
    AnonymizeResult, ArrivedFrom, ContactExport, ContactMerge, ErasureAudit, Exported,
    ExportedActivity, ExportedDeal, ExportedFollowUp, LabelTag, MergeResult, OwnedProperty,
    PersonRental, PrivacyRepository, PropertiesPreview, RemovedContact, RestorationPreview,
    SamePerson, SameWhatsApp, SharedDeal, ShownToErase,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, ContactDocument, HistoryChange, OwnerNoticeKind};
use crate::enterprise::value_objects::{FunnelKind, retention};

/// To who may not see the deal or the property that stops it. The same for both, or the answer would say which.
const HIDDEN_REASON: &str = "Não dá para unir estes cadastros. Fale com quem administra a conta.";

const NEEDS_A_REQUEST: &str = "Este cliente foi trazido por outra pessoa. Para apagar, abra um pedido: ela tem alguns dias para contestar.";

const BROKER_LEFT: &str = "Quem trouxe este cliente saiu da imobiliária. Não dá para restaurar.";

/// [to confirm with the lawyer] Who restores sees that request in the list of requests, so it tells nothing new.
const ASKED_TO_ERASE: &str = "Houve um pedido para apagar todos os dados deste cliente, encerrado sem o documento da pessoa. Não dá para restaurar.";

/// The page of the departure shows this request to who left.
const WAITS_FOR_WHO_LEFT: &str = "Há um pedido para apagar dados deste cliente, feito na imobiliária de onde ele veio, sem resposta. Quem trouxe o cliente responde na página da saída.";

/// [to confirm with the lawyer] Not how it ended: the page of the departure does not say it either.
const ASKED_IN_THE_AGENCY: &str = "Houve um pedido para apagar os dados deste cliente na imobiliária de onde ele veio. Não dá para restaurar.";

/// It does not say whose record it is.
const DOCUMENT_ELSEWHERE: &str = "Outro cadastro já tem o CPF ou CNPJ deste cliente.";

pub struct PostgresPrivacyRepository {
    pool: PgPool,
    encryption: Encryption,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresPrivacyRepository {
    pub fn new(pool: PgPool, encryption: Encryption, properties: Arc<dyn OwnedProperties>) -> Self {
        Self {
            pool,
            encryption,
            properties,
        }
    }
}

#[derive(sqlx::FromRow)]
struct ActivityRow {
    kind: String,
    deal_id: Option<Uuid>,
    occurred_at: OffsetDateTime,
    body: Option<String>,
    amount_cents: Option<i64>,
    proposal: Option<Json<ProposalDetails>>,
    is_removed: bool,
}

#[derive(sqlx::FromRow)]
struct FollowUpRow {
    action: String,
    deal_id: Option<Uuid>,
    due_on: Date,
    due_time: Option<Time>,
    completed_at: Option<OffsetDateTime>,
    is_visit: bool,
    note: Option<String>,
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
    let ids = seen.map(Contact::id);
    contacts::hold_with_merged(conn, workspace_id, &ids, Strength::Update).await?;
    let locked: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, version FROM customers.contacts \
         WHERE workspace_id = $1 AND id = ANY ($2) AND deleted_at IS NULL ORDER BY id FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(ids)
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
        "WITH gone AS (DELETE FROM customers.closing_owners WHERE workspace_id = $1 AND contact_id = $3 \
         RETURNING deal_id, closing_id, recorded_at) \
         INSERT INTO customers.closing_owners (workspace_id, deal_id, closing_id, contact_id, recorded_at) \
         SELECT $1, deal_id, closing_id, $2, recorded_at FROM gone ON CONFLICT DO NOTHING",
        "UPDATE customers.leads SET contact_id = $2, updated_at = now() \
         WHERE workspace_id = $1 AND contact_id = $3",
        // By id: erasing who is in this history changes some of the same lines.
        "WITH held AS MATERIALIZED (SELECT id FROM customers.activities \
         WHERE workspace_id = $1 AND contact_id = $3 ORDER BY id FOR UPDATE) \
         UPDATE customers.activities a SET contact_id = $2, updated_at = now() \
         FROM held WHERE a.id = held.id",
        "UPDATE customers.follow_ups SET contact_id = $2, updated_at = now() \
         WHERE workspace_id = $1 AND contact_id = $3",
        "UPDATE customers.contact_documents SET contact_id = $2, updated_at = now() \
         WHERE workspace_id = $1 AND contact_id = $3",
        "UPDATE customers.ownership_requests SET contact_id = $2 \
         WHERE workspace_id = $1 AND contact_id = $3",
        "UPDATE customers.owner_notices SET contact_id = $2 \
         WHERE workspace_id = $1 AND contact_id = $3",
        "UPDATE customers.erasure_requests SET contact_id = $2 \
         WHERE workspace_id = $1 AND contact_id = $3",
        "UPDATE customers.arrivals SET contact_id = $2 WHERE workspace_id = $1 AND contact_id = $3 \
         AND NOT EXISTS (SELECT FROM customers.arrivals WHERE contact_id = $2)",
        "UPDATE customers.arrivals SET repeated_document_of = NULLIF($2, contact_id) \
         WHERE workspace_id = $1 AND repeated_document_of IN ($2, $3)",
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

const SERIALIZATION_FAILURE: &str = "40001";

fn changed_meanwhile(error: sqlx::Error) -> UseCaseError {
    match error.as_database_error().and_then(|error| error.code()) {
        Some(code) if code == SERIALIZATION_FAILURE => UseCaseError::Conflict("contact".into()),
        _ => error.into(),
    }
}

#[async_trait]
impl PrivacyRepository for PostgresPrivacyRepository {
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<Contact>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        contacts::find(&mut conn, &self.encryption, scope, id).await
    }

    async fn refuse_other_origins(
        &self,
        scope: Scope,
        pair: [&Contact; 2],
    ) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        refuse_held(&mut conn, scope, &pair.map(Contact::id)).await?;
        data_facts::owner_of_pair(&mut conn, scope, pair).await?;
        Ok(())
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
        // Read again under the locks: a change of either raises the version, checked below.
        let receivers: Vec<Uuid> = sqlx::query_scalar(
            "SELECT member_id FROM customers.contacts, \
             LATERAL (VALUES (owner_member_id), (assignee_member_id)) receiver (member_id) \
             WHERE workspace_id = $1 AND id IN ($2, $3) AND member_id IS NOT NULL",
        )
        .bind(workspace_id)
        .bind(kept_id)
        .bind(removed_id)
        .fetch_all(&self.pool)
        .await?;
        let mut tx = membership::begin(&self.pool, scope, &receivers).await?;
        lock_unchanged(&mut tx, workspace_id, [before, removed]).await?;
        refuse_held(&mut tx, scope, &[kept_id, removed_id]).await?;
        ownership_requests::refuse_open(&mut tx, workspace_id, [kept_id, removed_id]).await?;
        refuse_open_erasure(&mut tx, workspace_id, &[kept_id, removed_id], true).await?;
        if scope.agency_member_id().is_some() {
            let brought_by: Option<Uuid> = sqlx::query_scalar(
                "SELECT owner_member_id FROM customers.contacts WHERE workspace_id = $1 AND id = $2",
            )
            .bind(workspace_id)
            .bind(kept_id)
            .fetch_one(&mut *tx)
            .await?;
            let (properties, both) = (self.properties.as_ref(), [kept_id, removed_id]);
            refuse_named_by_another_captor(
                properties,
                &mut tx,
                workspace_id,
                &both,
                brought_by,
                None,
            )
            .await?;
        }
        data_facts::merge(&mut tx, &self.encryption, scope, [before, after, removed]).await?;
        for deal_id in lock_deals(&mut tx, workspace_id, removed_id).await? {
            let Some(deal) =
                deals::find(&mut tx, Scope::everything_in(workspace_id), deal_id).await?
            else {
                continue;
            };
            let Some(merged) = deal.with_merged_contact(kept_id, removed_id)? else {
                if deals::find(&mut tx, scope, deal_id).await?.is_none() {
                    return Err(UseCaseError::Refused(HIDDEN_REASON.into()));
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
                return Err(UseCaseError::Refused(HIDDEN_REASON.into()));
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
        referrals::merge(&mut tx, workspace_id, author_id, kept_id, removed_id).await?;
        property_searches::merge(&mut tx, workspace_id, author_id, kept_id, removed_id, now)
            .await?;
        move_to(&mut tx, workspace_id, kept_id, removed_id).await?;
        let pair = [kept_id, removed_id];
        let moved = self.properties.move_owner(&mut tx, workspace_id, pair, now);
        moved.await.map_err(|error| match error {
            UseCaseError::Refused(_) if scope.only_member().is_some() => {
                UseCaseError::Refused(HIDDEN_REASON.into())
            }
            error => error,
        })?;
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
        // A departure that committed meanwhile fails this lock instead of being exported.
        sqlx::query(
            "SELECT 1 FROM customers.contacts WHERE workspace_id = $1 AND id = $2 FOR SHARE",
        )
        .bind(workspace_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(changed_meanwhile)?;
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
        let takes_part: Vec<(Uuid, String, String, bool, bool)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT d.id, s.name, s.funnel, {ONLY_PERSON}, d.deleted_at IS NOT NULL FROM customers.deals d \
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
        for (deal_id, stage, funnel, is_only_person, is_removed) in takes_part {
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
                    developer: None,
                    units: Vec::new(),
                    stage,
                    funnel: stored("stages.funnel", FunnelKind::parse(&funnel))?,
                    is_only_person,
                    checklist,
                },
                is_removed,
            });
        }
        let development_of =
            |one: &Exported<ExportedDeal>| one.item.deal.data().property.development_id;
        let developments: Vec<Uuid> = exported_deals.iter().filter_map(development_of).collect();
        if !developments.is_empty() {
            let developers = self
                .properties
                .developer_names(&mut tx, workspace_id, &developments)
                .await?;
            let developers: HashMap<Uuid, String> = developers.into_iter().collect();
            for one in &mut exported_deals {
                let id = development_of(one);
                one.item.developer = id.and_then(|id| developers.get(&id).cloned());
            }
        }

        let deal_ids: Vec<Uuid> = exported_deals
            .iter()
            .map(|one| one.item.deal.id())
            .collect();
        let unit_of = |one: &ExportedDeal| one.deal.data().property.unit_id;
        let unit_ids: Vec<Uuid> = exported_deals
            .iter()
            .filter_map(|one| unit_of(&one.item))
            .collect();
        let units = self
            .properties
            .units_of(&mut tx, workspace_id, &deal_ids, &unit_ids)
            .await?;
        for one in &mut exported_deals {
            let (id, linked) = (one.item.deal.id(), unit_of(&one.item));
            let of_deal = units.iter().filter_map(|unit| {
                let mut unit = unit.clone();
                unit.reservations.retain(|kept| kept.deal_id == id);
                (linked == Some(unit.id) || !unit.reservations.is_empty()).then_some(unit)
            });
            one.item.units = of_deal.collect();
        }

        let sees = sees_deal_of("t", 4);
        let body = referrals::exported_body(5);
        let activities: Vec<ActivityRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT t.kind, t.deal_id, t.occurred_at, {body} AS body, t.amount_cents, \
             CASE WHEN t.kind = 'proposal' THEN t.details -> 'proposal' END AS proposal, \
             t.deleted_at IS NOT NULL OR NOT {LIVE} AS is_removed FROM customers.activities t \
             WHERE t.workspace_id = $1 AND (t.contact_id = $2 OR t.deal_id = ANY ($3)) \
             AND {sees} ORDER BY t.occurred_at, t.id"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(&own_deals)
        .bind(scope.only_user())
        .bind(scope.only_member())
        .fetch_all(&mut *tx)
        .await?;
        let sees = sees_deal_of("t", 3);
        let follow_ups: Vec<FollowUpRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT t.action, t.deal_id, t.due_on, t.due_time, t.completed_at, t.is_visit, t.note, \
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

        let (property_referrals, property_referrals_made) =
            referrals::of_properties(&mut tx, &*self.properties, scope, id).await?;
        let export = ContactExport {
            ownership_requests: ownership_requests::list_of(&mut tx, workspace_id, id).await?,
            erasure_requests: postgres_erasure_request_repository::list_of(
                &mut tx,
                workspace_id,
                id,
            )
            .await?,
            previous_contacts: owner_notices::list_previous(
                &mut tx,
                &self.encryption,
                workspace_id,
                id,
            )
            .await?,
            closings_as_owner: closing_owners::list(&mut tx, workspace_id, id).await?,
            properties: self.properties.export(&mut tx, workspace_id, id).await?,
            property_authorizations: self
                .properties
                .export_authorizations(&mut tx, workspace_id, id)
                .await?,
            rentals: self
                .properties
                .export_rentals(&mut tx, workspace_id, id)
                .await?,
            rental_transfers: self
                .properties
                .export_rental_transfers(&mut tx, workspace_id, id)
                .await?,
            kept_values: data_facts::list_kept(&mut tx, &self.encryption, &contact).await?,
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
            referral: referrals::received(&mut tx, scope, id).await?,
            referrals_made: referrals::made(&mut tx, scope, id).await?,
            property_referrals,
            property_referrals_made,
            property_search: property_searches::find(&mut tx, workspace_id, id, false)
                .await?
                .map(|stored| stored.search),
            activities: activities
                .into_iter()
                .map(|row| Exported {
                    item: ExportedActivity {
                        kind: row.kind,
                        deal_id: row.deal_id,
                        occurred_at: row.occurred_at,
                        text: row.body,
                        amount_cents: row.amount_cents,
                        proposal: row.proposal.and_then(|proposal| proposal.0.read()),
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
                        is_visit: row.is_visit,
                        note: row.note,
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
        let removed: Vec<(Uuid, String, Option<String>, OffsetDateTime, bool, bool)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT id, name, nullif(right(whatsapp, 4), ''), deleted_at, \
                 owner_member_id IS NOT NULL AND owner_member_id IS DISTINCT FROM $7 AND NOT {LEFT_BEHIND}, \
                 EXISTS (SELECT FROM customers.erasure_requests r \
                 WHERE r.workspace_id = contacts.workspace_id AND r.contact_id = contacts.id \
                 AND r.target = 'contact' AND r.status = 'open') {filtered} \
                 ORDER BY deleted_at DESC, id DESC LIMIT $5 OFFSET $6"
            )))
            .bind(scope.workspace_id())
            .bind(text)
            .bind(&digits)
            .bind(scope.only_member())
            .bind(page.limit())
            .bind(page.offset())
            .bind(scope.agency_member_id())
            .fetch_all(&mut *conn)
            .await?;
        let removed = removed
            .into_iter()
            .map(
                |(
                    id,
                    name,
                    whatsapp_last_digits,
                    removed_at,
                    takes_a_request,
                    has_open_request,
                )| RemovedContact {
                    id,
                    name,
                    whatsapp_last_digits,
                    removed_at,
                    takes_a_request,
                    has_open_request,
                },
            )
            .collect();
        Ok((removed, total.unsigned_abs()))
    }

    async fn preview_restoration(
        &self,
        scope: Scope,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<RestorationPreview, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let sees = sees_contact("contacts", 3);
        let mut conn = self.pool.acquire().await?;
        let whatsapp: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT whatsapp FROM customers.contacts WHERE workspace_id = $1 AND id = $2 \
             AND deleted_at IS NOT NULL AND {STILL_STORED} AND {sees}"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(scope.only_member())
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(UseCaseError::NotFound("contact"))?;
        // The ones of a deal follow the deal, and not the customer.
        let (follow_ups, late_follow_ups): (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE due_on < $3) \
             FROM customers.follow_ups WHERE workspace_id = $1 AND contact_id = $2 \
             AND deal_id IS NULL AND completed_at IS NULL AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(clock::business_date(now))
        .fetch_one(&mut *conn)
        .await?;
        let same_whatsapp: Vec<(Uuid, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT id, name FROM customers.contacts WHERE workspace_id = $1 AND whatsapp = $2 AND whatsapp <> '' \
             AND deleted_at IS NULL AND {STILL_STORED} AND {sees} ORDER BY created_at, id LIMIT 20"
        )))
        .bind(workspace_id)
        .bind(whatsapp)
        .bind(scope.only_member())
        .fetch_all(&mut *conn)
        .await?;
        Ok(RestorationPreview {
            follow_ups: follow_ups.unsigned_abs(),
            late_follow_ups: late_follow_ups.unsigned_abs(),
            same_whatsapp: same_whatsapp
                .into_iter()
                .map(|(id, name)| SameWhatsApp { id, name })
                .collect(),
        })
    }

    async fn restore(
        &self,
        scope: Scope,
        id: Uuid,
        now: OffsetDateTime,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let sees = sees_contact("contacts", 3);
        let removed = format!(
            "FROM customers.contacts WHERE workspace_id = $1 AND id = $2 \
             AND deleted_at IS NOT NULL AND {STILL_STORED} AND {sees}"
        );
        // Read before the locks, to know whose memberships to hold. The version tells below whether it still holds.
        let (seen, owner, assignee, has_owner_left): (i64, Option<Uuid>, Option<Uuid>, bool) =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT version, owner_member_id, assignee_member_id, \
                 EXISTS (SELECT FROM customers.departures gone WHERE gone.workspace_id = contacts.workspace_id \
                 AND gone.member_id = contacts.owner_member_id) {removed}"
            )))
            .bind(workspace_id)
            .bind(id)
            .bind(scope.only_member())
            .fetch_optional(&self.pool)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        if has_owner_left {
            return Err(UseCaseError::Refused(BROKER_LEFT.into()));
        }
        let receivers: Vec<Uuid> = [owner, assignee].into_iter().flatten().collect();
        let mut tx = membership::begin(&self.pool, scope, &receivers).await?;
        let version: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT version {removed} FOR UPDATE"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(scope.only_member())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("contact"))?;
        if version != seen {
            return Err(UseCaseError::Conflict("contact".into()));
        }
        refuse_open_erasure(&mut tx, workspace_id, &[id], true).await?;
        // Another one cancelled later does not undo it.
        let was_asked_to_erase: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM customers.erasure_requests \
             WHERE workspace_id = $1 AND contact_id = $2 AND target = 'contact' AND status = 'fallen')",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if was_asked_to_erase {
            return Err(UseCaseError::Refused(ASKED_TO_ERASE.into()));
        }
        let asked = asked_before_arriving(&mut tx, workspace_id, id).await?;
        if asked.is_open {
            return Err(UseCaseError::Refused(WAITS_FOR_WHO_LEFT.into()));
        }
        if asked.has_fallen {
            return Err(UseCaseError::Refused(ASKED_IN_THE_AGENCY.into()));
        }
        sqlx::query(
            "UPDATE customers.contacts SET deleted_at = NULL, updated_at = $3, version = version + 1 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|error| match contacts::document_taken(error) {
            UseCaseError::Validation { .. } => UseCaseError::Refused(DOCUMENT_ELSEWHERE.into()),
            error => error,
        })?;
        let kind = OwnerNoticeKind::ContactEdited;
        owner_notices::tell_owner(&mut tx, scope, id, kind, Notice::default(), now).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn takes_a_request(&self, scope: Scope, id: Uuid) -> Result<bool, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        contacts::takes_a_request(&mut conn, scope, id).await
    }

    async fn list_rentals(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Vec<PersonRental>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        contacts::find_even_removed(&mut conn, &self.encryption, scope, id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        let rentals = self
            .properties
            .list_rentals(&mut conn, scope.workspace_id(), id);
        rentals.await
    }

    async fn list_owned_properties(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Vec<OwnedProperty>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        contacts::find_even_removed(&mut conn, &self.encryption, scope, id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        let owned = self.properties.list(&mut conn, scope.workspace_id(), id);
        owned.await
    }

    async fn preview_in_properties(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<PropertiesPreview, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        contacts::find_even_removed(&mut conn, &self.encryption, scope, id)
            .await?
            .ok_or(UseCaseError::NotFound("contact"))?;
        let workspace_id = scope.workspace_id();
        let came_from = came_from(&mut conn, workspace_id, id).await?;
        let left_as: Vec<Uuid> = came_from.iter().map(|one| one.contact_id).collect();
        let properties = self.properties.as_ref();
        let mut preview = properties
            .preview(&mut conn, workspace_id, id, &left_as)
            .await?;
        preview.leaving_units = units_to_leave(&mut conn, properties, workspace_id, id).await?;
        for departed in came_from {
            let kept = kept_by_rental(&mut conn, properties, departed, clock::now()).await?;
            preview.kept_on_the_way = preview.kept_on_the_way.max(kept);
        }
        Ok(preview)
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
        let deals: Vec<(Uuid, Option<String>, bool, bool)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT d.id, d.property_title, d.deleted_at IS NOT NULL, d.transferred_at IS NOT NULL FROM customers.deals d \
                 JOIN customers.deal_parties p ON p.workspace_id = d.workspace_id AND p.deal_id = d.id \
                 WHERE d.workspace_id = $1 AND p.contact_id = $2 AND NOT {ONLY_PERSON} ORDER BY d.id DESC"
            )))
            .bind(workspace_id)
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
        Ok(deals
            .into_iter()
            .map(|(id, property_title, is_removed, has_left)| SharedDeal {
                id,
                property_title,
                is_removed,
                has_left,
            })
            .collect())
    }

    async fn list_same_person(
        &self,
        scope: Scope,
        id: Uuid,
    ) -> Result<Vec<SamePerson>, UseCaseError> {
        let sees = sees_contact("other", 3);
        let rows: Vec<(Uuid, String, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT other.id, other.name, other.deleted_at IS NOT NULL FROM customers.contacts own \
             JOIN customers.contacts other ON other.workspace_id = own.workspace_id \
             AND other.document = own.document AND other.id <> own.id \
             WHERE own.workspace_id = $1 AND own.id = $2 AND other.merged_into_id IS NULL \
             AND other.anonymized_at IS NULL AND {sees} ORDER BY other.created_at, other.id LIMIT 20"
        )))
        .bind(scope.workspace_id())
        .bind(id)
        .bind(scope.only_member())
        .fetch_all(&self.pool)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(|(id, name, is_removed)| SamePerson {
                id,
                name,
                is_removed,
            })
            .collect())
    }

    async fn list_arrived_from(
        &self,
        scope: Scope,
        user_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Vec<ArrivedFrom>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut conn = self.pool.acquire().await?;
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT p.departure_id, p.contact_id FROM customers.contacts c \
             JOIN customers.arrivals a ON a.workspace_id = c.workspace_id AND a.contact_id = c.id \
             JOIN customers.departure_packages p ON p.id = a.package_id \
             JOIN customers.departures e ON e.id = p.departure_id AND e.user_id = $3 \
             WHERE c.workspace_id = $1 AND (c.id = $2 OR c.merged_into_id = $2) \
             ORDER BY a.arrived_at, p.contact_id",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(user_id)
        .fetch_all(&mut *conn)
        .await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let deal_ids = deals_of(&mut conn, workspace_id, id).await?;
        let closed_on =
            last_closing(&mut conn, workspace_id, id, &deal_ids, Closings::Every).await?;
        let today = clock::business_date(now);
        let rentals = self.properties.list_rentals(&mut conn, workspace_id, id);
        let is_kept = closed_on.is_some_and(|day| today < retention::may_erase_from(day))
            || rentals.await?.iter().any(|one| one.keeps_data(today));
        if is_kept {
            return Ok(Vec::new());
        }
        let rows = rows.into_iter();
        Ok(rows
            .map(|(departure_id, contact_id)| ArrivedFrom {
                departure_id,
                contact_id,
            })
            .collect())
    }

    async fn anonymize(
        &self,
        scope: Scope,
        id: Uuid,
        typed_name: &str,
        shown: &ShownToErase,
        now: OffsetDateTime,
        audit: ErasureAudit<'_>,
    ) -> Result<AnonymizeResult, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        contacts::hold_with_merged(&mut tx, workspace_id, &[id], Strength::Update).await?;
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

        if contacts::takes_a_request(&mut tx, scope, id).await? {
            return Err(UseCaseError::Refused(NEEDS_A_REQUEST.into()));
        }
        let deal_ids = lock_deals(&mut tx, workspace_id, id).await?;
        // What follows may change while a property of theirs is not held.
        self.properties.lock(&mut tx, workspace_id, id).await?;
        let today = clock::business_date(now);
        let rented = rented(&mut tx, self.properties.as_ref(), workspace_id, id, now).await?;
        if let Some(refusal) = rented.refusal {
            return Err(UseCaseError::Refused(refusal));
        }
        let of_deals = last_closing(&mut tx, workspace_id, id, &deal_ids, Closings::Every).await?;
        if let Some(closed_on) = of_deals.max(rented.ended_on)
            && today < retention::may_erase_from(closed_on)
        {
            let of_rental = of_deals != Some(closed_on);
            let owned = closing_owners::list(&mut tx, workspace_id, id).await?;
            let as_owner = !of_rental && owned.last() == Some(&closed_on);
            return Ok(AnonymizeResult::Retained {
                closed_on,
                as_owner,
                of_rental,
            });
        }
        if !same_name {
            return Ok(AnonymizeResult::OtherName);
        }
        let who: Vec<Uuid> = scope.agency_member().iter().map(|who| who.id).collect();
        let cause = Cause::Request {
            reach: Reach::Everything,
            knows_already: &who,
        };
        let erased = erase(
            &mut tx,
            self.properties.as_ref(),
            workspace_id,
            id,
            &deal_ids,
            cause,
            now,
        )
        .await?;
        erased.require_shown(shown)?;
        let audit = audit(&erased)?;
        let audit =
            ownership_requests::cancel_open(&mut tx, scope, id, Cancelled::Any, audit).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(AnonymizeResult::Anonymized(Box::new(erased)))
    }
}

#[cfg(test)]
mod tests;
