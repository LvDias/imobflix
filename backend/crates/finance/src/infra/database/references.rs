use std::collections::BTreeSet;

use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reference {
    Book(Uuid),
    Category(Uuid),
    Subcategory(Uuid),
    Account(Uuid),
    Card(Uuid),
}

impl Reference {
    fn id(self) -> Uuid {
        match self {
            Self::Book(id)
            | Self::Category(id)
            | Self::Subcategory(id)
            | Self::Account(id)
            | Self::Card(id) => id,
        }
    }

    fn lock_statement(self) -> &'static str {
        match self {
            Self::Book(_) => {
                "SELECT 1 FROM finance.books WHERE workspace_id = $1 AND id = $2 \
                 AND deleted_at IS NULL FOR SHARE"
            }
            Self::Category(_) => {
                "SELECT 1 FROM finance.categories WHERE workspace_id = $1 AND id = $2 \
                 AND deleted_at IS NULL FOR SHARE"
            }
            Self::Subcategory(_) => {
                "SELECT 1 FROM finance.subcategories WHERE workspace_id = $1 AND id = $2 \
                 AND deleted_at IS NULL FOR SHARE"
            }
            Self::Account(_) => {
                "SELECT 1 FROM finance.accounts WHERE workspace_id = $1 AND id = $2 \
                 AND deleted_at IS NULL FOR SHARE"
            }
            Self::Card(_) => {
                "SELECT 1 FROM finance.cards WHERE workspace_id = $1 AND id = $2 \
                 AND deleted_at IS NULL FOR SHARE"
            }
        }
    }
}

pub async fn hold_references(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    references: impl IntoIterator<Item = Reference>,
) -> Result<(), UseCaseError> {
    let in_lock_order: BTreeSet<Reference> = references.into_iter().collect();
    for reference in in_lock_order {
        let held = sqlx::query(reference.lock_statement())
            .bind(workspace_id)
            .bind(reference.id())
            .fetch_optional(&mut *conn)
            .await?;
        if held.is_none() {
            return Err(UseCaseError::Conflict("finance reference".into()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sqlx::PgPool;

    use super::*;
    use crate::enterprise::value_objects::EntryGroup;
    use crate::test_support::{Catalog, migrated};

    async fn insert_account(
        pool: PgPool,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<(), UseCaseError> {
        let mut tx = pool.begin().await?;
        hold_references(&mut tx, workspace_id, [Reference::Book(book_id)]).await?;
        sqlx::query(
            "INSERT INTO finance.accounts (id, workspace_id, book_id, name, version) \
             VALUES ($1, $2, $3, 'Conta inventada', 1)",
        )
        .bind(Uuid::now_v7())
        .bind(workspace_id)
        .bind(book_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    #[sqlx::test(migrations = false)]
    async fn a_row_of_an_area_never_stays_active_in_a_book_removed_meanwhile(pool: PgPool) {
        migrated(&pool).await;
        let workspace_id = Uuid::now_v7();
        let book_id = Catalog::stored(&pool, workspace_id).await.book.book_id;
        let accounts = async || -> i64 {
            sqlx::query_scalar("SELECT count(*) FROM finance.accounts WHERE book_id = $1")
                .bind(book_id)
                .fetch_one(&pool)
                .await
                .unwrap()
        };
        let before = accounts().await;
        let mut removal = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM finance.books WHERE id = $1 FOR UPDATE")
            .bind(book_id)
            .execute(&mut *removal)
            .await
            .unwrap();

        let waiting = tokio::spawn(insert_account(pool.clone(), workspace_id, book_id));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!waiting.is_finished());
        sqlx::query("UPDATE finance.books SET deleted_at = now() WHERE id = $1")
            .bind(book_id)
            .execute(&mut *removal)
            .await
            .unwrap();
        removal.commit().await.unwrap();

        let refused = waiting.await.unwrap();
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        assert_eq!(accounts().await, before);
    }

    #[sqlx::test(migrations = false)]
    async fn waits_for_a_removal_in_progress_and_refuses_what_was_removed(pool: PgPool) {
        migrated(&pool).await;
        let workspace_id = Uuid::now_v7();
        let catalog = Catalog::stored(&pool, workspace_id).await;
        let category_id = catalog.entry(EntryGroup::Expense).category_id;
        for (removal, reference) in [
            (
                "UPDATE finance.cards SET deleted_at = now()",
                Reference::Card(catalog.card),
            ),
            (
                "UPDATE finance.accounts SET deleted_at = now()",
                Reference::Account(catalog.account),
            ),
            (
                "UPDATE finance.subcategories SET deleted_at = now()",
                Reference::Subcategory(catalog.subcategory),
            ),
            (
                "UPDATE finance.categories SET deleted_at = now()",
                Reference::Category(category_id),
            ),
            (
                "UPDATE finance.books SET deleted_at = now()",
                Reference::Book(catalog.book.book_id),
            ),
        ] {
            let hold = || {
                let pool = pool.clone();
                tokio::spawn(async move {
                    let mut conn = pool.acquire().await?;
                    hold_references(&mut conn, workspace_id, [reference]).await
                })
            };
            let mut tx = pool.begin().await.unwrap();
            sqlx::query(removal).execute(&mut *tx).await.unwrap();
            let waiting = hold();
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert!(!waiting.is_finished(), "{reference:?}");
            tx.commit().await.unwrap();
            for refused in [waiting.await.unwrap(), hold().await.unwrap()] {
                assert!(
                    matches!(refused, Err(UseCaseError::Conflict(_))),
                    "{reference:?}"
                );
            }
        }
    }

    #[sqlx::test(migrations = false)]
    async fn holds_what_is_active_and_refuses_another_workspace(pool: PgPool) {
        migrated(&pool).await;
        let workspace_id = Uuid::now_v7();
        let catalog = Catalog::stored(&pool, workspace_id).await;
        let references = [
            Reference::Card(catalog.card),
            Reference::Account(catalog.account),
            Reference::Subcategory(catalog.subcategory),
            Reference::Category(catalog.entry(EntryGroup::Expense).category_id),
            Reference::Book(catalog.book.book_id),
        ];
        let mut conn = pool.acquire().await.unwrap();
        hold_references(&mut conn, workspace_id, references)
            .await
            .unwrap();
        for reference in references {
            let refused = hold_references(&mut conn, Uuid::now_v7(), [reference]).await;
            assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        }
    }
}
