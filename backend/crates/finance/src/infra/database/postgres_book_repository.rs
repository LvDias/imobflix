use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::{BookRepository, BookViewer};
use crate::enterprise::entities::Book;
use crate::enterprise::value_objects::BookKind;

pub struct PostgresBookRepository {
    pool: PgPool,
}

impl PostgresBookRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn select(
        &self,
        workspace_id: Uuid,
        viewer: BookViewer,
        id: Option<Uuid>,
    ) -> Result<Vec<Book>, UseCaseError> {
        let member_id = match viewer {
            BookViewer::Owner => None,
            BookViewer::Member(id) => Some(id),
        };
        sqlx::query_as::<_, BookRow>(
            "SELECT b.id, b.workspace_id, b.name, b.kind, b.version FROM finance.books b \
             WHERE b.workspace_id = $1 AND b.deleted_at IS NULL AND ($2 OR EXISTS ( \
             SELECT 1 FROM finance.book_access a WHERE a.workspace_id = b.workspace_id \
             AND a.book_id = b.id AND a.member_id = $3)) \
             AND ($4::uuid IS NULL OR b.id = $4) ORDER BY lower(b.name), b.id",
        )
        .bind(workspace_id)
        .bind(viewer == BookViewer::Owner)
        .bind(member_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }
}

#[derive(sqlx::FromRow)]
struct BookRow {
    id: Uuid,
    workspace_id: Uuid,
    name: String,
    kind: String,
    version: i32,
}

impl TryFrom<BookRow> for Book {
    type Error = UseCaseError;

    fn try_from(row: BookRow) -> Result<Self, Self::Error> {
        Ok(Self::restore(
            row.id,
            row.workspace_id,
            row.name,
            BookKind::parse(&row.kind)?,
            row.version,
        ))
    }
}

#[async_trait]
impl BookRepository for PostgresBookRepository {
    async fn find(
        &self,
        workspace_id: Uuid,
        viewer: BookViewer,
        id: Uuid,
    ) -> Result<Option<Book>, UseCaseError> {
        Ok(self.select(workspace_id, viewer, Some(id)).await?.pop())
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        viewer: BookViewer,
    ) -> Result<Vec<Book>, UseCaseError> {
        self.select(workspace_id, viewer, None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{grant, insert_book, migrated};

    #[sqlx::test(migrations = false)]
    async fn a_viewer_sees_only_the_granted_books_of_the_own_workspace(pool: PgPool) {
        migrated(&pool).await;
        let repository = PostgresBookRepository::new(pool.clone());
        let [workspace, other, bia] = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
        let company = insert_book(&pool, workspace, "empresa", BookKind::Business).await;
        let personal = insert_book(&pool, workspace, "Pessoal", BookKind::Personal).await;
        let foreign = insert_book(&pool, other, "Empresa", BookKind::Business).await;
        grant(&pool, &personal, bia).await;
        let viewer = BookViewer::Member(bia);

        let all = repository.list(workspace, BookViewer::Owner).await.unwrap();
        assert_eq!(all, [company.clone(), personal.clone()]);
        let seen = repository.list(workspace, viewer).await.unwrap();
        assert_eq!(seen, std::slice::from_ref(&personal));
        assert_eq!(repository.list(other, viewer).await.unwrap(), []);
        for (workspace_id, viewer, id, expected) in [
            (workspace, BookViewer::Owner, company.id(), true),
            (workspace, BookViewer::Owner, foreign.id(), false),
            (other, BookViewer::Owner, company.id(), false),
            (workspace, viewer, personal.id(), true),
            (workspace, viewer, company.id(), false),
            (other, viewer, personal.id(), false),
        ] {
            let found = repository.find(workspace_id, viewer, id).await.unwrap();
            assert_eq!(found.is_some(), expected);
        }

        sqlx::query("UPDATE finance.books SET deleted_at = now() WHERE id = $1")
            .bind(personal.id())
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(repository.list(workspace, viewer).await.unwrap(), []);
    }

    #[sqlx::test(migrations = false)]
    async fn access_cannot_point_to_a_book_of_another_workspace(pool: PgPool) {
        migrated(&pool).await;
        let book = insert_book(&pool, Uuid::now_v7(), "Empresa", BookKind::Business).await;
        let refused = sqlx::query(
            "INSERT INTO finance.book_access (workspace_id, book_id, member_id) VALUES ($1, $2, $3)",
        )
        .bind(Uuid::now_v7())
        .bind(book.id())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap_err();
        assert!(
            refused
                .as_database_error()
                .unwrap()
                .is_foreign_key_violation()
        );
    }
}
