use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use uuid::Uuid;

pub const BOOK_USES: &[&str] = &[
    "SELECT EXISTS (SELECT 1 FROM finance.entries \
     WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL)",
    "SELECT EXISTS (SELECT 1 FROM finance.commissions \
     WHERE workspace_id = $1 AND book_id = $2 AND status = 'issue')",
    "SELECT EXISTS (SELECT 1 FROM finance.rental_fees \
     WHERE workspace_id = $1 AND book_id = $2 AND status = 'issue')",
    "SELECT EXISTS (SELECT 1 FROM finance.recurring_charges \
     WHERE workspace_id = $1 AND book_id = $2)",
    "SELECT EXISTS (SELECT 1 FROM finance.card_debts \
     WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL)",
    "SELECT EXISTS (SELECT 1 FROM finance.loans \
     WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL)",
    "SELECT EXISTS (SELECT 1 FROM finance.assets \
     WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL)",
    "SELECT EXISTS (SELECT 1 FROM finance.account_moves \
     WHERE workspace_id = $1 AND book_id = $2 AND deleted_at IS NULL)",
];

pub const CATEGORY_USES: &[&str] = &[
    "SELECT EXISTS (SELECT 1 FROM finance.entries WHERE workspace_id = $1 AND category_id = $2)",
    "SELECT EXISTS (SELECT 1 FROM finance.recurring_charges \
     WHERE workspace_id = $1 AND category_id = $2)",
    "SELECT EXISTS (SELECT 1 FROM finance.budgets WHERE workspace_id = $1 AND category_id = $2)",
];

pub async fn is_used(
    conn: &mut PgConnection,
    uses: &[&'static str],
    workspace_id: Uuid,
    id: Uuid,
) -> Result<bool, UseCaseError> {
    for statement in uses {
        let used: bool = sqlx::query_scalar(*statement)
            .bind(workspace_id)
            .bind(id)
            .fetch_one(&mut *conn)
            .await?;
        if used {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::test_support::migrated;

    const REMOVABLE_WITH_THE_BOOK: &[&str] = &[
        "account_balances",
        "accounts",
        "cards",
        "categories",
        "charge_payments",
        "invoice_payments",
        "loan_payments",
        "opening_balances",
        "subcategories",
    ];

    #[sqlx::test(migrations = false)]
    async fn every_table_of_a_book_keeps_it_or_is_listed_as_removable_with_it(pool: PgPool) {
        migrated(&pool).await;
        let tables: Vec<String> = sqlx::query_scalar(
            "SELECT table_name::text FROM information_schema.columns \
             WHERE table_schema = 'finance' AND column_name IN ('book_id', 'deleted_at') \
             GROUP BY table_name HAVING count(*) = 2 ORDER BY table_name",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert!(tables.contains(&"entries".into()));
        for table in tables {
            let keeps = BOOK_USES
                .iter()
                .any(|statement| statement.contains(&format!("finance.{table} ")));
            let listed = REMOVABLE_WITH_THE_BOOK.contains(&table.as_str());
            assert!(keeps != listed, "{table}");
        }
    }
}
