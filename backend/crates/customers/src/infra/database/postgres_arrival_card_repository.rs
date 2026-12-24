use std::collections::BTreeMap;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::PgPool;
use sqlx::types::Json;
use time::macros::format_description;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::scope::sees_contact;
use super::{membership, stored};
use crate::application::repositories::traits::{ArrivalCard, ArrivalCardRepository, ArrivalStep};
use crate::application::scope::Scope;
use crate::enterprise::entities::DataBlock;

pub struct PostgresArrivalCardRepository {
    pool: PgPool,
}

impl PostgresArrivalCardRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct CardRow {
    arrived_at: OffsetDateTime,
    told_at: Option<OffsetDateTime>,
    reviewed_at: Option<OffsetDateTime>,
    changes: Json<BTreeMap<String, String>>,
    is_document_repeated: bool,
    same_id: Option<Uuid>,
    same_name: Option<String>,
    has_same_contact: bool,
    missing_files: Vec<String>,
    documents_erased_on: Option<Date>,
    files_may_name_others: bool,
}

impl TryFrom<CardRow> for ArrivalCard {
    type Error = UseCaseError;

    fn try_from(row: CardRow) -> Result<Self, UseCaseError> {
        let mut changes = Vec::new();
        for (block, day) in &row.changes.0 {
            let block = stored("arrivals.changes", DataBlock::parse(block))?;
            // It did not arrive, so there is no value of the broker to look at.
            if block == DataBlock::Document && row.is_document_repeated {
                continue;
            }
            let day = Date::parse(day, format_description!("[year]-[month]-[day]"))
                .map_err(|_| UseCaseError::Internal("arrivals.changes has a wrong day".into()))?;
            changes.push((block, day));
        }
        Ok(Self {
            arrived_at: row.arrived_at,
            told_at: row.told_at,
            reviewed_at: row.reviewed_at,
            changes,
            same_document: row.same_id.zip(row.same_name),
            has_same_contact: row.has_same_contact,
            missing_files: row.missing_files,
            documents_waited_until: row.documents_erased_on.map(|day| day - Duration::days(1)),
            files_may_name_others: row.files_may_name_others,
        })
    }
}

#[async_trait]
impl ArrivalCardRepository for PostgresArrivalCardRepository {
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<ArrivalCard>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let sees = sees_contact("c", 3);
        let has_arrived: Option<bool> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT FROM customers.arrivals a WHERE a.workspace_id = c.workspace_id \
             AND a.contact_id = c.id) FROM customers.contacts c \
             WHERE c.workspace_id = $1 AND c.id = $2 AND c.deleted_at IS NULL AND {sees}"
        )))
        .bind(scope.workspace_id())
        .bind(id)
        .bind(scope.only_member())
        .fetch_optional(&mut *conn)
        .await?;
        if !has_arrived.ok_or(UseCaseError::NotFound("contact"))? {
            return Ok(None);
        }
        let row: Option<CardRow> = sqlx::query_as(
            "SELECT a.arrived_at, a.told_at, a.reviewed_at, a.changes, \
             a.repeated_document_of IS NOT NULL AS is_document_repeated, \
             same.id AS same_id, same.name AS same_name, \
             EXISTS (SELECT FROM customers.contacts o WHERE o.workspace_id = c.workspace_id AND o.id <> c.id \
             AND o.deleted_at IS NULL AND o.transferred_at IS NULL \
             AND (o.whatsapp = c.whatsapp OR lower(o.email) = lower(c.email))) AS has_same_contact, \
             a.missing_files, a.documents_erased_on, a.files_may_name_others \
             FROM customers.arrivals a \
             JOIN customers.contacts c ON c.workspace_id = a.workspace_id AND c.id = a.contact_id \
             LEFT JOIN customers.contacts same ON same.workspace_id = a.workspace_id \
             AND same.id = a.repeated_document_of AND same.deleted_at IS NULL AND same.transferred_at IS NULL \
             WHERE a.workspace_id = $1 AND a.contact_id = $2",
        )
        .bind(scope.workspace_id())
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
        row.map(ArrivalCard::try_from).transpose()
    }

    async fn mark(
        &self,
        scope: Scope,
        id: Uuid,
        step: ArrivalStep,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let column = match step {
            ArrivalStep::Told => "told_at",
            ArrivalStep::Reviewed => "reviewed_at",
        };
        let sees = sees_contact("c", 3);
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let is_marked: Option<bool> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT a.{column} IS NOT NULL FROM customers.arrivals a \
             JOIN customers.contacts c ON c.workspace_id = a.workspace_id AND c.id = a.contact_id \
             WHERE a.workspace_id = $1 AND a.contact_id = $2 AND c.deleted_at IS NULL AND {sees} FOR UPDATE OF a"
        )))
        .bind(scope.workspace_id())
        .bind(id)
        .bind(scope.only_member())
        .fetch_optional(&mut *tx)
        .await?;
        if is_marked.ok_or(UseCaseError::NotFound("contact"))? {
            return Ok(());
        }
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE customers.arrivals SET {column} = now() WHERE workspace_id = $1 AND contact_id = $2"
        )))
        .bind(scope.workspace_id())
        .bind(id)
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::PageRequest;

    use super::*;
    use crate::application::audit::arrival_marked;
    use crate::application::repositories::traits::{ContactFilter, ContactRepository};
    use crate::infra::database::PostgresContactRepository;
    use crate::test_support::{actor, encryption, insert_contact, no_properties};

    #[sqlx::test(migrations = "./migrations")]
    async fn it_stays_pending_until_told_and_reviewed_and_only_in_its_account(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let arrived = insert_contact(&pool, ana, "Quem Chegou").await;
        let same = insert_contact(&pool, ana, "Quem Já Estava").await;
        sqlx::query(
            "INSERT INTO customers.arrivals (workspace_id, contact_id, package_id, arrived_at, repeated_document_of, \
             changes, missing_files, files_may_name_others, documents_erased_on) VALUES ($1, $2, gen_random_uuid(), \
             now(), $3, '{\"address\": \"2026-12-01\", \"document\": \"2026-12-02\"}', '{sumiu.pdf}', true, '2027-01-19')",
        )
        .bind(ana)
        .bind(arrived.id())
        .bind(same.id())
        .execute(&pool)
        .await
        .unwrap();
        let cards = PostgresArrivalCardRepository::new(pool.clone());
        let [of_ana, of_bia] = [ana, bia].map(|id| actor(id, &["customer:write"]));

        let card = cards.find((&of_ana).into(), arrived.id()).await;
        let card = card.unwrap().unwrap();
        let day = time::macros::date!(2026 - 12 - 01);
        assert_eq!(card.changes, [(DataBlock::Address, day)]);
        assert_eq!(
            card.same_document,
            Some((same.id(), "Quem Já Estava".into()))
        );
        assert_eq!(card.missing_files, ["sumiu.pdf"]);
        let waited_until = time::macros::date!(2027 - 01 - 18);
        assert_eq!(card.documents_waited_until, Some(waited_until));
        let never = cards.find((&of_ana).into(), same.id()).await;
        assert_eq!(never.unwrap(), None);
        let foreign = cards.find((&of_bia).into(), arrived.id()).await;
        assert_eq!(foreign.unwrap_err().status(), 404);

        let contacts = PostgresContactRepository::new(pool.clone(), encryption(), no_properties());
        let pending = async |who: &shared_kernel::Actor| {
            let filter = ContactFilter {
                has_pending_arrival: true,
                ..Default::default()
            };
            let page = PageRequest::default();
            let (found, total) = contacts.list(who.into(), &filter, page).await.unwrap();
            assert_eq!(found.len() as u64, total);
            total
        };
        assert_eq!((pending(&of_ana).await, pending(&of_bia).await), (1, 0));
        let mark = async |who: &shared_kernel::Actor, id: Uuid, step: ArrivalStep| {
            let audit = arrival_marked(who, id, step).unwrap();
            cards.mark(who.into(), id, step, audit).await
        };
        for (who, id) in [(&of_bia, arrived.id()), (&of_ana, same.id())] {
            let refused = mark(who, id, ArrivalStep::Told).await.unwrap_err();
            assert_eq!(refused.status(), 404);
        }
        mark(&of_ana, arrived.id(), ArrivalStep::Told)
            .await
            .unwrap();
        let first = cards.find((&of_ana).into(), arrived.id()).await.unwrap();
        mark(&of_ana, arrived.id(), ArrivalStep::Told)
            .await
            .unwrap();
        let again = cards.find((&of_ana).into(), arrived.id()).await.unwrap();
        assert_eq!(first, again);
        assert!(first.unwrap().told_at.is_some());
        assert_eq!(pending(&of_ana).await, 1);
        mark(&of_ana, arrived.id(), ArrivalStep::Reviewed)
            .await
            .unwrap();
        assert_eq!(pending(&of_ana).await, 0);
        let audits: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM kernel.outbox WHERE payload::text LIKE '%\"arrival_%'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(audits, 2);
    }
}
