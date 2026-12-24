use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::membership;
use super::scope::{sees_contact, sees_deal};
use super::stored;
use crate::application::repositories::traits::{
    AssignmentAudit, LabelRepository, LabelTarget, LabelUsage,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    Label, MAX_LABELS, label_limit_reached, label_name_taken, unknown_label,
};
use crate::enterprise::value_objects::LabelColor;

const NAME_UNIQUE: &str = "labels_name_unique";

pub struct PostgresLabelRepository {
    pool: PgPool,
}

impl PostgresLabelRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct LabelRow {
    id: Uuid,
    workspace_id: Uuid,
    name: String,
    color: String,
}

impl TryFrom<LabelRow> for Label {
    type Error = UseCaseError;

    fn try_from(row: LabelRow) -> Result<Self, Self::Error> {
        let color = stored("labels.color", LabelColor::parse(&row.color))?;
        Ok(Label::restore(row.id, row.workspace_id, row.name, color))
    }
}

#[derive(sqlx::FromRow)]
struct LabelUsageRow {
    #[sqlx(flatten)]
    label: LabelRow,
    contacts: i64,
    deals: i64,
}

fn name_taken(error: sqlx::Error) -> UseCaseError {
    match &error {
        sqlx::Error::Database(database) if database.constraint() == Some(NAME_UNIQUE) => {
            label_name_taken()
        }
        _ => error.into(),
    }
}

fn visible_target(scope: Scope, target: LabelTarget) -> (&'static str, String, Option<Uuid>, Uuid) {
    match target {
        LabelTarget::Contact(id) => ("contacts", sees_contact("e", 3), scope.only_member(), id),
        LabelTarget::Deal(id) => ("deals", sees_deal("e", 3), scope.only_user(), id),
    }
}

async fn lock(
    conn: &mut PgConnection,
    scope: Scope,
    target: LabelTarget,
) -> Result<(), UseCaseError> {
    let (table, sees, viewer, id) = visible_target(scope, target);
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT 1 FROM customers.{table} e \
         WHERE e.workspace_id = $1 AND e.id = $2 AND e.deleted_at IS NULL AND {sees} FOR NO KEY UPDATE"
    )))
        .bind(scope.workspace_id())
        .bind(id)
        .bind(viewer)
        .fetch_optional(conn)
        .await?
        .map(|_| ())
        .ok_or_else(|| target.not_found())
}

async fn change(
    conn: &mut PgConnection,
    sql: &'static str,
    workspace_id: Uuid,
    id: Uuid,
    labels: &[Uuid],
) -> Result<Vec<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(sql)
        .bind(workspace_id)
        .bind(id)
        .bind(labels)
        .fetch_all(conn)
        .await?)
}

#[async_trait]
impl LabelRepository for PostgresLabelRepository {
    async fn list(&self, scope: Scope) -> Result<Vec<LabelUsage>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let (contact, deal) = (sees_contact("c", 2), sees_deal("d", 3));
        sqlx::query_as::<_, LabelUsageRow>(sqlx::AssertSqlSafe(format!(
            "SELECT l.id, l.workspace_id, l.name, l.color, \
             (SELECT count(*) FROM customers.contact_labels cl \
              JOIN customers.contacts c ON c.workspace_id = cl.workspace_id AND c.id = cl.contact_id \
              WHERE cl.workspace_id = l.workspace_id AND cl.label_id = l.id AND c.deleted_at IS NULL \
              AND {contact}) AS contacts, \
             (SELECT count(*) FROM customers.deal_labels dl \
              JOIN customers.deals d ON d.workspace_id = dl.workspace_id AND d.id = dl.deal_id \
              WHERE dl.workspace_id = l.workspace_id AND dl.label_id = l.id AND d.deleted_at IS NULL \
              AND {deal}) AS deals \
             FROM customers.labels l WHERE l.workspace_id = $1 AND l.deleted_at IS NULL \
             ORDER BY l.name_key, l.id"
        )))
        .bind(workspace_id)
        .bind(scope.only_member())
        .bind(scope.only_user())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(|row| {
            Ok(LabelUsage {
                label: row.label.try_into()?,
                contacts: row.contacts.unsigned_abs(),
                deals: row.deals.unsigned_abs(),
            })
        })
        .collect()
    }

    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Label>, UseCaseError> {
        sqlx::query_as::<_, LabelRow>(
            "SELECT id, workspace_id, name, color FROM customers.labels \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn register(
        &self,
        scope: Scope,
        label: &Label,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('customers.labels:' || $1, 0))")
            .bind(label.workspace_id().to_string())
            .execute(&mut *tx)
            .await?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM customers.labels WHERE workspace_id = $1 AND deleted_at IS NULL",
        )
        .bind(label.workspace_id())
        .fetch_one(&mut *tx)
        .await?;
        if total >= MAX_LABELS as i64 {
            return Err(label_limit_reached());
        }
        sqlx::query(
            "INSERT INTO customers.labels (id, workspace_id, name, color, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, now(), now())",
        )
        .bind(label.id())
        .bind(label.workspace_id())
        .bind(label.name())
        .bind(label.color().as_str())
        .execute(&mut *tx)
        .await
        .map_err(name_taken)?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn update(
        &self,
        scope: Scope,
        before: &Label,
        after: &Label,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let updated = sqlx::query(
            "UPDATE customers.labels SET name = $5, color = $6, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND name = $3 AND color = $4 AND deleted_at IS NULL",
        )
        .bind(before.workspace_id())
        .bind(before.id())
        .bind(before.name())
        .bind(before.color().as_str())
        .bind(after.name())
        .bind(after.color().as_str())
        .execute(&mut *tx)
        .await
        .map_err(name_taken)?;
        if updated.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("label".into()));
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(&self, scope: Scope, id: Uuid, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let removed = sqlx::query(
            "UPDATE customers.labels SET deleted_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("label"));
        }
        for sql in [
            "DELETE FROM customers.contact_labels WHERE workspace_id = $1 AND label_id = $2",
            "DELETE FROM customers.deal_labels WHERE workspace_id = $1 AND label_id = $2",
        ] {
            sqlx::query(sql)
                .bind(workspace_id)
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_of(
        &self,
        scope: Scope,
        target: LabelTarget,
    ) -> Result<Option<Vec<Label>>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let (table, sees, viewer, id) = visible_target(scope, target);
        let labels = match target {
            LabelTarget::Contact(_) => {
                "SELECT l.id, l.workspace_id, l.name, l.color FROM customers.labels l \
                 JOIN customers.contact_labels cl ON cl.workspace_id = l.workspace_id AND cl.label_id = l.id \
                 WHERE cl.workspace_id = $1 AND cl.contact_id = $2 AND l.deleted_at IS NULL \
                 ORDER BY l.name_key, l.id"
            }
            LabelTarget::Deal(_) => {
                "SELECT l.id, l.workspace_id, l.name, l.color FROM customers.labels l \
                 JOIN customers.deal_labels dl ON dl.workspace_id = l.workspace_id AND dl.label_id = l.id \
                 WHERE dl.workspace_id = $1 AND dl.deal_id = $2 AND l.deleted_at IS NULL \
                 ORDER BY l.name_key, l.id"
            }
        };
        let mut conn = self.pool.acquire().await?;
        let exists: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT 1 FROM customers.{table} e \
             WHERE e.workspace_id = $1 AND e.id = $2 AND e.deleted_at IS NULL AND {sees})"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(viewer)
        .fetch_one(&mut *conn)
        .await?;
        if !exists {
            return Ok(None);
        }
        sqlx::query_as::<_, LabelRow>(labels)
            .bind(workspace_id)
            .bind(id)
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<_, _>>()
            .map(Some)
    }

    async fn assign(
        &self,
        scope: Scope,
        target: LabelTarget,
        add: &[Uuid],
        remove: &[Uuid],
        audit: AssignmentAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let (delete, insert, id) = match target {
            LabelTarget::Contact(id) => (
                "DELETE FROM customers.contact_labels \
                 WHERE workspace_id = $1 AND contact_id = $2 AND label_id = ANY ($3) RETURNING label_id",
                "INSERT INTO customers.contact_labels (workspace_id, contact_id, label_id) \
                 SELECT $1, $2, unnest($3::uuid[]) ON CONFLICT DO NOTHING RETURNING label_id",
                id,
            ),
            LabelTarget::Deal(id) => (
                "DELETE FROM customers.deal_labels \
                 WHERE workspace_id = $1 AND deal_id = $2 AND label_id = ANY ($3) RETURNING label_id",
                "INSERT INTO customers.deal_labels (workspace_id, deal_id, label_id) \
                 SELECT $1, $2, unnest($3::uuid[]) ON CONFLICT DO NOTHING RETURNING label_id",
                id,
            ),
        };
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        lock(&mut tx, scope, target).await?;
        let held: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM customers.labels \
             WHERE workspace_id = $1 AND id = ANY ($2) AND deleted_at IS NULL ORDER BY id FOR SHARE",
        )
        .bind(workspace_id)
        .bind(add)
        .fetch_all(&mut *tx)
        .await?;
        if !add.iter().all(|id| held.contains(id)) {
            return Err(unknown_label("add"));
        }
        let removed = change(&mut tx, delete, workspace_id, id, remove).await?;
        let added = change(&mut tx, insert, workspace_id, id, add).await?;
        if added.is_empty() && removed.is_empty() {
            return Ok(());
        }
        outbox::publish(&mut tx, &audit(&added, &removed)?).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use shared_kernel::AuditAction;

    use super::*;
    use crate::application::audit::{label_event, labels_assigned};
    use crate::test_support::{actor, insert_contact, insert_deal};

    async fn repository(pool: &PgPool) -> Arc<PostgresLabelRepository> {
        shared_kernel::migrate(pool).await.unwrap();
        Arc::new(PostgresLabelRepository::new(pool.clone()))
    }

    fn label(workspace_id: Uuid, name: &str) -> Label {
        Label::new(workspace_id, name.into(), LabelColor::Red)
            .ok()
            .unwrap()
    }

    fn audit(label: &Label, action: AuditAction) -> OutboxEvent {
        label_event(&actor(label.workspace_id(), &[]), action, None, label).unwrap()
    }

    async fn register(
        repository: &PostgresLabelRepository,
        label: &Label,
    ) -> Result<(), UseCaseError> {
        let audit = audit(label, AuditAction::Created);
        repository
            .register(Scope::everything_in(label.workspace_id()), label, audit)
            .await
    }

    async fn assign(
        repository: &PostgresLabelRepository,
        workspace_id: Uuid,
        target: LabelTarget,
        add: &[Uuid],
        remove: &[Uuid],
    ) -> Result<(), UseCaseError> {
        let writer = actor(workspace_id, &[]);
        repository
            .assign(
                Scope::everything_in(workspace_id),
                target,
                add,
                remove,
                &|added, removed| labels_assigned(&writer, target, added, removed),
            )
            .await
    }

    async fn count(pool: &PgPool, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
    }

    fn field(error: UseCaseError) -> Option<String> {
        assert_eq!(error.status().as_u16(), 422);
        error.body().error.field
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_name_is_unique_without_case_or_accents_until_its_label_is_removed(pool: PgPool) {
        let repository = repository(&pool).await;
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let saved = label(ana, "Lançamento");
        let other = label(ana, "Vip");
        register(&repository, &saved).await.unwrap();
        register(&repository, &other).await.unwrap();

        let twin = label(ana, "LANCAMENTO");
        let refused = register(&repository, &twin).await.unwrap_err();
        assert_eq!(field(refused).as_deref(), Some("name"));
        let renamed = other.updated(Some("lancamento".into()), None).ok().unwrap();
        let refused = repository
            .update(
                Scope::everything_in(other.workspace_id()),
                &other,
                &renamed,
                audit(&renamed, AuditAction::Updated),
            )
            .await
            .unwrap_err();
        assert_eq!(field(refused).as_deref(), Some("name"));
        register(&repository, &label(bia, "Lançamento"))
            .await
            .unwrap();
        assert_eq!(count(&pool, "SELECT count(*) FROM kernel.outbox").await, 3);

        repository
            .remove(
                Scope::everything_in(ana),
                saved.id(),
                audit(&saved, AuditAction::Deleted),
            )
            .await
            .unwrap();
        register(&repository, &twin).await.unwrap();
        let again = repository
            .remove(
                Scope::everything_in(ana),
                saved.id(),
                audit(&saved, AuditAction::Deleted),
            )
            .await;
        assert!(matches!(again, Err(UseCaseError::NotFound("label"))));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_workspace_never_passes_50_labels_even_at_the_same_time(pool: PgPool) {
        let repository = repository(&pool).await;
        let workspace_id = Uuid::now_v7();
        for number in 0..MAX_LABELS - 2 {
            register(&repository, &label(workspace_id, &format!("E{number}")))
                .await
                .unwrap();
        }
        let requests: Vec<_> = (0..8)
            .map(|number| {
                let repository = repository.clone();
                let label = label(workspace_id, &format!("Nova {number}"));
                tokio::spawn(async move { register(&repository, &label).await })
            })
            .collect();
        let mut stored = 0;
        for request in requests {
            match request.await.unwrap() {
                Ok(()) => stored += 1,
                Err(error) => assert_eq!(field(error).as_deref(), Some("name")),
            }
        }
        assert_eq!(stored, 2);
        assert_eq!(
            repository
                .list(Scope::everything_in(workspace_id))
                .await
                .unwrap()
                .len(),
            50
        );
        let elsewhere = label(Uuid::now_v7(), "Nova");
        register(&repository, &elsewhere).await.unwrap();
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_update_over_a_label_someone_else_changed_writes_nothing(pool: PgPool) {
        let repository = repository(&pool).await;
        let before = label(Uuid::now_v7(), "Vip");
        register(&repository, &before).await.unwrap();
        let first = before.updated(Some("Vip A".into()), None).ok().unwrap();
        let second = before.updated(None, Some(LabelColor::Pink)).ok().unwrap();

        repository
            .update(
                Scope::everything_in(before.workspace_id()),
                &before,
                &first,
                audit(&first, AuditAction::Updated),
            )
            .await
            .unwrap();
        let stale = repository
            .update(
                Scope::everything_in(before.workspace_id()),
                &before,
                &second,
                audit(&second, AuditAction::Updated),
            )
            .await;

        assert!(matches!(stale, Err(UseCaseError::Conflict(_))));
        let found = repository.find(before.workspace_id(), before.id()).await;
        assert!(found.unwrap().unwrap() == first);
        assert_eq!(count(&pool, "SELECT count(*) FROM kernel.outbox").await, 2);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn labels_are_counted_on_living_records_and_leave_all_of_them(pool: PgPool) {
        let repository = repository(&pool).await;
        let workspace_id = Uuid::now_v7();
        let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let gone = insert_contact(&pool, workspace_id, "Caio Inventado").await;
        let deal = insert_deal(&pool, &[&ana]).await;
        let (vip, resale) = (label(workspace_id, "Vip"), label(workspace_id, "Revenda"));
        register(&repository, &vip).await.unwrap();
        register(&repository, &resale).await.unwrap();
        for target in [
            LabelTarget::Contact(ana.id()),
            LabelTarget::Contact(gone.id()),
            LabelTarget::Deal(deal.id()),
        ] {
            assign(
                &repository,
                workspace_id,
                target,
                &[vip.id(), resale.id()],
                &[],
            )
            .await
            .unwrap();
        }
        sqlx::query("UPDATE customers.contacts SET deleted_at = now() WHERE id = $1")
            .bind(gone.id())
            .execute(&pool)
            .await
            .unwrap();

        let usage = async || -> Vec<(String, u64, u64)> {
            let labels = repository
                .list(Scope::everything_in(workspace_id))
                .await
                .unwrap();
            labels
                .iter()
                .map(|usage| (usage.label.name().to_string(), usage.contacts, usage.deals))
                .collect()
        };
        assert_eq!(
            usage().await,
            [("Revenda".into(), 1, 1), ("Vip".into(), 1, 1)]
        );
        assign(
            &repository,
            workspace_id,
            LabelTarget::Deal(deal.id()),
            &[],
            &[resale.id()],
        )
        .await
        .unwrap();
        assert_eq!(usage().await[0], ("Revenda".into(), 1, 0));

        repository
            .remove(
                Scope::everything_in(workspace_id),
                vip.id(),
                audit(&vip, AuditAction::Deleted),
            )
            .await
            .unwrap();
        assert_eq!(usage().await, [("Revenda".into(), 1, 0)]);
        for target in [LabelTarget::Contact(ana.id()), LabelTarget::Deal(deal.id())] {
            let left = repository
                .list_of(Scope::everything_in(workspace_id), target)
                .await
                .unwrap();
            assert!(left.unwrap().iter().all(|label| label.id() == resale.id()));
        }
        let links = count(
            &pool,
            "SELECT (SELECT count(*) FROM customers.contact_labels) + (SELECT count(*) FROM customers.deal_labels)",
        )
        .await;
        assert_eq!(links, 2);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn another_workspace_neither_reaches_nor_lends_a_label(pool: PgPool) {
        let repository = repository(&pool).await;
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let contact = insert_contact(&pool, ana, "Ana Inventada").await;
        let deal = insert_deal(&pool, &[&contact]).await;
        let vip = label(ana, "Vip");
        let foreign = label(bia, "Vip");
        register(&repository, &vip).await.unwrap();
        register(&repository, &foreign).await.unwrap();

        assert!(repository.find(bia, vip.id()).await.unwrap().is_none());
        let moved = Label::restore(vip.id(), bia, "Vip".into(), LabelColor::Red);
        let renamed = moved.updated(Some("Outro".into()), None).ok().unwrap();
        let update = repository
            .update(
                Scope::everything_in(moved.workspace_id()),
                &moved,
                &renamed,
                audit(&renamed, AuditAction::Updated),
            )
            .await;
        assert!(matches!(update, Err(UseCaseError::Conflict(_))));
        let removed = repository
            .remove(
                Scope::everything_in(bia),
                vip.id(),
                audit(&moved, AuditAction::Deleted),
            )
            .await;
        assert!(matches!(removed, Err(UseCaseError::NotFound("label"))));
        for target in [
            LabelTarget::Contact(contact.id()),
            LabelTarget::Deal(deal.id()),
        ] {
            assign(&repository, ana, target, &[vip.id()], &[])
                .await
                .unwrap();
            assert!(
                repository
                    .list_of(Scope::everything_in(bia), target)
                    .await
                    .unwrap()
                    .is_none()
            );
            let taken = assign(&repository, bia, target, &[], &[vip.id()]).await;
            assert_eq!(taken.unwrap_err().status().as_u16(), 404);
            let lent = assign(&repository, ana, target, &[foreign.id()], &[]).await;
            assert_eq!(field(lent.unwrap_err()).as_deref(), Some("add"));
            let kept = repository
                .list_of(Scope::everything_in(ana), target)
                .await
                .unwrap()
                .unwrap();
            assert!(kept == [vip.clone()]);
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_label_or_a_contact_being_removed_accepts_no_new_link(pool: PgPool) {
        let repository = repository(&pool).await;
        let workspace_id = Uuid::now_v7();
        let contact = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let vip = label(workspace_id, "Vip");
        register(&repository, &vip).await.unwrap();
        let target = LabelTarget::Contact(contact.id());

        for (sql, id, status) in [
            (
                "UPDATE customers.labels SET deleted_at = now() WHERE id = $1",
                vip.id(),
                422,
            ),
            (
                "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
                contact.id(),
                404,
            ),
        ] {
            let mut removal = pool.begin().await.unwrap();
            sqlx::query(sql)
                .bind(id)
                .execute(&mut *removal)
                .await
                .unwrap();
            let waiting = {
                let (repository, label_id) = (repository.clone(), vip.id());
                tokio::spawn(async move {
                    assign(&repository, workspace_id, target, &[label_id], &[]).await
                })
            };
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert!(!waiting.is_finished());
            removal.commit().await.unwrap();
            let refused = waiting.await.unwrap().unwrap_err();
            assert_eq!(refused.status().as_u16(), status);
        }
        let links = count(&pool, "SELECT count(*) FROM customers.contact_labels").await;
        assert_eq!(links, 0);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_same_change_at_the_same_time_is_audited_once(pool: PgPool) {
        let repository = repository(&pool).await;
        let workspace_id = Uuid::now_v7();
        let contact = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let target = LabelTarget::Contact(contact.id());
        let (one, two) = (label(workspace_id, "Um"), label(workspace_id, "Dois"));
        register(&repository, &one).await.unwrap();
        register(&repository, &two).await.unwrap();
        let (one, two) = (one.id(), two.id());

        for (add, remove) in [(vec![one], vec![]), (vec![], vec![one])] {
            let requests: Vec<_> = (0..8)
                .map(|_| {
                    let (repository, add, remove) =
                        (repository.clone(), add.clone(), remove.clone());
                    tokio::spawn(async move {
                        assign(&repository, workspace_id, target, &add, &remove).await
                    })
                })
                .collect();
            for request in requests {
                request.await.unwrap().unwrap();
            }
        }
        for add in [&[one][..], &[one, two]] {
            assign(&repository, workspace_id, target, add, &[])
                .await
                .unwrap();
        }

        let changes: Vec<serde_json::Value> = sqlx::query_scalar(
            "SELECT payload->'changes' FROM kernel.outbox WHERE payload->>'entity' = 'contact' ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            changes,
            [
                serde_json::json!({ "labels_added": [one] }),
                serde_json::json!({ "labels_removed": [one] }),
                serde_json::json!({ "labels_added": [one] }),
                serde_json::json!({ "labels_added": [two] }),
            ]
        );
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn opposite_changes_at_the_same_time_never_deadlock(pool: PgPool) {
        let repository = repository(&pool).await;
        let workspace_id = Uuid::now_v7();
        let contact = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let target = LabelTarget::Contact(contact.id());
        let (one, two) = (label(workspace_id, "Um"), label(workspace_id, "Dois"));
        register(&repository, &one).await.unwrap();
        register(&repository, &two).await.unwrap();

        let requests: Vec<_> = (0..40)
            .map(|turn| {
                let repository = repository.clone();
                let (add, remove) = if turn % 2 == 0 {
                    (one.id(), two.id())
                } else {
                    (two.id(), one.id())
                };
                tokio::spawn(async move {
                    assign(&repository, workspace_id, target, &[add], &[remove]).await
                })
            })
            .collect();
        for request in requests {
            request.await.unwrap().unwrap();
        }
        let left = repository
            .list_of(Scope::everything_in(workspace_id), target)
            .await
            .unwrap();
        assert_eq!(left.unwrap().len(), 1);
    }
}
