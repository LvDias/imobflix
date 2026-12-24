use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::scope::{sees_deal, sees_deal_of};
use super::stored;
use crate::application::repositories::traits::Exported;
use crate::application::scope::Scope;
use crate::enterprise::entities::{Lead, LeadData, Utm};
use crate::enterprise::value_objects::{LeadIntent, LeadSource};

const COLUMNS: &str = "id, workspace_id, version, contact_id, deal_id, intent, source, campaign, utm_source, \
     utm_medium, utm_campaign, utm_term, utm_content, property_of_interest, down_payment_cents, \
     desired_installment_cents, message, received_at, external_reference";

#[derive(sqlx::FromRow)]
struct LeadRow {
    id: Uuid,
    workspace_id: Uuid,
    contact_id: Uuid,
    deal_id: Uuid,
    intent: String,
    source: Option<String>,
    campaign: Option<String>,
    utm_source: Option<String>,
    utm_medium: Option<String>,
    utm_campaign: Option<String>,
    utm_term: Option<String>,
    utm_content: Option<String>,
    property_of_interest: Option<String>,
    down_payment_cents: Option<i64>,
    desired_installment_cents: Option<i64>,
    message: Option<String>,
    received_at: OffsetDateTime,
    external_reference: Option<String>,
    version: i64,
}

impl TryFrom<LeadRow> for Lead {
    type Error = UseCaseError;

    fn try_from(row: LeadRow) -> Result<Self, Self::Error> {
        let data = LeadData {
            contact_id: row.contact_id,
            deal_id: row.deal_id,
            intent: stored("leads.intent", LeadIntent::parse(&row.intent))?,
            source: row
                .source
                .map(|value| stored("leads.source", LeadSource::parse(&value)))
                .transpose()?,
            campaign: row.campaign,
            utm: Utm {
                source: row.utm_source,
                medium: row.utm_medium,
                campaign: row.utm_campaign,
                term: row.utm_term,
                content: row.utm_content,
            },
            property_of_interest: row.property_of_interest,
            down_payment_cents: row.down_payment_cents,
            desired_installment_cents: row.desired_installment_cents,
            message: row.message,
            received_at: row.received_at,
            external_reference: row.external_reference,
        };
        Ok(Lead::restore(row.id, row.workspace_id, row.version, data))
    }
}

pub async fn insert(conn: &mut PgConnection, lead: &Lead) -> Result<(), UseCaseError> {
    let data = lead.data();
    sqlx::query(
        "INSERT INTO customers.leads (id, workspace_id, contact_id, deal_id, intent, source, campaign, \
         utm_source, utm_medium, utm_campaign, utm_term, utm_content, property_of_interest, \
         down_payment_cents, desired_installment_cents, message, received_at, external_reference, version, \
         created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, now(), now())",
    )
    .bind(lead.id())
    .bind(lead.workspace_id())
    .bind(data.contact_id)
    .bind(data.deal_id)
    .bind(data.intent.as_str())
    .bind(data.source.map(LeadSource::as_str))
    .bind(&data.campaign)
    .bind(&data.utm.source)
    .bind(&data.utm.medium)
    .bind(&data.utm.campaign)
    .bind(&data.utm.term)
    .bind(&data.utm.content)
    .bind(&data.property_of_interest)
    .bind(data.down_payment_cents)
    .bind(data.desired_installment_cents)
    .bind(&data.message)
    .bind(data.received_at)
    .bind(&data.external_reference)
    .bind(lead.version())
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn update(
    conn: &mut PgConnection,
    before: &Lead,
    after: &Lead,
) -> Result<(), UseCaseError> {
    // A departure holds the customer, so what `find` read may have ended while it was awaited.
    let is_here: Option<bool> = sqlx::query_scalar(
        "SELECT anonymized_at IS NULL AND transferred_at IS NULL FROM customers.contacts \
         WHERE workspace_id = $1 AND id = $2 FOR SHARE",
    )
    .bind(before.workspace_id())
    .bind(before.data().contact_id)
    .fetch_optional(&mut *conn)
    .await?;
    if is_here != Some(true) {
        return Err(UseCaseError::NotFound("lead"));
    }
    let data = after.data();
    let updated = sqlx::query(
        "UPDATE customers.leads SET version = $4, intent = $5, source = $6, campaign = $7, \
         utm_source = $8, utm_medium = $9, utm_campaign = $10, utm_term = $11, utm_content = $12, \
         property_of_interest = $13, down_payment_cents = $14, desired_installment_cents = $15, \
         message = $16, updated_at = now() \
         WHERE workspace_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL",
    )
    .bind(before.workspace_id())
    .bind(before.id())
    .bind(before.version())
    .bind(after.version())
    .bind(data.intent.as_str())
    .bind(data.source.map(LeadSource::as_str))
    .bind(&data.campaign)
    .bind(&data.utm.source)
    .bind(&data.utm.medium)
    .bind(&data.utm.campaign)
    .bind(&data.utm.term)
    .bind(&data.utm.content)
    .bind(&data.property_of_interest)
    .bind(data.down_payment_cents)
    .bind(data.desired_installment_cents)
    .bind(&data.message)
    .execute(conn)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("lead".into()));
    }
    Ok(())
}

pub async fn find(
    conn: &mut PgConnection,
    scope: Scope,
    id: Uuid,
) -> Result<Option<Lead>, UseCaseError> {
    let sees = sees_deal("d", 3);
    let sql = format!(
        "SELECT {COLUMNS} FROM customers.leads \
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL \
         AND deal_id IN (SELECT d.id FROM customers.deals d \
         WHERE d.workspace_id = $1 AND d.deleted_at IS NULL AND {sees}) \
         AND contact_id NOT IN (SELECT c.id FROM customers.contacts c \
         WHERE c.workspace_id = $1 AND (c.anonymized_at IS NOT NULL OR c.transferred_at IS NOT NULL))"
    );
    sqlx::query_as::<_, LeadRow>(sqlx::AssertSqlSafe(sql))
        .bind(scope.workspace_id())
        .bind(id)
        .bind(scope.only_user())
        .fetch_optional(conn)
        .await?
        .map(TryInto::try_into)
        .transpose()
}

#[derive(sqlx::FromRow)]
struct ExportedLeadRow {
    #[sqlx(flatten)]
    lead: LeadRow,
    is_removed: bool,
}

pub async fn list_even_removed(
    conn: &mut PgConnection,
    scope: Scope,
    contact_id: Uuid,
) -> Result<Vec<Exported<Lead>>, UseCaseError> {
    let sees = sees_deal_of("leads", 3);
    let sql = format!(
        "SELECT {COLUMNS}, deleted_at IS NOT NULL OR deal_id IN (SELECT d.id FROM customers.deals d \
         WHERE d.workspace_id = $1 AND d.deleted_at IS NOT NULL) AS is_removed FROM customers.leads \
         WHERE workspace_id = $1 AND contact_id = $2 AND {sees} ORDER BY received_at DESC, id DESC"
    );
    sqlx::query_as::<_, ExportedLeadRow>(sqlx::AssertSqlSafe(sql))
        .bind(scope.workspace_id())
        .bind(contact_id)
        .bind(scope.only_user())
        .fetch_all(conn)
        .await?
        .into_iter()
        .map(|row| {
            Ok(Exported {
                item: row.lead.try_into()?,
                is_removed: row.is_removed,
            })
        })
        .collect()
}

pub async fn list_by_deal(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    deal_id: Uuid,
) -> Result<Vec<Lead>, UseCaseError> {
    let sql = format!(
        "SELECT {COLUMNS} FROM customers.leads \
         WHERE workspace_id = $1 AND deal_id = $2 AND deleted_at IS NULL ORDER BY received_at DESC, id DESC"
    );
    sqlx::query_as::<_, LeadRow>(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(deal_id)
        .fetch_all(conn)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use sqlx::PgPool;

    use super::*;
    use crate::test_support::{insert_contact, insert_deal};

    #[sqlx::test(migrations = "./migrations")]
    async fn a_lead_round_trips_and_never_joins_two_workspaces(pool: PgPool) {
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let contact = insert_contact(&pool, ana, "Ana Inventada").await;
        let deal = insert_deal(&pool, &[&contact]).await;
        let foreign = insert_contact(&pool, bia, "Bia Inventada").await;
        let text = |value: &str| Some(value.to_string());
        let data = LeadData {
            contact_id: contact.id(),
            deal_id: deal.id(),
            intent: LeadIntent::Sell,
            source: Some(LeadSource::Ad),
            campaign: text("Verão"),
            utm: Utm {
                source: text("a"),
                medium: text("b"),
                campaign: text("c"),
                term: text("d"),
                content: text("e"),
            },
            property_of_interest: text("Residencial Inventado"),
            down_payment_cents: Some(5_000_000),
            desired_installment_cents: Some(250_000),
            message: text("Tenho interesse\nna planta."),
            received_at: clock::now(),
            external_reference: text("PLANILHA-7"),
        };
        let lead = Lead::new(ana, data.clone()).unwrap();
        let mut conn = pool.acquire().await.unwrap();

        insert(&mut conn, &lead).await.unwrap();

        let found = list_by_deal(&mut conn, ana, deal.id()).await.unwrap();
        assert!(found == [lead.clone()]);
        let changed = LeadData {
            source: None,
            utm: Utm::default(),
            message: text("Outra mensagem"),
            ..data.clone()
        };
        let changed = lead.updated(changed).unwrap();
        update(&mut conn, &lead, &changed).await.unwrap();
        let stale = update(&mut conn, &lead, &changed).await.unwrap_err();
        assert_eq!(stale.status().as_u16(), 409);
        assert!(
            find(&mut conn, Scope::everything_in(ana), lead.id())
                .await
                .unwrap()
                == Some(changed.clone())
        );
        assert!(
            find(&mut conn, Scope::everything_in(bia), lead.id())
                .await
                .unwrap()
                .is_none()
        );
        let intruder = Lead::restore(lead.id(), bia, changed.version(), data.clone());
        assert!(update(&mut conn, &intruder, &intruder).await.is_err());
        let elsewhere = list_by_deal(&mut conn, bia, deal.id()).await.unwrap();
        assert!(elsewhere.is_empty());
        let mixed = LeadData {
            contact_id: foreign.id(),
            ..data
        };
        for workspace_id in [ana, bia] {
            let mixed = Lead::new(workspace_id, mixed.clone()).unwrap();
            assert!(insert(&mut conn, &mixed).await.is_err());
        }
    }

    #[test]
    fn negative_amounts_return_422_on_their_field() {
        let data = LeadData {
            contact_id: Uuid::now_v7(),
            deal_id: Uuid::now_v7(),
            intent: LeadIntent::Buy,
            source: None,
            campaign: None,
            utm: Utm::default(),
            property_of_interest: None,
            down_payment_cents: Some(-1),
            desired_installment_cents: None,
            message: None,
            received_at: clock::now(),
            external_reference: None,
        };
        let error = Lead::new(Uuid::now_v7(), data).unwrap_err().body().error;
        assert_eq!(error.field.as_deref(), Some("down_payment_cents"));
    }
}
