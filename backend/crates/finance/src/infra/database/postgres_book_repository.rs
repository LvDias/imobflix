use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::entry_store::claim_action;
use super::postgres_catalog_repository::StoredRecord;
use super::uses::{BOOK_USES, is_used};
use crate::application::action::Action;
use crate::application::repositories::traits::{
    BookAccessRow, BookChange, BookRepository, BookViewer, NewBook,
};
use crate::enterprise::entities::{Book, CategoryData, SubcategoryData};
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

async fn lock(conn: &mut PgConnection, book: &Book) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM finance.books WHERE workspace_id = $1 AND id = $2 AND version = $3 \
         AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(book.workspace_id())
    .bind(book.id())
    .bind(book.version())
    .fetch_optional(conn)
    .await?
    .map(|_| ())
    .ok_or_else(|| UseCaseError::Conflict("book".into()))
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

    async fn access(&self, workspace_id: Uuid) -> Result<Vec<BookAccessRow>, UseCaseError> {
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT a.book_id, a.member_id FROM finance.book_access a \
             JOIN finance.books b ON b.workspace_id = a.workspace_id AND b.id = a.book_id \
             WHERE a.workspace_id = $1 AND b.deleted_at IS NULL ORDER BY a.book_id, a.member_id",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(book_id, member_id)| BookAccessRow { book_id, member_id })
            .collect())
    }

    async fn ids_with_entries(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT DISTINCT used.id FROM finance.entries e CROSS JOIN LATERAL \
             unnest(ARRAY[e.category_id, e.subcategory_id, e.account_id, e.card_id]) AS used (id) \
             WHERE e.workspace_id = $1 AND e.book_id = $2 AND used.id IS NOT NULL ORDER BY used.id",
        )
        .bind(workspace_id)
        .bind(book_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn create(&self, new: &NewBook, action: &Action) -> Result<Uuid, UseCaseError> {
        let book = &new.book;
        let mut tx = self.pool.begin().await?;
        let previous = claim_action(&mut tx, action, &[book.id()]).await?;
        if let Some(id) = previous.and_then(|ids| ids.first().copied()) {
            return Ok(id);
        }
        sqlx::query(
            "INSERT INTO finance.books (id, workspace_id, name, kind, version) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(book.id())
        .bind(book.workspace_id())
        .bind(book.name())
        .bind(book.kind().as_str())
        .bind(book.version())
        .execute(&mut *tx)
        .await?;
        for category in &new.categories {
            CategoryData::insert(&mut tx, category).await?;
        }
        for subcategory in &new.subcategories {
            SubcategoryData::insert(&mut tx, subcategory).await?;
        }
        for event in &new.events {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(book.id())
    }

    async fn update(&self, change: &BookChange) -> Result<Book, UseCaseError> {
        let (before, after) = (&change.before, &change.after);
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, before).await?;
        let version = before.version() + 1;
        sqlx::query(
            "UPDATE finance.books SET name = $3, version = $4, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(before.workspace_id())
        .bind(before.id())
        .bind(after.name())
        .bind(version)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM finance.book_access \
             WHERE workspace_id = $1 AND book_id = $2 AND member_id <> ALL ($3)",
        )
        .bind(before.workspace_id())
        .bind(before.id())
        .bind(&change.member_ids)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO finance.book_access (workspace_id, book_id, member_id) \
             SELECT $1, $2, unnest($3::uuid[]) ON CONFLICT DO NOTHING",
        )
        .bind(before.workspace_id())
        .bind(before.id())
        .bind(&change.member_ids)
        .execute(&mut *tx)
        .await?;
        for event in &change.events {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(Book::restore(
            after.id(),
            after.workspace_id(),
            after.name().into(),
            after.kind(),
            version,
        ))
    }

    async fn remove(&self, book: &Book, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        lock(&mut tx, book).await?;
        if is_used(&mut tx, BOOK_USES, book.workspace_id(), book.id()).await? {
            return Err(UseCaseError::Refused(
                "Este livro já tem registros e não pode ser excluído.".into(),
            ));
        }
        sqlx::query(
            "UPDATE finance.books SET deleted_at = now(), updated_at = now(), \
             version = version + 1 WHERE workspace_id = $1 AND id = $2",
        )
        .bind(book.workspace_id())
        .bind(book.id())
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::application::audit::{self, FinanceEntity};
    use crate::application::entry_batch::EntryBatch;
    use crate::application::repositories::traits::EntryRepository;
    use crate::enterprise::entities::Entry;
    use crate::enterprise::value_objects::EntryGroup;
    use crate::infra::database::PostgresEntryRepository;
    use crate::test_support::{Catalog, grant, insert_book, migrated, owner};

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

    fn removal(book: &Book) -> OutboxEvent {
        let actor = owner(book.workspace_id());
        audit::deleted(&actor, FinanceEntity::Book, book.id(), vec![]).unwrap()
    }

    async fn stored_book(pool: &PgPool, catalog: &Catalog) -> Book {
        PostgresBookRepository::new(pool.clone())
            .find(
                catalog.book.workspace_id,
                BookViewer::Owner,
                catalog.book.book_id,
            )
            .await
            .unwrap()
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn an_update_replaces_the_access_of_its_book_only_and_a_stale_one_changes_nothing(
        pool: PgPool,
    ) {
        migrated(&pool).await;
        let repository = PostgresBookRepository::new(pool.clone());
        let workspace_id = Uuid::now_v7();
        let [bia, caio] = [Uuid::now_v7(), Uuid::now_v7()];
        let company = insert_book(&pool, workspace_id, "Empresa", BookKind::Business).await;
        let personal = insert_book(&pool, workspace_id, "Pessoal", BookKind::Personal).await;
        grant(&pool, &company, bia).await;
        grant(&pool, &personal, bia).await;
        let change = |member_ids: Vec<Uuid>| BookChange {
            before: company.clone(),
            after: company.renamed(1, "Imobiliária").unwrap(),
            member_ids,
            events: vec![],
        };

        let saved = repository.update(&change(vec![caio])).await.unwrap();
        assert_eq!((saved.name(), saved.version()), ("Imobiliária", 2));
        let stale = repository.update(&change(vec![bia])).await;
        assert!(matches!(stale, Err(UseCaseError::Conflict(_))));
        let mut access = repository.access(workspace_id).await.unwrap();
        access.sort_by_key(|row| row.book_id);
        let row = |book: &Book, member_id| BookAccessRow {
            book_id: book.id(),
            member_id,
        };
        assert_eq!(access, [row(&company, caio), row(&personal, bia)]);
        assert_eq!(repository.access(Uuid::now_v7()).await.unwrap(), []);
    }

    #[sqlx::test(migrations = false)]
    async fn a_book_with_an_entry_stays_and_leaves_once_the_entry_is_removed(pool: PgPool) {
        migrated(&pool).await;
        let actor = owner(Uuid::now_v7());
        let catalog = Catalog::stored(&pool, actor.workspace_id()).await;
        let repository = PostgresBookRepository::new(pool.clone());
        let entries = PostgresEntryRepository::new(pool.clone());
        let book = stored_book(&pool, &catalog).await;
        let entry = Entry::new(&catalog.book, catalog.entry(EntryGroup::Income)).unwrap();
        let batch = EntryBatch::new(&actor).create([entry.clone()]);
        entries.save(&batch).await.unwrap();

        let refused = repository.remove(&book, &removal(&book)).await;
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        entries
            .save(&EntryBatch::new(&actor).remove(entry))
            .await
            .unwrap();
        repository.remove(&book, &removal(&book)).await.unwrap();
        let again = repository.remove(&book, &removal(&book)).await;
        assert!(matches!(again, Err(UseCaseError::Conflict(_))));
    }

    #[sqlx::test(migrations = false)]
    async fn a_removal_waits_for_an_entry_being_saved_and_then_refuses(pool: PgPool) {
        migrated(&pool).await;
        let actor = owner(Uuid::now_v7());
        let catalog = Catalog::stored(&pool, actor.workspace_id()).await;
        let book = stored_book(&pool, &catalog).await;
        let entry = Entry::new(&catalog.book, catalog.entry(EntryGroup::Income)).unwrap();
        let mut saving = pool.begin().await.unwrap();
        let batch = EntryBatch::new(&actor).create([entry]);
        crate::infra::database::entry_store::write_entries(&mut saving, &batch)
            .await
            .unwrap();

        let repository = PostgresBookRepository::new(pool.clone());
        let event = removal(&book);
        let waiting = tokio::spawn(async move { repository.remove(&book, &event).await });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!waiting.is_finished());
        saving.commit().await.unwrap();
        let refused = waiting.await.unwrap();
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    }
}
