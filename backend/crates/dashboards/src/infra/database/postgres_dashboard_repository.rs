use async_trait::async_trait;
use serde_json::Value;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::DashboardRepository;
use crate::enterprise::entities::{Dashboard, Owner};
use crate::infra::card::{DashboardCardDto, stored};

#[derive(sqlx::FromRow)]
struct DashboardRow {
    id: Uuid,
    workspace_id: Uuid,
    member_id: Uuid,
    name: String,
    cards: Json<Vec<Value>>,
    version: i32,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl From<DashboardRow> for Dashboard {
    fn from(row: DashboardRow) -> Self {
        Self {
            id: row.id,
            owner: Owner {
                workspace_id: row.workspace_id,
                member_id: row.member_id,
            },
            name: row.name,
            cards: row.cards.0.into_iter().map(stored).collect(),
            version: row.version,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

fn cards_of(dashboard: &Dashboard) -> Json<Vec<DashboardCardDto>> {
    Json(dashboard.cards.iter().map(Into::into).collect())
}

/// Of these memberships in every account, also of one that ended, for the copy of a person's own data.
pub async fn dashboards_of(
    pool: &PgPool,
    member_ids: &[Uuid],
) -> Result<Vec<Dashboard>, UseCaseError> {
    let rows: Vec<DashboardRow> = sqlx::query_as(
        "SELECT * FROM dashboards.dashboards WHERE member_id = ANY($1) ORDER BY created_at, id",
    )
    .bind(member_ids)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

pub struct PostgresDashboardRepository {
    pool: PgPool,
}

impl PostgresDashboardRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DashboardRepository for PostgresDashboardRepository {
    async fn list(&self, owner: Owner) -> Result<Vec<Dashboard>, UseCaseError> {
        let rows: Vec<DashboardRow> = sqlx::query_as(
            "SELECT * FROM dashboards.dashboards WHERE workspace_id = $1 AND member_id = $2 \
             ORDER BY created_at, id",
        )
        .bind(owner.workspace_id)
        .bind(owner.member_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn find(&self, owner: Owner, id: Uuid) -> Result<Option<Dashboard>, UseCaseError> {
        let row: Option<DashboardRow> = sqlx::query_as(
            "SELECT * FROM dashboards.dashboards \
             WHERE workspace_id = $1 AND member_id = $2 AND id = $3",
        )
        .bind(owner.workspace_id)
        .bind(owner.member_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(Into::into))
    }

    async fn insert(&self, dashboard: &Dashboard, limit: usize) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        // Two at once would both count the same ones.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('dashboards.dashboards:' || $1::text, 0))",
        )
        .bind(dashboard.owner.member_id)
        .execute(&mut *tx)
        .await?;
        let inserted = sqlx::query(
            "INSERT INTO dashboards.dashboards \
             (id, workspace_id, member_id, name, cards, version, created_at, updated_at) \
             SELECT $1, $2, $3, $4, $5, $6, $7, $8 WHERE (SELECT count(*) FROM dashboards.dashboards \
             WHERE workspace_id = $2 AND member_id = $3) < $9",
        )
        .bind(dashboard.id)
        .bind(dashboard.owner.workspace_id)
        .bind(dashboard.owner.member_id)
        .bind(&dashboard.name)
        .bind(cards_of(dashboard))
        .bind(dashboard.version)
        .bind(dashboard.created_at)
        .bind(dashboard.updated_at)
        .bind(i64::try_from(limit).unwrap_or(i64::MAX))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(inserted.rows_affected() == 1)
    }

    async fn update(&self, dashboard: &Dashboard) -> Result<bool, UseCaseError> {
        let updated = sqlx::query(
            "UPDATE dashboards.dashboards SET name = $4, cards = $5, version = $6, updated_at = $7 \
             WHERE workspace_id = $1 AND member_id = $2 AND id = $3 AND version = $6 - 1",
        )
        .bind(dashboard.owner.workspace_id)
        .bind(dashboard.owner.member_id)
        .bind(dashboard.id)
        .bind(&dashboard.name)
        .bind(cards_of(dashboard))
        .bind(dashboard.version)
        .bind(dashboard.updated_at)
        .execute(&self.pool)
        .await?;
        Ok(updated.rows_affected() == 1)
    }

    async fn delete(&self, owner: Owner, id: Uuid) -> Result<bool, UseCaseError> {
        let deleted = sqlx::query(
            "DELETE FROM dashboards.dashboards \
             WHERE workspace_id = $1 AND member_id = $2 AND id = $3",
        )
        .bind(owner.workspace_id)
        .bind(owner.member_id)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(deleted.rows_affected() == 1)
    }

    async fn members(&self) -> Result<Vec<Uuid>, UseCaseError> {
        let members = sqlx::query_scalar("SELECT DISTINCT member_id FROM dashboards.dashboards");
        Ok(members.fetch_all(&self.pool).await?)
    }

    async fn delete_of(&self, member_ids: &[Uuid]) -> Result<u64, UseCaseError> {
        let deleted = sqlx::query("DELETE FROM dashboards.dashboards WHERE member_id = ANY($1)")
            .bind(member_ids)
            .execute(&self.pool)
            .await?;
        Ok(deleted.rows_affected())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::enterprise::entities::StoredCard;

    fn owner() -> Owner {
        Owner {
            workspace_id: Uuid::now_v7(),
            member_id: Uuid::now_v7(),
        }
    }

    fn dashboard(owner: Owner) -> Dashboard {
        Dashboard::new(owner, "Meu", Vec::new(), clock::now()).unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn each_dashboard_is_only_of_one_person_in_one_account(pool: PgPool) {
        crate::migrate(&pool).await.unwrap();
        let repository = PostgresDashboardRepository::new(pool);
        let ana = owner();
        // The same account and another person, and the same membership with another account.
        let others = [
            Owner {
                member_id: Uuid::now_v7(),
                ..ana
            },
            Owner {
                workspace_id: Uuid::now_v7(),
                ..ana
            },
        ];
        let made = dashboard(ana);
        assert!(repository.insert(&made, 10).await.unwrap());
        assert_eq!(
            repository.list(ana).await.unwrap(),
            std::slice::from_ref(&made)
        );
        for other in others {
            assert_eq!(repository.list(other).await.unwrap(), []);
            assert_eq!(repository.find(other, made.id).await.unwrap(), None);
            assert!(!repository.delete(other, made.id).await.unwrap());
            let stolen = Dashboard {
                owner: other,
                version: 2,
                ..made.clone()
            };
            assert!(!repository.update(&stolen).await.unwrap());
        }
        assert_eq!(repository.find(ana, made.id).await.unwrap(), Some(made));
    }

    #[sqlx::test(migrations = false)]
    async fn an_update_of_an_old_version_and_one_above_the_limit_store_nothing(pool: PgPool) {
        crate::migrate(&pool).await.unwrap();
        let repository = PostgresDashboardRepository::new(pool.clone());
        let ana = owner();
        let first = dashboard(ana);
        let [second, third] = [dashboard(ana), dashboard(ana)];
        assert!(repository.insert(&first, 2).await.unwrap());
        let at_once = tokio::join!(repository.insert(&second, 2), repository.insert(&third, 2));
        assert_ne!(at_once.0.unwrap(), at_once.1.unwrap());
        assert!(repository.insert(&dashboard(owner()), 2).await.unwrap());

        let mut changed = first.clone();
        changed.change("Outro", Vec::new(), clock::now()).unwrap();
        assert!(repository.update(&changed).await.unwrap());
        assert!(!repository.update(&changed).await.unwrap());
        assert_eq!(repository.find(ana, first.id).await.unwrap(), Some(changed));

        assert_eq!(repository.members().await.unwrap().len(), 2);
        assert_eq!(repository.delete_of(&[]).await.unwrap(), 0);
        assert_eq!(repository.delete_of(&[ana.member_id]).await.unwrap(), 2);
        assert_eq!(repository.members().await.unwrap().len(), 1);
    }

    #[sqlx::test(migrations = false)]
    async fn a_card_that_this_version_does_not_read_does_not_close_the_dashboard(pool: PgPool) {
        crate::migrate(&pool).await.unwrap();
        let repository = PostgresDashboardRepository::new(pool.clone());
        let made = dashboard(owner());
        repository.insert(&made, 10).await.unwrap();
        sqlx::query(
            "UPDATE dashboards.dashboards SET cards = '[{\"id\": \"a\", \"kind\": \"note\"}, \
             {\"id\": \"b\", \"kind\": \"formula\", \"width\": 3, \"height\": 3, \"text\": \"=1\"}]'",
        )
        .execute(&pool)
        .await
        .unwrap();
        let read = repository.find(made.owner, made.id).await.unwrap().unwrap();
        assert!(matches!(
            read.cards[..],
            [StoredCard::Unknown { .. }, StoredCard::Known(_)]
        ));
    }
}
