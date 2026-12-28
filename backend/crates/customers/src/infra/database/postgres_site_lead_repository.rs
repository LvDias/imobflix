use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Encryption, OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::membership;
use super::postgres_deal_repository::PropertyLock;
use super::scope::{sees_contact, sees_deal};
use super::{activities, contacts, deals, leads, places, site_lead_notices, stages};
use crate::application::repositories::traits::{
    Arrival, ContactConsent, LinkCopied, SiteLead, SiteLeadRepository,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Activity, ActivityContent, ActivityData, HistoryChange};
use crate::enterprise::value_objects::{FunnelKind, LeadIntent, Placement, StageKind, WhatsApp};

pub struct PostgresSiteLeadRepository {
    pool: PgPool,
    encryption: Encryption,
    property_lock: Arc<dyn PropertyLock>,
}

impl PostgresSiteLeadRepository {
    pub fn new(pool: PgPool, encryption: Encryption, property_lock: Arc<dyn PropertyLock>) -> Self {
        Self {
            pool,
            encryption,
            property_lock,
        }
    }
}

async fn hold_same_whatsapp(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    whatsapp: &WhatsApp,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM customers.contacts \
         WHERE workspace_id = $1 AND whatsapp = $2 AND deleted_at IS NULL AND transferred_at IS NULL \
         AND ownership IS DISTINCT FROM 'broker' ORDER BY id FOR SHARE",
    )
    .bind(workspace_id)
    .bind(whatsapp.as_e164())
    .fetch_all(conn)
    .await?)
}

async fn hold_open_deal(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    intent: LeadIntent,
) -> Result<Option<Uuid>, UseCaseError> {
    let roles: &[&str] = match intent {
        LeadIntent::Buy => &["buyer", "co_buyer"],
        LeadIntent::Sell => &["seller"],
    };
    let open: Vec<&str> = StageKind::ALL
        .iter()
        .filter(|kind| kind.is_open())
        .map(|kind| kind.as_str())
        .collect();
    Ok(sqlx::query_scalar(
        "SELECT d.id FROM customers.deals d \
         JOIN customers.stages s ON s.workspace_id = d.workspace_id AND s.id = d.stage_id \
         JOIN customers.deal_parties p ON p.workspace_id = d.workspace_id AND p.deal_id = d.id \
         WHERE d.workspace_id = $1 AND d.deleted_at IS NULL AND d.transferred_at IS NULL AND p.contact_id = $2 \
         AND p.role = ANY ($3) AND s.kind = ANY ($4) AND s.funnel = 'sale' \
         ORDER BY d.updated_at DESC, d.id DESC LIMIT 1 FOR SHARE OF d",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .bind(roles)
    .bind(open)
    .fetch_optional(conn)
    .await?)
}

async fn is_stored(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    form_id: Uuid,
    submission_id: Uuid,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM customers.lead_submissions \
         WHERE workspace_id = $1 AND form_id = $2 AND submission_id = $3)",
    )
    .bind(workspace_id)
    .bind(form_id)
    .bind(submission_id)
    .fetch_one(conn)
    .await?)
}

#[derive(sqlx::FromRow)]
struct ConsentRow {
    accepted_at: OffsetDateTime,
    page_url: Option<String>,
    form_name: String,
    consent_version: Option<i32>,
    text: Option<String>,
    notice: Option<String>,
    policy_url: Option<String>,
    policy_name: Option<String>,
}

pub(super) async fn consents(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    page: Option<PageRequest>,
) -> Result<Vec<ContactConsent>, UseCaseError> {
    let rows: Vec<ConsentRow> = sqlx::query_as(
        "SELECT s.accepted_at, s.page_url, f.name AS form_name, s.consent_version, t.text, t.notice, \
         t.policy_url, t.policy_name \
         FROM customers.lead_submissions s \
         JOIN customers.leads l ON l.workspace_id = s.workspace_id AND l.id = s.lead_id \
         JOIN customers.lead_forms f ON f.workspace_id = s.workspace_id AND f.id = s.form_id \
         LEFT JOIN customers.lead_form_consents t ON t.workspace_id = s.workspace_id \
         AND t.form_id = s.form_id AND t.version = s.consent_version \
         WHERE s.workspace_id = $1 AND l.contact_id = $2 \
         ORDER BY s.accepted_at DESC, s.lead_id DESC LIMIT $3 OFFSET $4",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .bind(page.map(|page| page.limit()))
    .bind(page.map_or(0, |page| page.offset()))
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| ContactConsent {
            accepted_at: row.accepted_at,
            page_url: row.page_url,
            form_name: row.form_name,
            consent_version: row.consent_version,
            text: row.text,
            notice: row.notice,
            policy_url: row.policy_url,
            policy_name: row.policy_name,
        })
        .collect())
}

async fn insert_card(
    conn: &mut PgConnection,
    encryption: &Encryption,
    property_lock: &dyn PropertyLock,
    arrival: &Arrival,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let Arrival::NewCard {
        card,
        possible_duplicate,
    } = arrival
    else {
        return Ok(());
    };
    if let Some(contact) = &card.contact {
        contacts::insert(conn, encryption, contact, card.origin).await?;
    }
    let deal = &card.deal;
    let stage_id = deal.data().stage_id;
    let workspace_id = deal.workspace_id();
    let scope = Scope::everything_in(workspace_id);
    let position = places::choose(conn, scope, stage_id, deal.id(), Placement::First).await?;
    deals::insert(conn, scope, &deal.at(position), None, now).await?;
    if let Some(LinkCopied::Property(copied)) = card.linked {
        property_lock
            .hold(conn, workspace_id, copied.id, copied.version)
            .await?;
    }
    if *possible_duplicate {
        sqlx::query(
            "UPDATE customers.deals SET possible_duplicate = true WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(deal.id())
        .execute(conn)
        .await?;
    }
    Ok(())
}

#[async_trait]
impl SiteLeadRepository for PostgresSiteLeadRepository {
    async fn is_stored(
        &self,
        workspace_id: Uuid,
        form_id: Uuid,
        submission_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        is_stored(&mut conn, workspace_id, form_id, submission_id).await
    }

    async fn receive(&self, sent: &SiteLead) -> Result<(), UseCaseError> {
        let (workspace_id, submission) = (sent.contact.workspace_id(), &sent.submission);
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('customers.site_leads:' || $1, 0))",
        )
        .bind(workspace_id.to_string())
        .execute(&mut *tx)
        .await?;
        if is_stored(&mut tx, workspace_id, submission.form_id, submission.id).await? {
            return Ok(());
        }
        let whatsapp = &sent.contact.data().whatsapp;
        let same_whatsapp = hold_same_whatsapp(&mut tx, workspace_id, whatsapp).await?;
        let open_deal = match same_whatsapp.as_slice() {
            [id] => hold_open_deal(&mut tx, workspace_id, *id, sent.lead.data().intent).await?,
            _ => None,
        };
        let stage_id = stages::list(&mut tx, workspace_id, false)
            .await?
            .iter()
            .find(|stage| stage.funnel() == FunnelKind::Sale && stage.kind() == StageKind::New)
            .map(|stage| stage.id())
            .ok_or_else(|| UseCaseError::Internal("workspace without its first stage".into()))?;
        let arrival = sent.arrive(stage_id, &same_whatsapp, open_deal)?;
        let now = clock::now();
        let property_lock = self.property_lock.as_ref();
        insert_card(&mut tx, &self.encryption, property_lock, &arrival, now).await?;
        let lead = arrival.lead();
        leads::insert(&mut tx, lead).await?;
        sqlx::query(
            "INSERT INTO customers.lead_submissions (lead_id, workspace_id, form_id, submission_id, \
             consent_version, page_url, accepted_at) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(lead.id())
        .bind(workspace_id)
        .bind(submission.form_id)
        .bind(submission.id)
        .bind(submission.consent_version)
        .bind(&submission.page_url)
        .bind(lead.data().received_at)
        .execute(&mut *tx)
        .await?;
        let entry = ActivityData {
            author_id: None,
            occurred_at: now,
            content: ActivityContent::History {
                deal_id: Some(lead.data().deal_id),
                change: HistoryChange::SiteForm {
                    contact_id: lead.data().contact_id,
                    form_name: submission.form_name.clone(),
                    message: lead.data().message.clone(),
                },
            },
        };
        activities::insert(&mut tx, &Activity::new(workspace_id, entry, now)?).await?;
        if submission.is_broker_site {
            site_lead_notices::mark(&mut tx, workspace_id, now).await?;
        }
        for event in arrival.events(&sent.owner)? {
            outbox::publish(&mut tx, &event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn dismiss_duplicate(
        &self,
        scope: Scope,
        deal_id: Uuid,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let sees = sees_deal("d", 3);
        let was_marked: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT d.possible_duplicate FROM customers.deals d WHERE d.workspace_id = $1 \
             AND d.id = $2 AND d.deleted_at IS NULL AND {sees} FOR UPDATE"
        )))
        .bind(workspace_id)
        .bind(deal_id)
        .bind(scope.only_user())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("deal"))?;
        if was_marked {
            sqlx::query(
                "UPDATE customers.deals SET possible_duplicate = false WHERE workspace_id = $1 AND id = $2",
            )
            .bind(workspace_id)
            .bind(deal_id)
            .execute(&mut *tx)
            .await?;
            outbox::publish(&mut tx, event).await?;
            tx.commit().await?;
        }
        Ok(())
    }

    async fn list_consents(
        &self,
        scope: Scope,
        contact_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<ContactConsent>, u64), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let sees = sees_contact("c", 3);
        let total: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT (SELECT count(*) FROM customers.lead_submissions s \
             JOIN customers.leads l ON l.workspace_id = s.workspace_id AND l.id = s.lead_id \
             WHERE l.workspace_id = c.workspace_id AND l.contact_id = c.id) \
             FROM customers.contacts c \
             WHERE c.workspace_id = $1 AND c.id = $2 AND c.deleted_at IS NULL AND {sees}"
        )))
        .bind(workspace_id)
        .bind(contact_id)
        .bind(scope.only_member())
        .fetch_optional(&self.pool)
        .await?;
        let total = total.ok_or(UseCaseError::NotFound("contact"))?;
        let mut conn = self.pool.acquire().await?;
        let consents = consents(&mut conn, workspace_id, contact_id, Some(page)).await?;
        Ok((consents, total.unsigned_abs()))
    }
}

#[cfg(test)]
mod tests;
