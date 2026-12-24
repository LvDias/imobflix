use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use super::hold_people;
use crate::application::repositories::traits::Arriving;
use crate::enterprise::entities::DataBlock;

/// The caller holds the package. The lines of the departure go too, so that a copy made again after a
/// restore does not bring them. Answers the files to delete.
pub async fn erase_documents(
    conn: &mut PgConnection,
    package: Arriving,
    day: Date,
) -> Result<Vec<String>, UseCaseError> {
    let departed = package.departed;
    let kept: Vec<&str> = DataBlock::ALL
        .into_iter()
        .filter(|block| block.always_goes())
        .map(DataBlock::as_str)
        .collect();
    let mut erased: Vec<String> = sqlx::query_scalar(
        "DELETE FROM customers.departure_package_fields WHERE package_id = $1 AND block <> ALL ($2) \
         RETURNING block",
    )
    .bind(package.package_id)
    .bind(&kept)
    .fetch_all(&mut *conn)
    .await?;
    erased.sort_unstable();
    let keys: Vec<Option<String>> = sqlx::query_scalar(
        "DELETE FROM customers.departure_package_files WHERE package_id = $1 RETURNING storage_key",
    )
    .bind(package.package_id)
    .fetch_all(&mut *conn)
    .await?;
    if !keys.is_empty() {
        erased.push("files".into());
    }
    sqlx::query(
        "DELETE FROM customers.departure_fields \
         WHERE workspace_id = $1 AND departure_id = $2 AND contact_id = $3 AND block <> ALL ($4)",
    )
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .bind(&kept)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM customers.departure_files \
         WHERE workspace_id = $1 AND departure_id = $2 AND contact_id = $3",
    )
    .bind(departed.workspace_id)
    .bind(departed.departure_id)
    .bind(departed.contact_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE customers.departure_packages SET documents_erased_on = $2, erased_blocks = $3 WHERE id = $1",
    )
    .bind(package.package_id)
    .bind(day)
    .bind(&erased)
    .execute(conn)
    .await?;
    Ok(keys.into_iter().flatten().collect())
}

/// In the order of an arrival. False when it arrived, was erased, or has no documents any more.
pub async fn hold(conn: &mut PgConnection, package: Arriving) -> Result<bool, UseCaseError> {
    hold_people(conn, package.departed).await?;
    let held: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM customers.departure_packages WHERE id = $1 AND content IS NOT NULL \
         AND documents_erased_on IS NULL FOR UPDATE",
    )
    .bind(package.package_id)
    .fetch_optional(conn)
    .await?;
    Ok(held.is_some())
}
