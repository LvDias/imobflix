use std::collections::BTreeMap;

use super::account_closure::{change, fill, without_checks};
use super::*;

const CITED: &str = include_str!("../../../../deploy/backup/cited.sql");

/// Columns with the name of one that holds a file, and that hold none, or only repeat the path of a file of another column.
const NOT_FILES: [&str; 15] = [
    "auth.broker_profiles.pix_key",
    "auth.creci_checks.card_key",
    "customers.contacts.name_key",
    "customers.labels.name_key",
    "customers.lead_forms.public_key",
    "customers.property_searches.city_key",
    "customers.stages.name_key",
    "properties.catalogue_offer_photos.catalogue_key",
    "properties.catalogue_offers.partners_file_key",
    "properties.departure_losses.file_id",
    "properties.developers.name_key",
    "properties.floor_plans.name_key",
    "properties.site_listing_photos.public_key",
    "properties.units.block_key",
    "properties.units.number_key",
];

/// One row in every table. The filler writes an object where the site has the list of the sizes of its photo.
async fn fill_all(pool: &PgPool) {
    migrate(pool).await.unwrap();
    let ana = Person::ana(pool).await;
    without_checks(pool).await;
    fill(pool, ana.workspace_id, &ana).await;
    let sizes = r#"UPDATE sites.sites SET portrait_sizes = '[{"width": 160}, {"width": 480}]'"#;
    change(pool, sizes).await;
}

async fn cited(pool: &PgPool) -> BTreeMap<String, String> {
    let rows: Vec<(String, String)> = sqlx::query_as(CITED).fetch_all(pool).await.unwrap();
    let count = rows.len();
    let cited = BTreeMap::from_iter(rows);
    assert_eq!(cited.len(), count, "a path comes twice");
    cited
}

async fn one(pool: &PgPool, sql: &str) -> String {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_backup_knows_every_column_that_holds_a_file(pool: PgPool) {
    fill_all(&pool).await;
    change(
        &pool,
        "UPDATE customers.contact_documents SET deleted_at = NULL; \
         UPDATE properties.photos SET version_widths = '{320,1280}'",
    )
    .await;

    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT format('%s.%s', c.table_schema, c.table_name), c.column_name::text \
         FROM information_schema.columns c JOIN information_schema.tables t USING (table_schema, table_name) \
         WHERE t.table_type = 'BASE TABLE' AND c.column_name ~ '(^|_)(key|path|file_id)$' \
         AND c.table_schema NOT IN ('information_schema', 'pg_catalog')",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let files = cited(&pool).await;
    let mut unknown = Vec::new();
    for (table, column) in columns {
        let key = one(&pool, &format!("SELECT {column}::text FROM {table}")).await;
        if !files.keys().any(|path| path.contains(&key)) {
            unknown.push(format!("{table}.{column}"));
        }
    }
    unknown.sort();
    assert_eq!(unknown, NOT_FILES, "deploy/backup/cited.sql, or NOT_FILES");

    let photo = one(
        &pool,
        "SELECT workspace_id || '/property-photos/' || file_id FROM properties.photos",
    )
    .await;
    // The filler wrote the first version of the logo.
    for name in ["original", "320-1.webp", "1280-1.webp"] {
        assert!(files.contains_key(&format!("{photo}/{name}")), "{name}");
    }
    let portrait = one(
        &pool,
        "SELECT workspace_id || '/site-portraits/' || portrait_key FROM sites.sites",
    )
    .await;
    for name in ["160.webp", "480.webp"] {
        assert!(files.contains_key(&format!("{portrait}/{name}")), "{name}");
    }
    let package = "SELECT k.departure_id || '/' || f.storage_key FROM customers.departure_package_files f \
                   JOIN customers.departure_packages k ON k.id = f.package_id";
    assert!(files.contains_key(&one(&pool, package).await));
    // Three of the photo, two of the one of the site, and one of each of the other eleven.
    assert_eq!(files.len(), 16, "{files:?}");
    for who in files.values() {
        assert!(who.contains("; "), "the kind, and then the ids: {who}");
    }

    change(
        &pool,
        "UPDATE properties.photos SET logo_version = 0; UPDATE properties.photo_logos SET storage_key = NULL",
    )
    .await;
    let files = cited(&pool).await;
    assert_eq!(files.len(), 15, "{files:?}");
    for name in ["original", "320.webp", "1280.webp"] {
        assert!(files.contains_key(&format!("{photo}/{name}")), "{name}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_backup_waits_for_no_file_that_was_erased_or_declared_lost(pool: PgPool) {
    fill_all(&pool).await;
    let of = |files: BTreeMap<String, String>, kind: &str| {
        let start = format!("{kind}; ");
        files.values().filter(|who| who.starts_with(&start)).count()
    };
    // The filler removed the document.
    assert_eq!(of(cited(&pool).await, "documento de cliente"), 0);
    change(
        &pool,
        "UPDATE customers.contact_documents SET deleted_at = NULL",
    )
    .await;
    assert_eq!(of(cited(&pool).await, "documento de cliente"), 1);

    let lost = "UPDATE customers.departure_losses SET reason = 'lost', ended_at = NULL, \
                document_id = (SELECT id FROM customers.contact_documents); \
                UPDATE properties.departure_losses SET reason = 'lost', ended_at = NULL, \
                file_id = (SELECT id FROM properties.photos)";
    change(&pool, lost).await;
    let files = cited(&pool).await;
    assert_eq!(of(files.clone(), "documento de cliente"), 0);
    assert_eq!(of(files, "foto"), 0);

    change(
        &pool,
        "UPDATE customers.departure_losses SET ended_at = now(); \
         UPDATE properties.departure_losses SET reason = 'by_hand'",
    )
    .await;
    let files = cited(&pool).await;
    assert_eq!(of(files.clone(), "documento de cliente"), 1);
    assert_eq!(of(files, "foto"), 1);
}
