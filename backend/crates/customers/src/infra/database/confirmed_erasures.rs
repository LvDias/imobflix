use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use super::erasure::units_to_leave;
use super::owned_properties::OwnedProperties;
use crate::application::repositories::traits::{ItemsToErase, ShownToErase};
use crate::enterprise::value_objects::retention;

/// What erasing the customer would take of the properties today. To compare, the caller holds them.
pub async fn items_to_erase(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    workspace_id: Uuid,
    contact_id: Uuid,
    today: Date,
) -> Result<ItemsToErase, UseCaseError> {
    let owned = properties
        .list(&mut *conn, workspace_id, contact_id)
        .await?;
    let mut in_properties = properties
        .preview(&mut *conn, workspace_id, contact_id, &[])
        .await?;
    in_properties.leaving_units =
        units_to_leave(conn, properties, workspace_id, contact_id).await?;
    in_properties.rental_files.retain(|file| {
        let from = file.ended_on.map(retention::may_erase_from);
        from.is_some_and(|from| from <= today)
    });
    Ok(ItemsToErase {
        properties: owned,
        in_properties,
    })
}

pub async fn of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<ShownToErase, UseCaseError> {
    let rows: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT kind, item_id FROM customers.confirmed_erasures \
         WHERE workspace_id = $1 AND contact_id = $2",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    let ids = |of: &str| {
        let rows = rows.iter().filter(|(kind, _)| kind == of);
        rows.map(|(_, id)| *id).collect()
    };
    Ok(ShownToErase {
        property_ids: ids("property"),
        authorization_ids: ids("authorization"),
        rental_file_ids: ids("rental_file"),
        unit_ids: ids("unit"),
        reservation_ids: ids("unit_reservation"),
    })
}

/// The new set replaces the whole one before.
pub async fn replace(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    items: &ShownToErase,
) -> Result<(), UseCaseError> {
    delete(&mut *conn, workspace_id, contact_id).await?;
    for (kind, ids) in [
        ("property", &items.property_ids),
        ("authorization", &items.authorization_ids),
        ("rental_file", &items.rental_file_ids),
        ("unit", &items.unit_ids),
        ("unit_reservation", &items.reservation_ids),
    ] {
        sqlx::query(
            "INSERT INTO customers.confirmed_erasures (workspace_id, contact_id, kind, item_id) \
             SELECT DISTINCT $1::uuid, $2::uuid, $3, id FROM unnest($4::uuid[]) AS id",
        )
        .bind(workspace_id)
        .bind(contact_id)
        .bind(kind)
        .bind(ids)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

pub async fn delete(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "DELETE FROM customers.confirmed_erasures WHERE workspace_id = $1 AND contact_id = $2",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .execute(conn)
    .await?;
    Ok(())
}
