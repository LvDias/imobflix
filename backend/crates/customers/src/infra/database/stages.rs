use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use uuid::Uuid;

use super::stored;
use crate::enterprise::entities::Stage;
use crate::enterprise::value_objects::StageKind;

#[derive(sqlx::FromRow)]
struct StageRow {
    id: Uuid,
    workspace_id: Uuid,
    kind: String,
    name: String,
    position: i32,
}

impl TryFrom<StageRow> for Stage {
    type Error = UseCaseError;

    fn try_from(row: StageRow) -> Result<Self, Self::Error> {
        let kind = stored("stages.kind", StageKind::parse(&row.kind))?;
        Ok(Stage::restore(
            row.id,
            row.workspace_id,
            kind,
            row.name,
            row.position,
        ))
    }
}

pub async fn list(conn: &mut PgConnection, workspace_id: Uuid) -> Result<Vec<Stage>, UseCaseError> {
    let stages = select(conn, workspace_id).await?;
    if !stages.is_empty() {
        return Ok(stages);
    }
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('customers.stages:' || $1, 0))")
        .bind(workspace_id.to_string())
        .execute(&mut *conn)
        .await?;
    let stages = select(conn, workspace_id).await?;
    if !stages.is_empty() {
        return Ok(stages);
    }
    for stage in Stage::first_of(workspace_id) {
        sqlx::query(
            "INSERT INTO customers.stages (id, workspace_id, kind, name, position, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, now(), now())",
        )
        .bind(stage.id())
        .bind(stage.workspace_id())
        .bind(stage.kind().as_str())
        .bind(stage.name())
        .bind(stage.position())
        .execute(&mut *conn)
        .await?;
    }
    select(conn, workspace_id).await
}

async fn select(conn: &mut PgConnection, workspace_id: Uuid) -> Result<Vec<Stage>, UseCaseError> {
    sqlx::query_as::<_, StageRow>(
        "SELECT id, workspace_id, kind, name, position FROM customers.stages \
         WHERE workspace_id = $1 AND deleted_at IS NULL ORDER BY position, id",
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
    use sqlx::PgPool;

    use super::*;
    use crate::application::repositories::traits::StageRepository;
    use crate::infra::database::PostgresStageRepository;

    #[sqlx::test(migrations = "./migrations")]
    async fn simultaneous_first_requests_create_the_stages_once_per_workspace(pool: PgPool) {
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let requests: Vec<_> = (0..20)
            .map(|index| {
                let repository = PostgresStageRepository::new(pool.clone());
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
            assert_eq!(names(stages), names(&Stage::first_of(ana)));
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
        let repository = PostgresStageRepository::new(pool.clone());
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
        ] {
            assert!(
                sqlx::query(statement).execute(&pool).await.is_err(),
                "{statement}"
            );
        }
    }
}
