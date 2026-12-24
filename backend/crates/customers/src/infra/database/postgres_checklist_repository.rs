use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::deals;
use super::membership;
use super::scope::sees_deal;
use crate::application::repositories::traits::ChecklistRepository;
use crate::application::scope::Scope;
use crate::enterprise::entities::{ChecklistItem, MAX_CHECKLIST_ITEMS, checklist_limit_reached};

pub struct PostgresChecklistRepository {
    pool: PgPool,
}

impl PostgresChecklistRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ItemRow {
    id: Uuid,
    workspace_id: Uuid,
    deal_id: Uuid,
    version: i64,
    text: String,
    done: bool,
}

impl From<ItemRow> for ChecklistItem {
    fn from(row: ItemRow) -> Self {
        ChecklistItem::restore(
            row.id,
            row.workspace_id,
            row.deal_id,
            row.version,
            row.text,
            row.done,
        )
    }
}

async fn lock_deal(
    conn: &mut PgConnection,
    scope: Scope,
    deal_id: Uuid,
) -> Result<(), UseCaseError> {
    let sees = sees_deal("d", 3);
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT 1 FROM customers.deals d WHERE d.workspace_id = $1 AND d.id = $2 \
         AND d.deleted_at IS NULL AND {sees} FOR NO KEY UPDATE"
    )))
    .bind(scope.workspace_id())
    .bind(deal_id)
    .bind(scope.only_user())
    .fetch_optional(conn)
    .await?
    .map(|_| ())
    .ok_or(UseCaseError::NotFound("deal"))
}

async fn ids(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    deal_id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM customers.deal_checklist_items \
         WHERE workspace_id = $1 AND deal_id = $2 AND deleted_at IS NULL ORDER BY position, id",
    )
    .bind(workspace_id)
    .bind(deal_id)
    .fetch_all(conn)
    .await?)
}

async fn arrange(
    conn: &mut PgConnection,
    item: &ChecklistItem,
    mut ids: Vec<Uuid>,
    index: usize,
) -> Result<(), UseCaseError> {
    ids.retain(|id| *id != item.id());
    ids.insert(index.min(ids.len()), item.id());
    sqlx::query(
        "UPDATE customers.deal_checklist_items i SET position = o.position \
         FROM unnest($3::uuid[]) WITH ORDINALITY AS o (id, position) \
         WHERE i.workspace_id = $1 AND i.deal_id = $2 AND i.id = o.id AND i.position <> o.position",
    )
    .bind(item.workspace_id())
    .bind(item.deal_id())
    .bind(ids)
    .execute(conn)
    .await?;
    Ok(())
}

#[async_trait]
impl ChecklistRepository for PostgresChecklistRepository {
    async fn list(
        &self,
        scope: Scope,
        deal_id: Uuid,
    ) -> Result<Option<Vec<ChecklistItem>>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut conn = self.pool.acquire().await?;
        let sees = sees_deal("d", 3);
        let exists: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT 1 FROM customers.deals d \
             WHERE d.workspace_id = $1 AND d.id = $2 AND d.deleted_at IS NULL AND {sees})"
        )))
        .bind(workspace_id)
        .bind(deal_id)
        .bind(scope.only_user())
        .fetch_one(&mut *conn)
        .await?;
        if !exists {
            return Ok(None);
        }
        let rows: Vec<ItemRow> = sqlx::query_as(
            "SELECT id, workspace_id, deal_id, version, text, done FROM customers.deal_checklist_items \
             WHERE workspace_id = $1 AND deal_id = $2 AND deleted_at IS NULL ORDER BY position, id",
        )
        .bind(workspace_id)
        .bind(deal_id)
        .fetch_all(&mut *conn)
        .await?;
        Ok(Some(rows.into_iter().map(Into::into).collect()))
    }

    async fn register(
        &self,
        scope: Scope,
        item: &ChecklistItem,
        index: Option<usize>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        lock_deal(&mut tx, scope, item.deal_id()).await?;
        deals::refuse_erased(&mut tx, item.workspace_id(), item.deal_id()).await?;
        let ids = ids(&mut tx, item.workspace_id(), item.deal_id()).await?;
        if ids.len() >= MAX_CHECKLIST_ITEMS {
            return Err(checklist_limit_reached());
        }
        sqlx::query(
            "INSERT INTO customers.deal_checklist_items \
             (id, workspace_id, deal_id, version, text, done, position, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, 0, now(), now())",
        )
        .bind(item.id())
        .bind(item.workspace_id())
        .bind(item.deal_id())
        .bind(item.version())
        .bind(item.text())
        .bind(item.done())
        .execute(&mut *tx)
        .await?;
        let index = index.unwrap_or(ids.len());
        arrange(&mut tx, item, ids, index).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn update(
        &self,
        scope: Scope,
        before: &ChecklistItem,
        after: &ChecklistItem,
        index: Option<usize>,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        lock_deal(&mut tx, scope, before.deal_id()).await?;
        let updated = sqlx::query(
            "UPDATE customers.deal_checklist_items SET version = $5, text = $6, done = $7, updated_at = now() \
             WHERE workspace_id = $1 AND deal_id = $2 AND id = $3 AND version = $4 AND deleted_at IS NULL",
        )
        .bind(before.workspace_id())
        .bind(before.deal_id())
        .bind(before.id())
        .bind(before.version())
        .bind(after.version())
        .bind(after.text())
        .bind(after.done())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("checklist item".into()));
        }
        if let Some(index) = index {
            let ids = ids(&mut tx, before.workspace_id(), before.deal_id()).await?;
            arrange(&mut tx, before, ids, index).await?;
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        scope: Scope,
        item: &ChecklistItem,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        lock_deal(&mut tx, scope, item.deal_id()).await?;
        let removed = sqlx::query(
            "UPDATE customers.deal_checklist_items SET deleted_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND deal_id = $2 AND id = $3 AND deleted_at IS NULL",
        )
        .bind(item.workspace_id())
        .bind(item.deal_id())
        .bind(item.id())
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("checklist item"));
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::AuditAction;

    use super::*;
    use crate::application::audit::checklist_item_event;
    use crate::enterprise::entities::Deal;
    use crate::test_support::{actor, insert_contact, insert_deal};

    async fn scenario(pool: &PgPool) -> (Arc<PostgresChecklistRepository>, Deal) {
        shared_kernel::migrate(pool).await.unwrap();
        let contact = insert_contact(pool, Uuid::now_v7(), "Ana Inventada").await;
        let deal = insert_deal(pool, &[&contact]).await;
        let repository = PostgresChecklistRepository::new(pool.clone());
        (Arc::new(repository), deal)
    }

    fn item(deal: &Deal, text: &str) -> ChecklistItem {
        ChecklistItem::new(deal.workspace_id(), deal.id(), text.into(), false)
            .ok()
            .unwrap()
    }

    fn audit(item: &ChecklistItem) -> OutboxEvent {
        let writer = actor(item.workspace_id(), &[]);
        checklist_item_event(&writer, AuditAction::Updated, None, item, false).unwrap()
    }

    async fn texts(repository: &PostgresChecklistRepository, deal: &Deal) -> Vec<String> {
        let items = repository
            .list(Scope::everything_in(deal.workspace_id()), deal.id())
            .await;
        items
            .unwrap()
            .unwrap()
            .iter()
            .map(|item| item.text().to_string())
            .collect()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn items_keep_their_order_when_they_enter_move_and_leave(pool: PgPool) {
        let (repository, deal) = scenario(&pool).await;
        let [a, b, c] = ["A", "B", "C"].map(|text| item(&deal, text));
        for (item, index) in [(&b, None), (&c, Some(9)), (&a, Some(0))] {
            repository
                .register(
                    Scope::everything_in(item.workspace_id()),
                    item,
                    index,
                    audit(item),
                )
                .await
                .unwrap();
        }
        assert_eq!(texts(&repository, &deal).await, ["A", "B", "C"]);

        repository
            .update(
                Scope::everything_in(a.workspace_id()),
                &a,
                &a,
                Some(1),
                audit(&a),
            )
            .await
            .unwrap();
        assert_eq!(texts(&repository, &deal).await, ["B", "A", "C"]);
        repository
            .update(
                Scope::everything_in(c.workspace_id()),
                &c,
                &c,
                Some(0),
                audit(&c),
            )
            .await
            .unwrap();
        assert_eq!(texts(&repository, &deal).await, ["C", "B", "A"]);
        repository
            .remove(Scope::everything_in(b.workspace_id()), &b, audit(&b))
            .await
            .unwrap();
        let undone = item(&deal, "B de novo");
        repository
            .register(
                Scope::everything_in(undone.workspace_id()),
                &undone,
                Some(1),
                audit(&undone),
            )
            .await
            .unwrap();
        assert_eq!(texts(&repository, &deal).await, ["C", "B de novo", "A"]);
        let again = repository
            .remove(Scope::everything_in(b.workspace_id()), &b, audit(&b))
            .await;
        assert!(matches!(
            again,
            Err(UseCaseError::NotFound("checklist item"))
        ));
        let events: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(events, 7);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_deal_never_passes_50_items_even_at_the_same_time(pool: PgPool) {
        let (repository, deal) = scenario(&pool).await;
        for number in 0..MAX_CHECKLIST_ITEMS - 2 {
            let item = item(&deal, &number.to_string());
            repository
                .register(
                    Scope::everything_in(item.workspace_id()),
                    &item,
                    None,
                    audit(&item),
                )
                .await
                .unwrap();
        }
        let requests: Vec<_> = (0..8)
            .map(|_| {
                let (repository, item) = (repository.clone(), item(&deal, "Novo"));
                tokio::spawn(async move {
                    repository
                        .register(
                            Scope::everything_in(item.workspace_id()),
                            &item,
                            Some(0),
                            audit(&item),
                        )
                        .await
                })
            })
            .collect();
        let mut stored = 0;
        for request in requests {
            match request.await.unwrap() {
                Ok(()) => stored += 1,
                Err(error) => {
                    assert_eq!(error.status().as_u16(), 422);
                    assert_eq!(error.body().error.field.as_deref(), Some("text"));
                }
            }
        }
        assert_eq!(stored, 2);
        let positions: Vec<i32> = sqlx::query_scalar(
            "SELECT position FROM customers.deal_checklist_items ORDER BY position",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(positions, (1..=50).collect::<Vec<_>>());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_stale_version_a_removed_deal_and_another_workspace_write_nothing(pool: PgPool) {
        let (repository, deal) = scenario(&pool).await;
        let saved = item(&deal, "Matrícula");
        repository
            .register(
                Scope::everything_in(saved.workspace_id()),
                &saved,
                None,
                audit(&saved),
            )
            .await
            .unwrap();
        let ticked = saved.updated(None, Some(true)).ok().unwrap();
        repository
            .update(
                Scope::everything_in(saved.workspace_id()),
                &saved,
                &ticked,
                None,
                audit(&ticked),
            )
            .await
            .unwrap();
        let stale = saved.updated(Some("Outro".into()), None).ok().unwrap();
        let refused = repository
            .update(
                Scope::everything_in(saved.workspace_id()),
                &saved,
                &stale,
                None,
                audit(&stale),
            )
            .await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));

        let bia = Uuid::now_v7();
        let elsewhere = insert_deal(&pool, &[&insert_contact(&pool, bia, "Bia").await]).await;
        assert!(
            repository
                .list(Scope::everything_in(bia), deal.id())
                .await
                .unwrap()
                .is_none()
        );
        for deal_id in [deal.id(), elsewhere.id()] {
            let foreign =
                ChecklistItem::restore(saved.id(), bia, deal_id, 2, "Matrícula".into(), true);
            let changed = foreign.updated(None, Some(false)).ok().unwrap();
            let update = repository
                .update(
                    Scope::everything_in(foreign.workspace_id()),
                    &foreign,
                    &changed,
                    Some(0),
                    audit(&changed),
                )
                .await;
            assert!(matches!(
                update,
                Err(UseCaseError::NotFound("deal") | UseCaseError::Conflict(_))
            ));
            let removed = repository
                .remove(
                    Scope::everything_in(foreign.workspace_id()),
                    &foreign,
                    audit(&foreign),
                )
                .await;
            assert!(matches!(removed, Err(UseCaseError::NotFound(_))));
        }
        let intruder = ChecklistItem::new(bia, deal.id(), "Item".into(), false)
            .ok()
            .unwrap();
        let entered = repository
            .register(
                Scope::everything_in(intruder.workspace_id()),
                &intruder,
                None,
                audit(&intruder),
            )
            .await;
        assert!(matches!(entered, Err(UseCaseError::NotFound("deal"))));
        let kept = repository
            .list(Scope::everything_in(deal.workspace_id()), deal.id())
            .await;
        assert!(kept.unwrap().unwrap() == [ticked.clone()]);

        sqlx::query("UPDATE customers.deals SET deleted_at = now() WHERE id = $1")
            .bind(deal.id())
            .execute(&pool)
            .await
            .unwrap();
        let gone = repository
            .list(Scope::everything_in(deal.workspace_id()), deal.id())
            .await;
        assert!(gone.unwrap().is_none());
        let refused = repository
            .remove(
                Scope::everything_in(ticked.workspace_id()),
                &ticked,
                audit(&ticked),
            )
            .await;
        assert!(matches!(refused, Err(UseCaseError::NotFound("deal"))));
    }
}
