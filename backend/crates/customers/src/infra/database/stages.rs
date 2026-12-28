use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use uuid::Uuid;

use super::stored;
use crate::enterprise::entities::{Funnel, Stage};
use crate::enterprise::value_objects::{FunnelKind, SimpleStage, StageKind};

const NAME_UNIQUE: &str = "stages_name_unique";

#[derive(sqlx::FromRow)]
struct StageRow {
    id: Uuid,
    workspace_id: Uuid,
    funnel: String,
    kind: String,
    simple_stage: String,
    name: String,
    position: i32,
}

impl TryFrom<StageRow> for Stage {
    type Error = UseCaseError;

    fn try_from(row: StageRow) -> Result<Self, Self::Error> {
        let kind = stored("stages.kind", StageKind::parse(&row.kind))?;
        let simple = SimpleStage::parse(&row.simple_stage);
        Ok(Stage::restore(
            row.id,
            row.workspace_id,
            stored("stages.funnel", FunnelKind::parse(&row.funnel))?,
            kind,
            stored("stages.simple_stage", simple)?,
            row.name,
            row.position,
        ))
    }
}

/// The stages of sales and then the ones of rentals, which are created here only for who `may_rent`. For who may
/// not, they are read while a rental deal is left, so that nobody loses sight of it.
pub async fn list(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    may_rent: bool,
) -> Result<Vec<Stage>, UseCaseError> {
    let missing = |stages: &[Stage]| -> Vec<FunnelKind> {
        FunnelKind::ALL
            .iter()
            .copied()
            .filter(|kind| *kind == FunnelKind::Sale || may_rent)
            .filter(|kind| !stages.iter().any(|stage| stage.funnel() == *kind))
            .collect()
    };
    let mut stages = select(conn, workspace_id).await?;
    if !missing(&stages).is_empty() {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('customers.stages:' || $1, 0))")
            .bind(workspace_id.to_string())
            .execute(&mut *conn)
            .await?;
        stages = select(conn, workspace_id).await?;
        for kind in missing(&stages) {
            for stage in Stage::first_of(workspace_id, kind) {
                write(conn, &stage).await?;
            }
        }
        stages = select(conn, workspace_id).await?;
    }
    let is_rent = |stage: &Stage| stage.funnel() == FunnelKind::Rent;
    if !may_rent && stages.iter().any(is_rent) && !has_rental_deal(conn, workspace_id).await? {
        stages.retain(|stage| !is_rent(stage));
    }
    Ok(stages)
}

async fn has_rental_deal(
    conn: &mut PgConnection,
    workspace_id: Uuid,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM customers.stages s \
         JOIN customers.deals d ON d.workspace_id = s.workspace_id AND d.stage_id = s.id AND d.deleted_at IS NULL \
         WHERE s.workspace_id = $1 AND s.funnel = 'rent')",
    )
    .bind(workspace_id)
    .fetch_one(conn)
    .await?)
}

pub async fn save(
    conn: &mut PgConnection,
    before: &Funnel,
    after: &Funnel,
) -> Result<(), UseCaseError> {
    let workspace_id = before.workspace_id();
    sqlx::query(
        "SELECT 1 FROM customers.stages \
         WHERE workspace_id = $1 AND deleted_at IS NULL ORDER BY id FOR UPDATE",
    )
    .bind(workspace_id)
    .execute(&mut *conn)
    .await?;
    let stored = select(conn, workspace_id).await?;
    if Funnel::restore(workspace_id, before.kind(), stored) != *before {
        return Err(UseCaseError::Conflict("stage".into()));
    }
    for stage in before.stages() {
        if after.find(stage.id()).is_none() {
            remove(conn, stage).await?;
        }
    }
    for stage in after.stages() {
        if before.find(stage.id()) != Some(stage) {
            write(conn, stage).await?;
        }
    }
    Ok(())
}

async fn remove(conn: &mut PgConnection, stage: &Stage) -> Result<(), UseCaseError> {
    let deals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM customers.deals \
         WHERE workspace_id = $1 AND stage_id = $2 AND deleted_at IS NULL",
    )
    .bind(stage.workspace_id())
    .bind(stage.id())
    .fetch_one(&mut *conn)
    .await?;
    match deals {
        0 => {}
        1 => {
            return Err(UseCaseError::Refused(
                "Esta etapa tem 1 negócio. Mova-o para outra etapa antes de remover.".into(),
            ));
        }
        _ => {
            return Err(UseCaseError::Refused(format!(
                "Esta etapa tem {deals} negócios. Mova-os para outra etapa antes de remover."
            )));
        }
    }
    sqlx::query(
        "UPDATE customers.stages SET deleted_at = now(), updated_at = now() \
         WHERE workspace_id = $1 AND id = $2",
    )
    .bind(stage.workspace_id())
    .bind(stage.id())
    .execute(conn)
    .await?;
    Ok(())
}

async fn write(conn: &mut PgConnection, stage: &Stage) -> Result<(), UseCaseError> {
    let written = sqlx::query(
        "INSERT INTO customers.stages (id, workspace_id, kind, name, position, simple_stage, funnel, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, now(), now()) \
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, position = excluded.position, \
         simple_stage = excluded.simple_stage, \
         updated_at = excluded.updated_at WHERE customers.stages.workspace_id = excluded.workspace_id",
    )
    .bind(stage.id())
    .bind(stage.workspace_id())
    .bind(stage.kind().as_str())
    .bind(stage.name())
    .bind(stage.position())
    .bind(stage.simple().as_str())
    .bind(stage.funnel().as_str())
    .execute(conn)
    .await
    .map_err(name_taken)?;
    if written.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("stage".into()));
    }
    Ok(())
}

fn name_taken(error: sqlx::Error) -> UseCaseError {
    match &error {
        sqlx::Error::Database(database) if database.constraint() == Some(NAME_UNIQUE) => {
            UseCaseError::validation("name", "Já existe uma etapa com este nome.")
        }
        _ => error.into(),
    }
}

async fn select(conn: &mut PgConnection, workspace_id: Uuid) -> Result<Vec<Stage>, UseCaseError> {
    sqlx::query_as::<_, StageRow>(
        "SELECT id, workspace_id, funnel, kind, simple_stage, name, position FROM customers.stages \
         WHERE workspace_id = $1 AND deleted_at IS NULL ORDER BY funnel = 'rent', position, id",
    )
    .bind(workspace_id)
    .fetch_all(conn)
    .await?
    .into_iter()
    .map(TryInto::try_into)
    .collect()
}

#[cfg(test)]
mod tests {
    use shared_kernel::AuditAction;
    use sqlx::PgPool;

    use super::*;
    use crate::application::audit::stage_event;
    use crate::application::repositories::traits::StageRepository;
    use crate::application::scope::Scope;
    use crate::infra::database::PostgresStageRepository;
    use crate::test_support::{actor, insert_contact, insert_deal};

    #[sqlx::test(migrations = "./migrations")]
    async fn simultaneous_first_requests_create_the_stages_once_per_workspace(pool: PgPool) {
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let requests: Vec<_> = (0..20)
            .map(|index| {
                let repository = PostgresStageRepository::new(pool.clone(), false);
                let workspace_id = if index % 2 == 0 { ana } else { bia };
                tokio::spawn(async move { repository.list(workspace_id).await.unwrap() })
            })
            .collect();
        let mut answers = Vec::new();
        for request in requests {
            answers.push(request.await.unwrap());
        }

        let names = |stages: &[Stage]| -> Vec<String> {
            stages
                .iter()
                .map(|stage| stage.name().to_string())
                .collect()
        };
        for stages in &answers {
            let first = answers
                .iter()
                .find(|other| other[0].workspace_id() == stages[0].workspace_id())
                .unwrap();
            assert_eq!(stages, first);
            assert_eq!(
                names(stages),
                names(&Stage::first_of(ana, FunnelKind::Sale))
            );
        }
        let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM customers.stages")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(stored, 14);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_changed_funnel_is_not_filled_again_and_its_ends_are_fixed(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let repository = PostgresStageRepository::new(pool.clone(), false);
        repository.list(workspace_id).await.unwrap();
        for statement in [
            "UPDATE customers.stages SET deleted_at = now() WHERE name = 'Visita'",
            "UPDATE customers.stages SET name = 'Papelada' WHERE kind = 'documentation'",
        ] {
            sqlx::query(statement).execute(&pool).await.unwrap();
        }

        let stages = repository.list(workspace_id).await.unwrap();

        assert_eq!(stages.len(), 6);
        assert_eq!(stages[3].name(), "Papelada");
        assert_eq!(stages[3].kind(), StageKind::Documentation);
        for statement in [
            "UPDATE customers.stages SET deleted_at = now() WHERE kind = 'new'",
            "UPDATE customers.stages SET position = 1002 WHERE kind = 'open'",
            "UPDATE customers.stages SET position = 5 WHERE kind = 'closed'",
            "UPDATE customers.stages SET name = 'pápelada' WHERE kind = 'new'",
            "UPDATE customers.stages SET simple_stage = 'visit' WHERE kind = 'closed'",
            "UPDATE customers.stages SET simple_stage = 'closed' WHERE kind = 'open'",
        ] {
            assert!(
                sqlx::query(statement).execute(&pool).await.is_err(),
                "{statement}"
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_stages_of_before_are_read_by_their_name_or_as_the_one_before(pool: PgPool) {
        let mut migrator = sqlx::migrate!("./migrations");
        migrator.create_schema("customers");
        migrator.run_to(20261228110200, &pool).await.unwrap();
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        for (workspace_id, kind, name, position, is_removed) in [
            (ana, "new", "Novo", 0, false),
            (ana, "open", "Triagem", 1, false),
            (ana, "open", "EM CONTATO", 2, false),
            (ana, "open", "Visíta", 3, false),
            (ana, "open", "Segunda ida", 4, false),
            (ana, "open", "Mais uma", 5, false),
            (ana, "open", "Proposta", 4, true),
            (ana, "open", "Antiga", 6, true),
            (ana, "documentation", "Papelada", 6, false),
            (ana, "open", "Cartório", 7, false),
            (ana, "closed", "Fechado", 1000, false),
            (ana, "lost", "Perdido", 1001, false),
            (bia, "open", "Só dela", 5, false),
        ] {
            sqlx::query(
                "INSERT INTO customers.stages (id, workspace_id, kind, name, position, created_at, updated_at, deleted_at) \
                 VALUES (gen_random_uuid(), $1, $2, $3, $4, now(), now(), CASE WHEN $5 THEN now() END)",
            )
            .bind(workspace_id)
            .bind(kind)
            .bind(name)
            .bind(position)
            .bind(is_removed)
            .execute(&pool)
            .await
            .unwrap();
        }
        migrator.run(&pool).await.unwrap();
        let read: Vec<(String, String)> =
            sqlx::query_as("SELECT name, simple_stage FROM customers.stages ORDER BY name")
                .fetch_all(&pool)
                .await
                .unwrap();
        for (name, simple) in [
            ("Novo", "received"),
            ("Triagem", "in_contact"),
            ("EM CONTATO", "in_contact"),
            ("Visíta", "visit"),
            ("Segunda ida", "visit"),
            ("Mais uma", "visit"),
            ("Proposta", "proposal"),
            ("Antiga", "visit"),
            ("Papelada", "documentation"),
            ("Cartório", "documentation"),
            ("Fechado", "closed"),
            ("Perdido", "not_advanced"),
            ("Só dela", "in_contact"),
        ] {
            assert!(
                read.contains(&(name.into(), simple.into())),
                "{name} {read:?}"
            );
        }
    }

    fn saved(stage: &Stage) -> shared_kernel::OutboxEvent {
        let writer = actor(stage.workspace_id(), &[]);
        stage_event(&writer, AuditAction::Updated, None, stage).unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn changes_are_saved_once_and_never_over_another_change(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let workspace_id = Uuid::now_v7();
        let repository = PostgresStageRepository::new(pool.clone(), false);
        let read = async |workspace_id| {
            Funnel::with(
                workspace_id,
                None,
                repository.list(workspace_id).await.unwrap(),
            )
        };
        let other = read(Uuid::now_v7()).await;
        let before = read(workspace_id).await;
        let event = saved(&before.stages()[0]);

        let adds: Vec<_> = (0..10)
            .map(|index| {
                let repository = PostgresStageRepository::new(pool.clone(), false);
                let (before, event) = (before.clone(), saved(&before.stages()[0]));
                let (after, _) = before.added(format!("Etapa {index}")).unwrap();
                tokio::spawn(async move {
                    repository
                        .save(
                            Scope::everything_in(before.workspace_id()),
                            &before,
                            &after,
                            &[event],
                        )
                        .await
                })
            })
            .collect();
        let mut added = 0;
        for add in adds {
            match add.await.unwrap() {
                Ok(()) => added += 1,
                Err(error) => assert_eq!(error.status().as_u16(), 409),
            }
        }
        assert_eq!(added, 1);

        let before = read(workspace_id).await;
        assert_eq!(before.stages().len(), 8);
        let shorter = before.without(before.stages()[1].id()).unwrap();
        repository
            .save(
                Scope::everything_in(before.workspace_id()),
                &before,
                &shorter,
                &[event],
            )
            .await
            .unwrap();
        assert_eq!(read(workspace_id).await, shorter);
        let mut ids: Vec<Uuid> = shorter.stages()[1..5].iter().map(Stage::id).collect();
        ids.reverse();
        let reordered = shorter.reordered(&ids).unwrap();
        let reordered = reordered.shown_as(ids[0], SimpleStage::Visit).unwrap();
        repository
            .save(
                Scope::everything_in(shorter.workspace_id()),
                &shorter,
                &reordered,
                &[],
            )
            .await
            .unwrap();
        assert_eq!(read(workspace_id).await, reordered);
        let stolen = other.stages()[1].clone();
        let mut conn = pool.acquire().await.unwrap();
        let intruder = Stage::restore(
            stolen.id(),
            workspace_id,
            FunnelKind::Sale,
            StageKind::Open,
            SimpleStage::Visit,
            "Tomada".into(),
            5,
        );
        let refused = write(&mut conn, &intruder).await.unwrap_err();
        assert_eq!(refused.status().as_u16(), 409);
        assert_eq!(read(other.workspace_id()).await, other);
        let events: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(events, 2);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_repeated_name_is_422_and_a_stage_with_deals_says_how_many(pool: PgPool) {
        let workspace_id = Uuid::now_v7();
        let repository = PostgresStageRepository::new(pool.clone(), false);
        let before = Funnel::with(
            workspace_id,
            None,
            repository.list(workspace_id).await.unwrap(),
        );
        for name in ["VISITA", "novo", "Documentacao"] {
            let (after, _) = before.added(name.into()).unwrap();
            let error = repository
                .save(
                    Scope::everything_in(before.workspace_id()),
                    &before,
                    &after,
                    &[],
                )
                .await
                .unwrap_err();
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some("name"));
        }

        let ana = insert_contact(&pool, workspace_id, "Ana Inventada").await;
        let visit = before.stages()[2].id();
        let after = before.without(visit).unwrap();
        for message in [
            "Esta etapa tem 1 negócio. Mova-o para outra etapa antes de remover.",
            "Esta etapa tem 2 negócios. Mova-os para outra etapa antes de remover.",
        ] {
            let deal = insert_deal(&pool, &[&ana]).await;
            sqlx::query("UPDATE customers.deals SET stage_id = $1, position = (SELECT count(*) FROM customers.deals) WHERE id = $2")
                .bind(visit)
                .bind(deal.id())
                .execute(&pool)
                .await
                .unwrap();
            let error = repository
                .save(
                    Scope::everything_in(before.workspace_id()),
                    &before,
                    &after,
                    &[],
                )
                .await
                .unwrap_err();
            assert_eq!(error.status().as_u16(), 409);
            assert_eq!(error.body().error.message, message);
        }
        sqlx::query("UPDATE customers.deals SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        repository
            .save(
                Scope::everything_in(before.workspace_id()),
                &before,
                &after,
                &[],
            )
            .await
            .unwrap();
    }
}
