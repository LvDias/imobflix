use sqlx::types::time::OffsetDateTime;
use sqlx::{Column, Row};

use super::terms::{ANNOUNCED, auth_sending};
use super::*;

pub(super) const KEEP: &str = include_str!("../../../../docs/ops/restore-keep.sql");
pub(super) const GUIDE: &str = include_str!("../../../../docs/ops/restore-after-changes.md");
pub(super) const BACKUP: &str = include_str!("../../../../docs/ops/backup.md");
const DEPLOY: &str = include_str!("../../../../docs/ops/deploy.md");
const COLUMNS: &str = "SELECT table_schema || '.' || table_name || ': ' \
     || string_agg(column_name, ' ' ORDER BY column_name COLLATE \"C\") \
     FROM information_schema.columns \
     WHERE table_schema IN ('auth', 'audit', 'billing', 'customers', 'finance', 'kernel', 'assistant', 'dashboards', 'properties', 'sites', 'catalogue') \
     AND table_name NOT LIKE '\\_%' \
     GROUP BY table_schema, table_name ORDER BY (table_schema || '.' || table_name) COLLATE \"C\"";

const LAST_WITH_ONE_ACCOUNT: i64 = 20261223200000;

pub(super) async fn migrate_to_one_account(pool: &PgPool) {
    shared_kernel::migrate(pool).await.unwrap();
    audit::migrate(pool).await.unwrap();
    let mut auth = sqlx::migrate!("../crates/auth/migrations");
    auth.create_schema("auth");
    auth.dangerous_set_table_name("auth._sqlx_migrations");
    auth.run_to(LAST_WITH_ONE_ACCOUNT, pool).await.unwrap();
    billing::migrate(pool).await.unwrap();
    customers::migrate(pool).await.unwrap();
    finance::migrate(pool).await.unwrap();
}

pub(super) async fn run(pool: &PgPool, sql: &str) -> Vec<sqlx::postgres::PgRow> {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_all(pool)
        .await
        .unwrap()
}

const SUSPEND: &str = "UPDATE auth.workspaces SET suspended_at = now() WHERE id = id('a', 1)";

#[sqlx::test(migrations = false)]
async fn going_back_reopens_nothing_that_was_closed_since_the_backup(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    run(&pool, include_str!("restore/backup.sql")).await;
    run(&pool, include_str!("restore/after.sql")).await;
    for has_t5_tables in [true, false] {
        go_back(&pool, &current, has_t5_tables).await;
    }
}

/// The command of the guide for when the current database cannot be read.
pub(super) fn close_what_nobody_can_check() -> &'static str {
    command_of(GUIDE)
}

/// The command of the guide that erases an authorization left without who gave it.
pub(super) fn erase_authorization(id: &str) -> String {
    let start = GUIDE
        .find("DELETE FROM properties.authorization_events")
        .unwrap();
    let end = start + GUIDE[start..].find('"').unwrap();
    GUIDE[start..end].replace("<id>", id)
}

fn command_of(guide: &str) -> &str {
    let start = guide.find("DO $$ BEGIN").unwrap();
    let end = start + guide[start..].find("\nSQL").unwrap();
    &guide[start..end]
}

pub(super) fn command_between(start: &str, end: &str) -> &'static str {
    let start = BACKUP.find(start).unwrap();
    &BACKUP[start..start + BACKUP[start..].find(end).unwrap()]
}

pub(super) async fn empty_database(pool: &PgPool) -> (String, PgPool) {
    let name = format!("restored_{}", Uuid::now_v7().simple());
    run(pool, &format!("CREATE DATABASE {name}")).await;
    let options = (*pool.connect_options()).clone().database(&name);
    let restored = PgPoolOptions::new().connect_with(options).await.unwrap();
    (name, restored)
}

async fn restored_database(pool: &PgPool) -> (String, PgPool) {
    let (name, restored) = empty_database(pool).await;
    migrate_to_one_account(&restored).await;
    (name, restored)
}

#[sqlx::test(migrations = false)]
async fn going_back_loses_no_acceptance_of_the_terms_and_tells_nobody_twice(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    // At the backup, 1 had accepted the first version, and the e-mail to 2 was waiting.
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(
            database,
            "INSERT INTO auth.terms_acceptances VALUES (id('u', 1), '0.1', '2026-01-01T12:00Z'); \
             INSERT INTO auth.terms_emails VALUES (id('e', 2), id('u', 2), '1.0', '2026-01-02T12:00Z', NULL); \
             INSERT INTO auth.morning_emails VALUES (id('u', 1), true, '2026-01-01', id('e', 4), 1, '2026-01-01T12:00Z', '2026-01-01T12:00Z')",
        )
        .await;
    }
    // Since then 1 turned the morning e-mail off, and 2 turned it on and received one.
    run(
        &pool,
        "UPDATE auth.morning_emails SET is_on = false; \
         INSERT INTO auth.morning_emails VALUES (id('u', 2), true, '2026-01-05', id('e', 5), 1, '2026-01-05T12:00Z', '2026-01-05T12:00Z')",
    )
    .await;
    // And 1 accepted the new one, 2 and 3 were told, and 3 saw a notice. Nobody told 4 yet, and 5 is new.
    run(
        &pool,
        "INSERT INTO auth.users (id, name, email, email_normalized, phone, password_hash, email_verified_at, phone_verified_at, created_at, updated_at) \
         VALUES (id('u', 5), 'Pessoa 5', 'p5@example.com', 'p5@example.com', '+5562900000005', 'new', now(), now(), now(), now()); \
         INSERT INTO auth.terms_acceptances VALUES (id('u', 1), '1.0', '2026-01-03T12:00Z'), (id('u', 5), '1.0', '2026-01-03T12:00Z'); \
         INSERT INTO auth.terms_notices VALUES (id('u', 3), '0.2', '2026-01-04T12:00Z'); \
         UPDATE auth.terms_emails SET sent_at = '2026-01-05T12:00Z'; \
         INSERT INTO auth.terms_emails VALUES (id('e', 3), id('u', 3), '1.0', '2026-01-05T12:00Z', '2026-01-05T12:00Z')",
    )
    .await;

    run(
        &restored,
        "INSERT INTO auth.recovery_links (token_hash, user_id, email_normalized, created_at, expires_at) \
         VALUES ('h', id('u', 1), 'p1@example.com', now(), now() + interval '1 day')",
    )
    .await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let links: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.recovery_links")
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(links, 0);

    let rows = async |database: &PgPool| -> Vec<String> {
        sqlx::query_scalar(
            "SELECT line FROM (SELECT user_id, 'accepted ' || t::text AS line FROM auth.terms_acceptances t \
             UNION ALL SELECT user_id, 'seen ' || t::text FROM auth.terms_notices t \
             UNION ALL SELECT user_id, 'morning ' || t::text FROM auth.morning_emails t \
             UNION ALL SELECT user_id, 'told ' || t::text FROM auth.terms_emails t) kept \
             WHERE user_id <> id('u', 5) ORDER BY line",
        )
        .fetch_all(database)
        .await
        .unwrap()
    };
    let kept = rows(&restored).await;
    assert_eq!(kept.len(), 7);
    assert_eq!(kept, rows(&pool).await);

    let emails = Arc::new(InMemoryEmailGateway::default());
    let job = tokio::spawn(auth::announce_terms(auth_sending(
        &restored,
        ANNOUNCED,
        emails.clone(),
    )));
    // One a second: long enough for a second e-mail to leave, if there were one.
    tokio::time::sleep(Duration::from_secs(3)).await;
    job.abort();
    let _ = job.await;
    let sent: Vec<String> = emails.sent().into_iter().map(|email| email.to).collect();
    assert_eq!(sent, ["p4@example.com"]);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn going_back_keeps_the_copies_of_the_own_data_and_who_hears_about_them(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        let old = "INSERT INTO auth.previous_emails VALUES (id('u', 2), 'over@example.com', '2026-01-01T12:00Z')";
        run(database, old).await;
    }
    run(&pool, "DELETE FROM auth.previous_emails").await;
    run(&pool, include_str!("restore/after.sql")).await;
    run(&pool, SUSPEND).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let kept: (i64, Vec<String>) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM auth.person_events WHERE event = 'data_downloaded'), \
         (SELECT array_agg(email) FROM auth.previous_emails)",
    )
    .fetch_one(&restored)
    .await
    .unwrap();
    assert_eq!(kept, (1, vec!["old@example.com".to_string()]));
    let is_waiting: bool = sqlx::query_scalar(
        "SELECT array_agg(concat_ws(' ', user_id, member_ids, erase_from - asked_at)) \
         = ARRAY[concat_ws(' ', id('u', 9), ARRAY[id('m', 8)], interval '30 days')] FROM auth.account_closures",
    )
    .fetch_one(&restored)
    .await
    .unwrap();
    assert!(
        is_waiting,
        "an account closed since goes on waiting for the same day"
    );
    let is_suspended =
        "SELECT 1 FROM auth.workspaces WHERE id = id('a', 1) AND suspended_at IS NOT NULL";
    assert_eq!(run(&restored, is_suspended).await.len(), 1);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn going_back_keeps_the_chat_as_it_is_and_the_removed_property_removed(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/modules_backup.sql")).await;
    }
    run(&pool, include_str!("restore/modules_after.sql")).await;

    // Without the current database: no conversation, and the chat off.
    run(&restored, close_what_nobody_can_check()).await;
    let closed: (i64, bool) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM assistant.conversations), \
         (SELECT enabled FROM assistant.account_choices ORDER BY chosen_at DESC LIMIT 1)",
    )
    .fetch_one(&restored)
    .await
    .unwrap();
    assert_eq!(closed, (0, false));

    let only_in_the_copy = "INSERT INTO assistant.spend_warnings VALUES ('2025-11-01', now())";
    run(&restored, only_in_the_copy).await;

    let lists = run(&restored, &KEEP.replace("imobflix_before", &current)).await;
    let signerless = lists.iter().filter(|row| {
        row.try_get::<String, _>("lost")
            .is_ok_and(|lost| lost == "authorization left without who gave it")
    });
    assert_eq!(signerless.count(), 1);
    let told = "SELECT property_id = id('i', 3) AND fields = '{photos}' FROM customers.owner_notices \
                WHERE contact_id IS NULL";
    let told: Vec<bool> = sqlx::query_scalar(told).fetch_all(&restored).await.unwrap();
    assert_eq!(told, [true]);

    // Conversation 4 and dashboard 4 are of a membership that was lost.
    let chat = async |database: &PgPool| -> Vec<String> {
        sqlx::query_scalar(
            "SELECT line FROM (SELECT 'account ' || t::text AS line FROM assistant.account_choices t \
             UNION ALL SELECT 'accepted ' || t::text FROM assistant.person_acceptances t \
             UNION ALL SELECT 'books ' || t::text FROM assistant.personal_book_choices t \
             UNION ALL SELECT 'spent ' || t::text FROM assistant.model_calls t \
             UNION ALL SELECT 'warned ' || t::text FROM assistant.spend_warnings t \
             UNION ALL SELECT 'dashboard ' || t::text FROM dashboards.dashboards t WHERE id <> id('db', 4) \
             UNION ALL SELECT 'template ' || t::text FROM customers.contract_templates t WHERE id <> id('ct', 4) \
             UNION ALL SELECT 'conversation ' || t::text FROM assistant.conversations t WHERE id <> id('v', 4) \
             UNION ALL SELECT 'message ' || t::text FROM assistant.messages t WHERE conversation_id <> id('v', 4) \
             UNION ALL SELECT 'record ' || t::text FROM assistant.conversation_records t WHERE conversation_id <> id('v', 4) \
             ) kept ORDER BY line",
        )
        .fetch_all(database)
        .await
        .unwrap()
    };
    let kept = chat(&restored).await;
    assert_eq!(kept.len(), 22);
    assert_eq!(kept, chat(&pool).await);
    let of_a_lost_account =
        "SELECT count(*) FROM customers.contract_templates WHERE id = id('ct', 4)";
    let of_a_lost_account: i64 = sqlx::query_scalar(of_a_lost_account)
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(of_a_lost_account, 0);
    let conversations: Vec<bool> =
        sqlx::query_scalar("SELECT id IN (id('v', 2), id('v', 3)) FROM assistant.conversations")
            .fetch_all(&restored)
            .await
            .unwrap();
    assert_eq!(conversations, [true, true]);

    let properties: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws(' ', code_number, title, CASE WHEN deleted_at IS NULL THEN 'here' ELSE 'removed' END, \
         coalesce(street, '-'), coalesce(private_notes, '-'), coalesce(encode(registry_number, 'escape'), '-'), sale_price_cents, \
         (SELECT string_agg(kind, ',' ORDER BY changed_at) FROM properties.history h WHERE h.property_id = p.id), \
         (SELECT count(*) FROM properties.price_changes c WHERE c.property_id = p.id), \
         (SELECT count(*) FROM properties.owners o WHERE o.property_id = p.id)) \
         FROM properties.properties p ORDER BY code_number",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(
        properties,
        [
            "1 new removed new new old 200 registered,removed 2 1",
            "2 old here - - - 100 registered 1 0",
            "3 old here old old old 100 registered 1 1",
            "4 Casa, Cidade here - - - 100 0 0",
        ]
    );
    let last_code: i32 = sqlx::query_scalar("SELECT last_number FROM properties.code_counters")
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(last_code, 5);
    // The texts of the ad are the ones of the backup, without the one of the property erased since nor the removed one.
    let texts: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws(' ', p.code_number, t.body) FROM properties.ad_texts t \
         JOIN properties.properties p ON p.id = t.property_id ORDER BY 1",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(texts, ["1 old", "2", "3 old"]);
    let photos: Vec<(bool, i16, Option<String>)> = sqlx::query_as(
        "SELECT property_id = id('i', 2), position, caption FROM properties.photos \
         WHERE property_id IS NOT NULL ORDER BY position",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(photos, [(true, 1, Some("new".into())), (true, 2, None)]);
    // The logo of now, whose file is the one that exists, and the photo that already shows it.
    let logo: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws(' ', l.version, l.storage_key, p.status, p.logo_version) FROM properties.photo_logos l \
         JOIN properties.photos p ON p.workspace_id = l.workspace_id AND p.id = id('if', 2)",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(logo, ["2 photo-logos/new.png ready 2"]);
    // The developments are as they are now: no old price in force, nothing removed and no erased image is back.
    let developments: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws(' ', v.name, d.name, d.photos_version, \
         (SELECT string_agg(l.starts_on::text || '=' || coalesce(r.price_cents::text, '-'), ',' ORDER BY l.starts_on) \
          FROM properties.price_lists l LEFT JOIN properties.price_list_prices r ON r.price_list_id = l.id \
          WHERE l.development_id = d.id), \
         (SELECT count(*) FROM properties.price_list_changes c WHERE c.development_id = d.id), \
         (SELECT count(*) FROM properties.floor_plans f WHERE f.development_id = d.id AND f.deleted_at IS NULL), \
         (SELECT count(*) FROM properties.development_history h WHERE h.development_id = d.id)) \
         FROM properties.developments d JOIN properties.developers v ON v.id = d.developer_id ORDER BY d.name DESC",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(
        developments,
        [
            "new new 4 2026-01-01=150,2026-02-01=200 1 1 1",
            "new after 2 0 0 0",
        ]
    );
    // The units too: nobody anonymized is back in one, and a lost deal leaves its reservation.
    let units: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws(' ', u.number, u.sold_at IS NOT NULL, u.deleted_at IS NOT NULL, r.closed_as, \
         r.deal_id = id('d', 3), (SELECT count(*) FROM properties.unit_history h WHERE h.unit_id = u.id)) \
         FROM properties.units u JOIN properties.unit_reservations r ON r.unit_id = u.id ORDER BY u.number",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(units, ["101 f f 1", "102 t t sold t 1", "103 f f 0"]);
    let linked: Vec<bool> = sqlx::query_scalar(
        "SELECT unit_id IS NOT NULL FROM customers.deals WHERE id IN (id('d', 2), id('d', 3)) ORDER BY id = id('d', 3)",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(linked, [false, true]);
    let images: Vec<bool> = sqlx::query_scalar(
        "SELECT CASE batch_place WHEN 2 THEN development_id = id('dv', 1) \
         WHEN 3 THEN floor_plan_id = id('fp', 1) WHEN 5 THEN development_id = id('dv', 2) ELSE false END \
         FROM properties.photos WHERE property_id IS NULL",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(images, [true; 3]);
    let files: Vec<String> = sqlx::query_scalar(
        "SELECT storage_key FROM properties.development_files ORDER BY storage_key",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(files, ["development-files/2", "development-files/3"]);
    let documents: Vec<String> =
        sqlx::query_scalar("SELECT storage_key FROM properties.documents ORDER BY storage_key")
            .fetch_all(&restored)
            .await
            .unwrap();
    assert_eq!(documents, ["property-documents/2", "property-documents/3"]);
    let authorizations: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws(' ', given_to, version, coalesce(storage_key, '-'), nullif(file_name, 'new'), \
         (SELECT count(*) FROM properties.authorization_signers s WHERE s.authorization_id = a.id), \
         (SELECT count(*) FROM properties.authorization_events e WHERE e.authorization_id = a.id)) \
         FROM properties.authorizations a WHERE given_to <> 'merged' ORDER BY starts_on",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(
        authorizations,
        [
            "new 2 property-authorizations/2 1 2",
            "new 1 - 0 1",
            "emptied 2 property-authorizations/5.pdf Autorização assinada.pdf 1 0",
        ]
    );
    // The merge of 7 into 6 is undone, and each one gave what they had given at the backup.
    let signers: Vec<String> = sqlx::query_scalar(
        "SELECT concat(CASE authorization_id WHEN id('iz', 6) THEN 6 ELSE 7 END, ' by ', \
         CASE contact_id WHEN id('c', 6) THEN 6 WHEN id('c', 7) THEN 7 END) AS line \
         FROM properties.authorization_signers \
         WHERE authorization_id IN (id('iz', 6), id('iz', 7)) ORDER BY line",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(signers, ["6 by 7", "7 by 6", "7 by 7"]);
    // The one that no screen reaches.
    let id: Uuid = sqlx::query_scalar("SELECT id('iz', 3)")
        .fetch_one(&restored)
        .await
        .unwrap();
    run(&restored, &erase_authorization(&id.to_string())).await;
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.authorizations")
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(left, 4);
    let version: i64 = sqlx::query_scalar(
        "SELECT photos_version FROM properties.properties WHERE id = id('i', 2)",
    )
    .fetch_one(&restored)
    .await
    .unwrap();
    assert_eq!(version, 5);
    let requests: Vec<(String, bool)> = sqlx::query_as(
        "SELECT status, answered_at IS NULL FROM properties.side_requests ORDER BY created_at",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    let expected = [("accepted".to_string(), false), ("open".to_string(), true)];
    assert_eq!(requests, expected);
    // Whose it is follows what was agreed after the backup.
    let listing: Option<String> = sqlx::query_scalar(
        "SELECT belongs_to FROM properties.properties \
         WHERE id = id('i', 3) AND captor_member_id = id('m', 3)",
    )
    .fetch_one(&restored)
    .await
    .unwrap();
    assert_eq!(listing.as_deref(), Some("captor"));
    let left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM properties.departure_properties d JOIN properties.properties p \
         ON p.id = d.property_id AND p.transferred_at = d.left_at AND p.leaving_since IS NOT NULL",
    )
    .fetch_one(&restored)
    .await
    .unwrap();
    assert_eq!(left, 1);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn a_version_without_units_goes_on_and_lists_the_ones_that_were_lost(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/modules_backup.sql")).await;
    }
    run(
        &restored,
        "DROP TABLE properties.unit_history, properties.unit_reservations, properties.units, \
         properties.development_files; \
         ALTER TABLE customers.deals DROP COLUMN unit_id CASCADE",
    )
    .await;
    let lists = run(&restored, &KEEP.replace("imobflix_before", &current)).await;
    let lost = lists.iter().filter(|row| {
        row.try_get::<String, _>("lost")
            .is_ok_and(|lost| lost == "unit of a development that was lost")
    });
    assert_eq!(lost.count(), 2);
    let developments: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.developments")
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(developments, 1);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn going_back_puts_nothing_again_on_a_site_and_frees_no_address(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/modules_backup.sql")).await;
        run(database, include_str!("restore/sites_backup.sql")).await;
    }
    run(&pool, include_str!("restore/modules_after.sql")).await;
    run(&pool, include_str!("restore/sites_after.sql")).await;
    let lines = async |sql: &'static str| -> Vec<String> {
        sqlx::query_scalar(sql).fetch_all(&restored).await.unwrap()
    };
    let sites = "SELECT concat_ws(' ', s.is_on, s.off_reason, s.headline, a.address, a.is_current) FROM sites.sites s \
                 JOIN sites.addresses a ON a.site_id = s.id ORDER BY a.created_at";

    // Without the current database, nobody knows which one was turned off.
    run(&restored, close_what_nobody_can_check()).await;
    assert_eq!(lines(sites).await, ["f restore endereco-um t"]);
    let looks = "SELECT look::text FROM sites.sites WHERE look IS NOT NULL UNION ALL SELECT name FROM sites.templates";
    assert_eq!(lines(looks).await, ["Antigo"]);
    run(
        &restored,
        "UPDATE sites.sites SET is_on = true, turned_on_at = now(), off_reason = NULL, version = 1",
    )
    .await;

    // Every run of the guide is a new `psql`, and here the connection may be the same.
    let keep = format!(
        "{}; DISCARD TEMP",
        KEEP.replace("imobflix_before", &current)
    );
    let lists = run(&restored, &keep).await;

    let lost = lists.iter().filter(|row| {
        row.try_get::<String, _>("lost")
            .is_ok_and(|lost| lost == "site that was lost, whose addresses are to be reserved")
    });
    assert_eq!(lost.count(), 1);
    assert_eq!(
        lines(sites).await,
        ["f broker new endereco-um f", "f broker new endereco-dois t"]
    );
    assert_eq!(lines(looks).await, [r#"{"format": 1}"#, "Novo"]);
    let untold = "SELECT workspace_id::text FROM customers.site_lead_notices WHERE waiting_since IS NOT NULL";
    assert!(
        lines(untold).await.is_empty(),
        "a request already told is not told again"
    );
    let retired = "SELECT encode(address_hash, 'hex') FROM sites.retired_addresses ORDER BY 1";
    assert_eq!(lines(retired).await, ["01", "02"]);

    // As the guide: every address of before, and only the ones of the lost account are reserved.
    let before: Vec<String> = sqlx::query_scalar("SELECT address FROM sites.addresses")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(before.len(), 3);
    let reserve = async |addresses: String| {
        crate::erase_site::reserve(&addresses, &restored, &super::sites::encryption()).await
    };
    for wrong in ["", "endereco-nove\nSem_Dono"] {
        let refused = reserve(wrong.into()).await.unwrap_err();
        assert!(refused.starts_with("nothing changed"), "{refused}");
    }
    assert_eq!(lines(retired).await, ["01", "02"]);
    for expected in ["RESERVED: 1 ", "RESERVED: 0 "] {
        let said = reserve(before.join("\n")).await.unwrap();
        assert!(said.starts_with(expected), "{said}");
    }
    assert_eq!(lines(retired).await.len(), 3);
    assert_eq!(lines(sites).await.len(), 2);
    // 3 shows the price of the backup, as the property, and its broker checks it again. So does 2, whose state changed.
    let listings = "SELECT concat_ws(' ', code_number, title, is_chosen, is_checked, sale_price_cents, district, \
                    highlight_position, (SELECT count(*) FROM properties.site_listing_photos f \
                    WHERE f.property_id = l.property_id)) FROM properties.site_listings l ORDER BY code_number";
    assert_eq!(
        lines(listings).await,
        ["2 new f f 100 Bairro 1", "3 new t f 100 Bairro 1 0"]
    );

    // What is on now goes on: nothing of it was lost, and the broker has nothing to check.
    run(
        &pool,
        "UPDATE sites.sites SET is_on = true, turned_on_at = now(), off_reason = NULL",
    )
    .await;
    run(&restored, &keep).await;
    assert_eq!(
        lines(sites).await,
        ["t new endereco-um f", "t new endereco-dois t"]
    );

    // The address on a card would be of anybody.
    run(&restored, "DROP SCHEMA sites CASCADE").await;
    for clean in ["SELECT 1", "DELETE FROM sites.addresses"] {
        run(&pool, clean).await;
        let refused = super::account_closure::run(&restored, keep.clone()).await;
        let refused = refused.unwrap_err();
        assert!(refused.contains("has the address of a site"), "{refused}");
    }
    run(&pool, "DELETE FROM sites.retired_addresses").await;
    run(&restored, &keep).await;
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn a_version_without_developments_or_sides_goes_on_only_without_agencies(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/modules_backup.sql")).await;
    }
    run(
        &restored,
        "ALTER TABLE properties.properties DROP COLUMN belongs_to CASCADE, DROP COLUMN captor_member_id CASCADE; \
         DELETE FROM properties.photos WHERE property_id IS NULL; \
         ALTER TABLE properties.photos DROP COLUMN development_id CASCADE, DROP COLUMN floor_plan_id CASCADE; \
         DROP TABLE properties.unit_history, properties.unit_reservations, properties.units, \
         properties.development_files, properties.development_history, properties.price_list_changes, \
         properties.price_list_prices, \
         properties.price_lists, properties.floor_plans, properties.developments, properties.developers, \
         properties.side_requests",
    )
    .await;
    // Every property is of an individual account: there is no side to lose.
    run(
        &pool,
        "UPDATE properties.properties SET belongs_to = NULL, captor_member_id = NULL",
    )
    .await;
    let lists = run(&restored, &KEEP.replace("imobflix_before", &current)).await;
    let lost = lists.iter().filter(|row| {
        row.try_get::<String, _>("lost")
            .is_ok_and(|lost| lost == "development that was lost")
    });
    assert_eq!(lost.count(), 1);
    let photos: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.photos")
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(photos, 2);

    // Without the side of a property, who may not see its owner would see them.
    run(
        &pool,
        "UPDATE properties.properties SET belongs_to = 'agency' WHERE id = id('i', 3)",
    )
    .await;
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(
        KEEP.replace("imobflix_before", &current),
    ))
    .execute(&restored)
    .await
    .unwrap_err();
    assert!(
        refused.to_string().contains("an agency has properties"),
        "{refused}"
    );
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn a_version_without_logos_makes_again_only_the_photos_that_had_one(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/modules_backup.sql")).await;
        run(
            database,
            "UPDATE properties.photos SET status = 'ready', version_widths = '{320}', version_heights = '{200}' \
             WHERE property_id IS NOT NULL",
        )
        .await;
    }
    run(
        &pool,
        "UPDATE properties.photos SET logo_version = 1 WHERE id = id('if', 2)",
    )
    .await;
    run(
        &restored,
        "DROP TABLE properties.photo_logos; ALTER TABLE properties.photos DROP COLUMN logo_version CASCADE, \
         DROP COLUMN logo_started CASCADE, DROP COLUMN logo_ended CASCADE",
    )
    .await;
    run(&restored, &KEEP.replace("imobflix_before", &current)).await;
    let photos: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws(' ', status, cardinality(version_widths)) FROM properties.photos \
         WHERE property_id IS NOT NULL ORDER BY position",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(photos, ["ready 1", "preparing 0"]);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn a_version_without_departures_of_properties_goes_on_only_while_none_left(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/modules_backup.sql")).await;
    }
    run(
        &restored,
        "ALTER TABLE properties.properties DROP COLUMN leaving_since CASCADE, DROP COLUMN transferred_at CASCADE; \
         DROP TABLE properties.departure_properties, properties.departure_losses, properties.departure_package_people, \
         properties.departure_package_files, properties.departure_package_rentals, \
         properties.departure_packages, properties.arrivals; \
         ALTER TABLE properties.history DROP COLUMN has_arrived CASCADE; \
         ALTER TABLE properties.price_changes DROP COLUMN has_arrived CASCADE",
    )
    .await;
    let keep = KEEP.replace("imobflix_before", &current);
    run(&restored, &keep).await;
    run(
        &pool,
        "UPDATE properties.properties SET belongs_to = 'captor', captor_member_id = id('m', 3), \
         leaving_since = now() WHERE id = id('i', 3)",
    )
    .await;
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(keep))
        .execute(&restored)
        .await
        .unwrap_err();
    assert!(
        refused.to_string().contains("a property left an agency"),
        "{refused}"
    );

    // A copy may be the only one, whatever the version.
    run(
        &pool,
        "INSERT INTO properties.departure_packages (id, workspace_id, departure_id, property_id, content, checked_at) \
         VALUES (id('pp', 1), id('a', 1), id('dp', 1), id('i', 3), 'sealed', now()); \
         UPDATE properties.properties SET leaving_since = NULL WHERE id = id('i', 3)",
    )
    .await;
    // The refusal left its transaction open in the connection.
    let again = format!("ROLLBACK; {}", KEEP.replace("imobflix_before", &current));
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(again))
        .execute(&restored)
        .await
        .unwrap_err();
    assert!(
        refused.to_string().contains("properties were copied"),
        "{refused}"
    );
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn the_guide_counts_the_properties_on_the_wrong_kind_of_account(pool: PgPool) {
    migrate(&pool).await.unwrap();
    run(&pool, include_str!("restore/backup.sql")).await;
    run(&pool, include_str!("restore/modules_backup.sql")).await;
    run(
        &pool,
        "UPDATE properties.properties SET belongs_to = 'agency'; \
         INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         VALUES (id('a', 90), 'Conta Inventada', 'individual', 'cnpj', '11444777000161', now(), now()); \
         INSERT INTO properties.properties (id, workspace_id, action_id, code_number, registered_by_member_id, purpose, \
         category, status, title, title_is_manual, sale_price_cents, guarantees, state, city, district, reference_points, \
         version, created_at, updated_at) \
         SELECT id('i', 90), id('a', 90), id('ia', 90), 1, id('m', 90), 'sale', 'house', 'available', 'x', true, \
         100, '{}', 'GO', 'Cidade', 'Bairro', '{}', 1, now(), now()",
    )
    .await;
    let start = DEPLOY
        .find("SELECT count(*) FROM properties.properties p JOIN auth.workspaces")
        .unwrap();
    let query = &DEPLOY[start..start + DEPLOY[start..].find('"').unwrap()];
    for (change, expected) in [
        ("SELECT 1", 0_i64),
        (
            "UPDATE properties.properties SET belongs_to = NULL, deleted_at = now(), \
             removed_by_member_id = id('m', 1) WHERE id = id('i', 4); \
             UPDATE properties.properties SET belongs_to = 'agency' WHERE id = id('i', 90)",
            2,
        ),
    ] {
        run(&pool, change).await;
        let wrong: i64 = sqlx::query_scalar(query).fetch_one(&pool).await.unwrap();
        assert_eq!(wrong, expected, "{change}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_property_registered_after_going_back_never_takes_a_code_already_used(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let ana = Person::ana(&pool).await;
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    // The backup has the account and no property yet.
    for table in ["auth.users", "auth.workspaces", "auth.members"] {
        let row: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT to_jsonb(t)::text FROM {table} t"
        )))
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO {table} SELECT * FROM jsonb_populate_record(NULL::{table}, $1::jsonb)"
        )))
        .bind(row)
        .execute(&restored)
        .await
        .unwrap();
    }
    let register = async |database: &PgPool| {
        let router = router(database.clone());
        let session = ana.sign_in(&router).await;
        let body = super::properties::body();
        let (status, answer) = call(&router, &session, "POST", "/api/properties", body).await;
        assert_eq!(status, 201, "{answer}");
    };
    register(&pool).await;
    register(&pool).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;
    register(&restored).await;

    let codes: Vec<i32> = sqlx::query_scalar("SELECT code_number FROM properties.properties")
        .fetch_all(&restored)
        .await
        .unwrap();
    assert_eq!(codes, [3]);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name} WITH (FORCE)")).await;
}

/// A contest made after the backup is lost. Nothing may be erased because of that: who left is asked again.
#[sqlx::test(migrations = false)]
async fn a_lost_contest_of_who_left_is_asked_again(pool: PgPool) {
    migrate(&pool).await.unwrap();
    run(&pool, include_str!("restore/backup.sql")).await;
    run(&pool, include_str!("restore/after.sql")).await;
    run(
        &pool,
        "UPDATE customers.departure_requests SET answer_until = current_date - 20, told_at = now(), tell_attempts = 3 \
         WHERE id = id('r', 2); \
         INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, recorded_by_member_id, \
         recorded_by_user_id, created_at, answer_until, answer, answered_at, erasure_request_id) \
         SELECT id('r', n), workspace_id, departure_id, CASE n WHEN 4 THEN id('c', 9) ELSE gen_random_uuid() END, kind, \
         recorded_by_member_id, recorded_by_user_id, created_at, answer_until, 'done', now(), gen_random_uuid() \
         FROM customers.departure_requests, generate_series(4, 5) n WHERE id = id('r', 3)",
    )
    .await;
    run(&pool, close_what_nobody_can_check()).await;
    let requests: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws(' ', r.n, coalesce(answer, 'waits'), answer_until - current_date, \
         num_nonnulls(told_at, answer_at_most) + tell_attempts, customer_name IS NULL) \
         FROM generate_series(1, 5) r (n) JOIN customers.departure_requests ON id = id('r', r.n) ORDER BY r.n",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    // 3 was open in the agency before leaving, and so were 4, who already left, and 5, who is still there.
    assert_eq!(
        requests,
        [
            "1 contested 10 0 t",
            "2 waits 10 0 f",
            "3 cancelled -20 2 t",
            "4 done -20 0 t",
            "5 cancelled -20 0 t",
        ]
    );
    let live: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM customers.departure_losses WHERE ended_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(live, 0, "one undone since the backup would hold again");
    let confirmed: i64 = sqlx::query_scalar("SELECT count(*) FROM customers.confirmed_erasures")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(confirmed, 0);
}

/// The same addresses as in the test of `Email` in `auth`: with another `email_normalized`, the person never signs in again.
#[sqlx::test(migrations = false)]
async fn the_guide_gives_a_locked_person_their_email_back_once(pool: PgPool) {
    migrate(&pool).await.unwrap();
    run(&pool, include_str!("restore/backup.sql")).await;
    let start = GUIDE
        .find("UPDATE auth.users\n   SET email = :'email'")
        .unwrap();
    let command = &GUIDE[start..start + GUIDE[start..].find("\nSQL").unwrap()];
    let id: Uuid = sqlx::query_scalar("SELECT id FROM auth.users ORDER BY id LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let give = async |email: &str| {
        let command = command
            .replace("<id>", &id.to_string())
            .replace(":'email'", &format!("'{}'", email.replace('\'', "''")));
        run(&pool, &command).await.len()
    };
    for (email, normalized) in [
        ("Ana.Silva+x@gmail.com", "anasilva@gmail.com"),
        ("ANASILVA@GoogleMail.com", "anasilva@gmail.com"),
        ("Ana.Silva+x@Example.com", "ana.silva+x@example.com"),
        ("o'neil$(x)@example.com", "o'neil$(x)@example.com"),
    ] {
        lock(&pool).await;
        for incomplete in ["", "ana", "ana@example"] {
            assert_eq!(give(incomplete).await, 0, "{incomplete}");
        }
        assert_eq!(give(email).await, 1, "{email}");
        let saved: (String, String) =
            sqlx::query_as("SELECT email, email_normalized FROM auth.users WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(saved, (email.to_string(), normalized.to_string()));
        assert_eq!(give("another@example.com").await, 0, "only a locked one");
    }
}

/// The command of the guide that locks every login.
async fn lock(pool: &PgPool) {
    let start = GUIDE
        .find("UPDATE auth.users\n   SET email = 'locked-'")
        .unwrap();
    let end = start + GUIDE[start..].find("\nCOMMIT;").unwrap();
    run(pool, &GUIDE[start..end]).await;
}

#[test]
fn both_guides_close_what_nobody_can_check_with_the_same_command() {
    let section = BACKUP.find("### Requests to erase and the chat").unwrap();
    assert_eq!(command_of(GUIDE), command_of(&BACKUP[section..]));
}

#[sqlx::test(migrations = false)]
async fn a_version_that_would_open_a_suspended_account_is_refused(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    run(&pool, include_str!("restore/backup.sql")).await;
    let keep = KEEP.replace("imobflix_before", &current);
    let (name, restored) = restored_database(&pool).await;
    run(&restored, include_str!("restore/backup.sql")).await;
    run(&pool, SUSPEND).await;
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(keep.clone()))
        .execute(&restored)
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("is suspended"), "{refused}");

    // The way out of the guide, in the database put aside.
    let lift = "UPDATE auth.workspaces SET suspended_at = NULL WHERE suspended_at IS NOT NULL";
    assert_eq!(
        GUIDE
            .matches(&format!(
                "-d imobflix_before -v ON_ERROR_STOP=1 -c \"{lift}\""
            ))
            .count(),
        1
    );
    run(&pool, lift).await;
    run(&restored, &keep).await;
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// 1 is barred, 2 was checked by somebody who signed up since, and 3 left the team.
const CRECI_CHECKS: &str = "INSERT INTO auth.creci_checks (user_id, full_name, professional_name, document_type, document, \
     creci_number, creci_state, creci_type, decision, reason, source, decided_at, decided_by_user_id, check_again_on, barred_at, \
     version, created_at, updated_at) VALUES \
     (id('u', 1), 'Pessoa 1', 'Pessoa 1', 'cpf', '11111111111', '00001', 'GO', 'individual', 'suspended', 'reported', NULL, now(), \
     id('u', 3), NULL, now(), 1, now(), now()), \
     (id('u', 2), 'Pessoa 2', 'Pessoa 2', 'cpf', '22222222222', '00002', 'GO', 'individual', 'approved', NULL, 'council_search', now(), \
     id('u', 8), current_date, NULL, 1, now(), now()); \
     INSERT INTO auth.creci_check_events (id, user_id, team_user_id, event, creci_number, creci_state, session_id, occurred_at) \
     VALUES (id('ce', 1), id('u', 1), id('u', 8), 'card_opened', '00001', 'GO', id('s', 8), now()); \
     INSERT INTO auth.creci_case_views VALUES (id('cv', 1), id('u', 1), id('u', 8), 'case', id('s', 8), now()), \
     (id('cv', 2), NULL, id('u', 8), 'search', id('s', 8), now()); \
     INSERT INTO auth.platform_entries VALUES (id('pe', 1), id('u', 3), id('s', 3), now(), now() + interval '4 hours'); \
     UPDATE auth.platform_members SET removed_at = now()";

#[sqlx::test(migrations = false)]
async fn going_back_gives_nobody_the_team_again_and_keeps_who_is_barred(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        let of_the_team = "INSERT INTO auth.platform_members VALUES (id('pm', 3), id('u', 3), id('t', 3), now(), NULL)";
        run(database, of_the_team).await;
    }
    run(&pool, CRECI_CHECKS).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let rows = async |database: &PgPool| -> Vec<String> {
        sqlx::query_scalar(
            "SELECT line FROM (SELECT 'member ' || t::text AS line FROM auth.platform_members t \
             UNION ALL SELECT 'entry ' || t::text FROM auth.platform_entries t \
             UNION ALL SELECT 'check ' || t::text FROM auth.creci_checks t \
             UNION ALL SELECT 'view ' || t::text FROM auth.creci_case_views t \
             UNION ALL SELECT 'event ' || t::text FROM auth.creci_check_events t) kept ORDER BY line",
        )
        .fetch_all(database)
        .await
        .unwrap()
    };
    let kept = rows(&restored).await;
    assert_eq!(kept.len(), 7);
    assert_eq!(kept, rows(&pool).await);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn a_version_that_would_forget_who_is_barred_is_refused(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    run(&pool, include_str!("restore/backup.sql")).await;
    let keep = KEEP.replace("imobflix_before", &current);
    let (name, restored) = restored_database(&pool).await;
    run(&restored, include_str!("restore/backup.sql")).await;
    run(&pool, CRECI_CHECKS).await;
    // What step 1 of the guide shows.
    let (_, list) = GUIDE
        .split_once("-d imobflix_before -c \"SELECT c.user_id, c.barred_at ")
        .unwrap();
    let (list, _) = list.split_once('"').unwrap();
    let list = format!("SELECT array_agg(c.user_id = id('u', 2)) {list}");
    let barred = async || -> Option<Vec<bool>> {
        sqlx::query_scalar(sqlx::AssertSqlSafe(list.clone()))
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    // First by our team, and then 2, who was approved and changed the number.
    for change in [
        "UPDATE auth.creci_checks SET decided_at = decided_at",
        "DELETE FROM auth.creci_checks WHERE user_id = id('u', 1); \
         INSERT INTO auth.broker_profiles (user_id, full_name, professional_name, document_type, document, creci_number, creci_state, \
         creci_type, created_at, updated_at) VALUES (id('u', 2), 'Pessoa 2', 'Pessoa 2', 'cpf', '22222222222', '00003', 'GO', \
         'individual', now(), now())",
    ] {
        run(&pool, change).await;
        let refused = super::account_closure::run(&restored, keep.clone()).await;
        let refused = refused.unwrap_err();
        assert!(refused.contains("a CRECI is barred"), "{refused}");
    }
    assert_eq!(barred().await, Some(vec![true]));
    let back = "UPDATE auth.broker_profiles SET creci_number = '00002' WHERE user_id = id('u', 2)";
    run(&pool, back).await;
    assert_eq!(barred().await, None);

    // The way out of the guide, in the database put aside.
    let forget = "DELETE FROM auth.creci_checks";
    assert_eq!(
        GUIDE
            .matches(&format!(
                "-d imobflix_before -v ON_ERROR_STOP=1 -c \"{forget}\""
            ))
            .count(),
        1
    );
    run(&pool, forget).await;
    run(&restored, &keep).await;
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// The site was on a version from before the checks, and the backup is from one that has them.
#[sqlx::test(migrations = false)]
async fn a_backup_with_checks_is_not_emptied_by_a_site_that_has_no_place_for_them(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let keep = KEEP.replace("imobflix_before", &current);
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
    }
    run(&restored, CRECI_CHECKS).await;
    run(
        &pool,
        "DROP TABLE auth.creci_check_events, auth.creci_checks",
    )
    .await;

    let refused = super::account_closure::run(&restored, keep.clone()).await;
    let refused = refused.unwrap_err();
    assert!(refused.contains("the backup has CRECI checks"), "{refused}");
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM auth.creci_checks")
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(kept, 2);

    run(&restored, "DELETE FROM auth.creci_checks").await;
    run(&restored, &keep).await;
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// It was sent after the backup, so it is lost like any other, and its row fits no column of the old version.
#[sqlx::test(migrations = false)]
async fn a_version_without_invitations_to_create_an_account_loses_only_them(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    run(&pool, include_str!("restore/backup.sql")).await;
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    run(
        &restored,
        "ALTER TABLE auth.invitations DROP CONSTRAINT invitations_accepted_role_check, ALTER COLUMN role SET NOT NULL",
    )
    .await;
    run(&restored, include_str!("restore/backup.sql")).await;
    run(
        &pool,
        "INSERT INTO auth.invitations (id, workspace_id, email, email_normalized, token_hash, invited_by, expires_at, created_at, updated_at) \
         VALUES (id('i', 2), id('a', 1), 'y@example.com', 'y@example.com', 'u', id('u', 1), now() + interval '7 days', now(), now())",
    )
    .await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let kept: Vec<(String, bool)> =
        sqlx::query_as("SELECT role, deleted_at IS NULL FROM auth.invitations")
            .fetch_all(&restored)
            .await
            .unwrap();
    assert_eq!(kept, [("broker".to_string(), true)]);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// Of the five partners of the backup, only the first is still the same. A version without them has none to list.
#[sqlx::test(migrations = false)]
async fn a_partner_taken_out_after_the_backup_is_listed_to_be_taken_out_again(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let commissions = "INSERT INTO finance.commissions (id, workspace_id, deal_id, closing_id, closed_on, \
             sale_value_cents, fee_cents, fee_percentage, status, book_id, amount_cents, reviewed_at, version) \
         SELECT id('fc', n), id('a', 1), id('fd', n), id('fe', n), '2026-12-22', 100000, 10000, 10, 'confirmed', \
             id('o', 1), 10000, now(), 2 FROM generate_series(1, 5) n";
    let partners = "UPDATE finance.commissions SET partner_name = 'Corretora Inventada', \
         partner_creci = '12345', partner_creci_state = 'GO', partner_share_cents = 4000";
    let after = "UPDATE finance.commissions SET partner_name = NULL, partner_creci = NULL, \
             partner_creci_state = NULL, partner_share_cents = NULL WHERE id = id('fc', 2); \
         UPDATE finance.commissions SET partner_name = 'Outra Corretora' WHERE id = id('fc', 3); \
         UPDATE finance.commissions SET partner_creci = '54321' WHERE id = id('fc', 4); \
         UPDATE finance.commissions SET partner_creci_state = 'SP' WHERE id = id('fc', 5)";
    let label = "commission with a partner taken out or changed after the backup";
    let expected: [(bool, &[i32]); 2] = [(true, &[2, 3, 4, 5]), (false, &[])];
    run(&pool, include_str!("restore/backup.sql")).await;
    run(&pool, commissions).await;
    run(&pool, partners).await;
    run(&pool, after).await;
    for (has_partners, numbers) in expected {
        let (name, restored) = empty_database(&pool).await;
        migrate(&restored).await.unwrap();
        run(&restored, include_str!("restore/backup.sql")).await;
        run(&restored, commissions).await;
        let change = if has_partners {
            partners
        } else {
            "ALTER TABLE finance.commissions DROP COLUMN partner_name, DROP COLUMN partner_creci, \
             DROP COLUMN partner_creci_state, DROP COLUMN partner_percentage, DROP COLUMN partner_share_cents, \
             DROP COLUMN partner_planned_on"
        };
        run(&restored, change).await;
        let rows = keep_from(&pool, &restored).await;
        let mut listed: Vec<Uuid> = rows
            .iter()
            .filter(|row| {
                row.try_get::<String, _>("lost")
                    .is_ok_and(|lost| lost == label)
            })
            .map(|row| row.get("id"))
            .collect();
        listed.sort();
        let mut again: Vec<Uuid> = sqlx::query_scalar("SELECT id('fc', n) FROM unnest($1) n")
            .bind(numbers)
            .fetch_all(&pool)
            .await
            .unwrap();
        again.sort();
        assert_eq!(listed, again, "with partners in the backup: {has_partners}");
        restored.close().await;
        run(&pool, &format!("DROP DATABASE {name}")).await;
    }
}

#[sqlx::test(migrations = false)]
async fn a_version_without_departures_is_refused_only_after_someone_left(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    run(&pool, include_str!("restore/backup.sql")).await;
    let keep = KEEP.replace("imobflix_before", &current);
    let (name, restored) = restored_database(&pool).await;
    let tables = "DROP TABLE customers.departure_losses, customers.broker_requests, customers.departure_requests, customers.departure_contests, customers.departure_commissions, customers.departure_settlements, \
                  customers.arrivals, customers.departure_wait_emails, customers.departure_package_files, customers.departure_package_fields, \
                  customers.departure_package_deals, customers.departure_packages, \
                  customers.departure_referrals, customers.departure_follow_ups, customers.departure_files, customers.departure_fields, \
                  customers.departure_deals, customers.departure_contacts, customers.departures";
    run(&restored, tables).await;
    run(&restored, include_str!("restore/backup.sql")).await;
    run(&restored, &keep).await;

    run(&pool, include_str!("restore/after.sql")).await;
    let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(keep))
        .execute(&restored)
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("already left"), "{refused}");
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// The last migration of the customers before each of these tables: some of the others have fewer columns there.
const BEFORE_DEPARTURE_REQUESTS: i64 = 20261226100700;
const BEFORE_BROKER_REQUESTS: i64 = 20261226101000;
const BEFORE_REFERRALS: i64 = 20261229150000;
const BEFORE_REFERRAL_AUTHORS: i64 = 20261229160100;
/// The same, of the properties.
const BEFORE_PROPERTY_REFERRALS: i64 = 20261231220000;

async fn migrate_customers_to(pool: &PgPool, version: i64) {
    shared_kernel::migrate(pool).await.unwrap();
    audit::migrate(pool).await.unwrap();
    auth::migrate(pool).await.unwrap();
    billing::migrate(pool).await.unwrap();
    let mut customers = sqlx::migrate!("../crates/customers/migrations");
    customers.create_schema("customers");
    customers.dangerous_set_table_name("customers._sqlx_migrations");
    customers.run_to(version, pool).await.unwrap();
    finance::migrate(pool).await.unwrap();
    assistant::migrate(pool).await.unwrap();
    migrate_properties_to(pool, 20261225110000).await;
}

async fn migrate_properties_to(pool: &PgPool, version: i64) {
    let mut properties = sqlx::migrate!("../crates/properties/migrations");
    properties.create_schema("properties");
    properties.dangerous_set_table_name("properties._sqlx_migrations");
    properties.run_to(version, pool).await.unwrap();
}

/// Empties the columns that a version from before them refuses to lose.
const SAYS_NOTHING_NEW: &str = "UPDATE customers.departure_contacts SET original_erased_at = NULL, document_hash = NULL; \
     UPDATE customers.erasure_requests SET departed_at = NULL, agreed_at = NULL";

/// Going back to a version without `table` is refused while a request to erase is there, whatever its answer.
async fn refuses_to_lose_a_request_to_erase(pool: PgPool, table: &str, version: i64) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let keep = KEEP.replace("imobflix_before", &current);
    let (name, restored) = empty_database(&pool).await;
    migrate_customers_to(&restored, version).await;
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
    }
    run(&pool, include_str!("restore/after.sql")).await;
    run(&pool, SAYS_NOTHING_NEW).await;
    if table == "departure_requests" {
        run(&pool, "DELETE FROM customers.broker_requests").await;
    }
    run(
        &pool,
        &format!("DELETE FROM customers.{table} WHERE contact_id <> id('c', 12)"),
    )
    .await;
    run(
        &pool,
        "INSERT INTO customers.owner_notices (id, workspace_id, member_id, contact_id, kind, fields, occurred_at) \
         VALUES (id('n', 3), id('a', 1), id('m', 3), id('c', 5), 'customer_request', '{}', now())",
    )
    .await;

    let notices = "SELECT id FROM customers.owner_notices ORDER BY id";
    let before: Vec<Uuid> = sqlx::query_scalar(notices)
        .fetch_all(&restored)
        .await
        .unwrap();
    let done = format!(
        "UPDATE customers.{table} SET answer = 'done', answered_at = now(), customer_name = NULL"
    );
    for answer in ["SELECT 1", &done] {
        run(&pool, answer).await;
        let mut connection = restored.acquire().await.unwrap().detach();
        let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(keep.clone()))
            .execute(&mut connection)
            .await
            .unwrap_err();
        drop(connection);
        assert!(
            refused.to_string().contains(&format!("customers.{table}")),
            "{refused}"
        );
        let after: Vec<Uuid> = sqlx::query_scalar(notices)
            .fetch_all(&restored)
            .await
            .unwrap();
        assert_eq!(after, before);
    }

    // A correction is lost, and the guide says so.
    run(
        &pool,
        &format!("UPDATE customers.{table} SET kind = 'correction'"),
    )
    .await;
    run(&restored, &keep).await;
    let kept: Vec<String> =
        sqlx::query_scalar("SELECT kind FROM customers.owner_notices ORDER BY kind")
            .fetch_all(&restored)
            .await
            .unwrap();
    assert_eq!(kept, ["contact_edited", "deal_moved"]);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn a_version_without_departure_requests_is_refused_after_one_to_erase(pool: PgPool) {
    refuses_to_lose_a_request_to_erase(pool, "departure_requests", BEFORE_DEPARTURE_REQUESTS).await;
}

#[sqlx::test(migrations = false)]
async fn a_version_without_broker_requests_is_refused_after_one_to_erase(pool: PgPool) {
    refuses_to_lose_a_request_to_erase(pool, "broker_requests", BEFORE_BROKER_REQUESTS).await;
}

#[sqlx::test(migrations = false)]
async fn a_version_with_fewer_columns_is_refused_only_when_one_of_them_says_something(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let keep = KEEP.replace("imobflix_before", &current);
    let (name, restored) = empty_database(&pool).await;
    migrate_customers_to(&restored, BEFORE_DEPARTURE_REQUESTS).await;
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
    }
    run(&pool, include_str!("restore/after.sql")).await;
    let empty = SAYS_NOTHING_NEW;
    run(&pool, empty).await;
    run(
        &pool,
        "DELETE FROM customers.departure_requests; DELETE FROM customers.broker_requests",
    )
    .await;

    for (column, fill) in [
        (
            "erasure_requests.departed_at",
            "UPDATE customers.erasure_requests SET departed_at = now()",
        ),
        (
            "erasure_requests.agreed_at",
            "UPDATE customers.erasure_requests SET agreed_at = now()",
        ),
        (
            "departure_contacts.original_erased_at",
            "UPDATE customers.departure_contacts SET original_erased_at = now() WHERE left_at IS NOT NULL",
        ),
        (
            "departure_contacts.document_hash",
            "ALTER TABLE customers.departure_contacts DROP CONSTRAINT departure_contacts_hash_after_the_term; \
             UPDATE customers.departure_contacts SET document_hash = '\\x09'",
        ),
    ] {
        run(&pool, fill).await;
        let mut connection = restored.acquire().await.unwrap().detach();
        let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(keep.clone()))
            .execute(&mut connection)
            .await
            .unwrap_err();
        drop(connection);
        assert!(refused.to_string().contains(column), "{refused}");
        run(&pool, empty).await;
    }

    run(&restored, &keep).await;

    let kept = async |database: &PgPool| -> Vec<String> {
        sqlx::query_scalar(
            "SELECT line FROM (SELECT concat_ws(' ', 'request', id, status, contested_at) AS line FROM customers.erasure_requests \
             WHERE contact_id IN (SELECT id('c', n) FROM generate_series(1, 9) n) \
             UNION ALL SELECT concat_ws(' ', 'left', departure_id, contact_id, left_at) FROM customers.departure_contacts \
             WHERE contact_id IN (SELECT id('c', n) FROM generate_series(1, 9) n)) kept ORDER BY line",
        )
        .fetch_all(database)
        .await
        .unwrap()
    };
    let lines = kept(&restored).await;
    assert!(lines.iter().any(|line| line.starts_with("request")));
    assert!(lines.iter().any(|line| line.starts_with("left")));
    assert_eq!(lines, kept(&pool).await);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// Every request to erase is on the list, and the ones to change who brought a customer only when lost.
async fn check_requests(restored: &PgPool, rows: &[&sqlx::postgres::PgRow], has_t5_tables: bool) {
    let columns: Vec<&str> = rows[0]
        .columns()
        .iter()
        .map(|column| column.name())
        .collect();
    assert_eq!(
        columns,
        [
            "request",
            "result",
            "status",
            "written_request",
            "account",
            "customer",
            "asked_by",
            "asked_at"
        ]
    );
    let [account, customer, admin, broker]: [Uuid; 4] =
        sqlx::query_as::<_, (Uuid, Uuid, Uuid, Uuid)>(
            "SELECT id('a', 1), id('c', 5), id('m', 1), id('m', 3)",
        )
        .fetch_one(restored)
        .await
        .unwrap()
        .into();
    let mut listed: Vec<(String, String, String, String, Uuid)> = rows
        .iter()
        .map(|row| {
            assert_eq!(row.get::<Uuid, _>("account"), account);
            assert_eq!(row.get::<Uuid, _>("customer"), customer);
            assert!(row.get::<Option<OffsetDateTime>, _>("asked_at").is_some());
            (
                row.get("request"),
                row.get("result"),
                row.get("status"),
                row.get("written_request"),
                row.get("asked_by"),
            )
        })
        .collect();
    listed.sort();
    let result = if has_t5_tables { "kept" } else { "lost" };
    let mut expected = vec![
        ("erase rg", result, "open", "no", admin),
        ("erase the customer", result, "applied", "yes", admin),
        ("erase the customer", result, "open", "no", admin),
    ];
    if !has_t5_tables {
        expected.insert(0, ("customer to the agency", "lost", "open", "no", admin));
        expected.insert(
            1,
            ("customer to the agency", "lost", "refused", "no", broker),
        );
    }
    let expected: Vec<_> = expected
        .into_iter()
        .map(|row| {
            (
                row.0.into(),
                row.1.into(),
                row.2.into(),
                row.3.into(),
                row.4,
            )
        })
        .collect();
    assert_eq!(listed, expected);
}

async fn go_back(pool: &PgPool, current: &str, has_t5_tables: bool) {
    let (name, restored) = restored_database(pool).await;
    if !has_t5_tables {
        let tables = "DROP TABLE customers.hold_facts, customers.ownership_requests, \
                      customers.owner_notices, customers.owner_notice_emails, \
                      customers.erasure_closings, customers.erasure_requests, \
                      customers.erasure_request_emails, customers.confirmed_erasures";
        run(&restored, tables).await;
    }
    run(&restored, include_str!("restore/backup.sql")).await;

    let lists = run(&restored, &KEEP.replace("imobflix_before", current)).await;
    let (lost, requests): (Vec<_>, Vec<_>) = lists
        .iter()
        .partition(|row| row.try_get::<String, _>("lost").is_ok());
    let mut lost: Vec<String> = lost.iter().map(|row| row.get("lost")).collect();
    check_requests(&restored, &requests, has_t5_tables).await;
    lost.sort();
    lost.dedup();
    let wrong = run(&restored, include_str!("restore/expected.sql")).await;
    let wrong: Vec<String> = wrong.iter().map(|row| row.get("what")).collect();
    if has_t5_tables {
        let confirmed: i64 =
            sqlx::query_scalar("SELECT count(*) FROM customers.confirmed_erasures")
                .fetch_one(&restored)
                .await
                .unwrap();
        assert_eq!(
            confirmed, 0,
            "what leaves of the properties is confirmed again"
        );
        let facts: Vec<(String, bool, bool)> = sqlx::query_as(
            "SELECT reason, activity_id IS NULL, ended_at IS NULL FROM customers.hold_facts ORDER BY reason",
        )
        .fetch_all(&restored)
        .await
        .unwrap();
        let [ended, live] = [("documentation", true, false), ("proposal", true, true)];
        assert_eq!(
            facts,
            [ended, live].map(|fact| (fact.0.into(), fact.1, fact.2))
        );
        let requests: Vec<String> =
            sqlx::query_scalar("SELECT status FROM customers.ownership_requests ORDER BY status")
                .fetch_all(&restored)
                .await
                .unwrap();
        assert_eq!(requests, ["open", "refused"]);
        let erasures: Vec<(String, bool, bool, bool, i64)> = sqlx::query_as(
            "SELECT status, contest_reason IS NOT NULL, question_since IS NOT NULL, \
             retained_until IS NOT NULL, (SELECT count(*) FROM customers.erasure_request_emails) \
             FROM customers.erasure_requests ORDER BY status, contest_reason IS NOT NULL",
        )
        .fetch_all(&restored)
        .await
        .unwrap();
        let [applied, closed_again, open_again] = [
            ("applied", false, false),
            ("open", false, true),
            ("open", true, false),
        ];
        assert_eq!(
            erasures,
            [applied, closed_again, open_again].map(|erasure| (
                erasure.0.into(),
                erasure.1,
                erasure.2,
                false,
                1
            ))
        );
        let notices: Vec<(String, bool, bool, i64)> = sqlx::query_as(
            "SELECT kind, deal_id IS NOT NULL, previous_value IS NOT NULL, \
             (SELECT count(*) FROM customers.owner_notice_emails) \
             FROM customers.owner_notices ORDER BY kind",
        )
        .fetch_all(&restored)
        .await
        .unwrap();
        let [edited, moved] = [("contact_edited", false, true), ("deal_moved", true, false)];
        assert_eq!(
            notices,
            [edited, moved].map(|notice| (notice.0.into(), notice.1, notice.2, 1))
        );
    }
    run(&restored, close_what_nobody_can_check()).await;
    if has_t5_tables {
        let states: Vec<String> =
            sqlx::query_scalar("SELECT status FROM customers.erasure_requests ORDER BY status")
                .fetch_all(&restored)
                .await
                .unwrap();
        assert_eq!(states, ["applied", "cancelled", "cancelled"]);
    }
    restored.close().await;
    run(pool, &format!("DROP DATABASE {name}")).await;

    assert_eq!(wrong, Vec::<String>::new());
    assert_eq!(
        lost,
        [
            "account created after the backup",
            "customer edited after the backup",
            "customer of a broker who left, created after the backup",
            "customer of a membership that was lost",
            "deal closed after the backup",
            "deal left without anyone",
            "deal of a broker who left, created after the backup",
            "file of a broker who left, sent after the backup",
            "held deal closed after the backup",
            "membership to invite again",
            "person signed up after the backup",
            "person taken out of a deal after the backup",
            "rule accepted by a membership that was lost",
            "written request to erase a person, check that the file is there",
        ]
    );
}

/// The version in use, where they all arrived and left the agency by the term, and the backup from before.
async fn left_by_the_term(pool: &PgPool) -> (String, PgPool) {
    migrate(pool).await.unwrap();
    let (name, restored) = empty_database(pool).await;
    migrate(&restored).await.unwrap();
    for database in [pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/term_backup.sql")).await;
    }
    run(pool, include_str!("restore/term_after.sql")).await;
    (name, restored)
}

async fn customers(pool: &PgPool, numbers: &[i32]) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT id('c', n) FROM unnest($1) n ORDER BY 1")
        .bind(numbers)
        .fetch_all(pool)
        .await
        .unwrap()
}

/// What step 4 of the plain restore shows with this label: requests that only the version in use has.
async fn lost_requests(pool: &PgPool, restored: &PgPool, label: &str) -> Vec<Uuid> {
    let lost = command_between(&format!("SELECT format('SELECT ''{label}"), "\" \\");
    let mut again: Vec<Uuid> = Vec::new();
    for line in run(pool, lost).await {
        let shown = run(restored, &line.get::<String, _>(0)).await;
        again.extend(shown.iter().map(|row| row.get::<Uuid, _>("contact_id")));
    }
    again.sort();
    again
}

/// Of the ones in the bucket of the agency, in the plain restore.
async fn puts_back_the_files_of(pool: &PgPool, numbers: &[i32]) {
    let files = command_between("SELECT DISTINCT d.workspace_id || '/'", "\n   SQL");
    let files = run(pool, files).await;
    let mut files: Vec<String> = files.iter().map(|row| row.get(0)).collect();
    files.sort();
    let expected: Vec<String> =
        sqlx::query_scalar("SELECT id('a', 1) || '/key-' || n FROM unnest($1) n ORDER BY n")
            .bind(numbers)
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(files, expected);
}

const PASSED_ON: &str = "INSERT INTO customers.broker_requests (id, workspace_id, departure_id, contact_id, kind, \
     customer_name, created_at, told_on, answer, answered_at) \
     SELECT id('br', r.id), id('a', 1), id('x', 1), id('c', r.n), 'erasure', \
     CASE WHEN r.answer IS NULL THEN '\\x06'::bytea END, now(), current_date, r.answer, \
     CASE WHEN r.answer IS NOT NULL THEN now() END FROM (VALUES";

/// 32 has an open request and 37 a refused and an open one, all in the backup. After it, 39 asked and nobody
/// answered, 33 had a yes, 34 a yes and another request, and the one of 40 ended with the term. 1 and 2 had a yes
/// that still waits, and the backup has the request of 2 without it.
#[sqlx::test(migrations = false)]
async fn only_a_request_passed_on_that_ended_in_an_erasure_hides_a_customer(pool: PgPool) {
    let (name, restored) = left_by_the_term(&pool).await;
    let kept = format!(
        "{PASSED_ON} (11, 32, NULL), (12, 37, 'refused'), (13, 37, NULL)) r (id, n, answer)"
    );
    run(&pool, &kept).await;
    run(&restored, &kept).await;
    let unanswered = format!("{PASSED_ON} (20, 2, NULL)) r (id, n, answer)");
    run(&restored, &unanswered).await;
    let after = "(14, 39, NULL), (15, 33, 'done'), (16, 34, 'done'), (17, 34, NULL), (18, 40, 'expired'), \
         (19, 1, 'done'), (20, 2, 'done')";
    run(&pool, &format!("{PASSED_ON} {after}) r (id, n, answer)")).await;

    let hide = command_between("-c \"SELECT format('UPDATE customers.contacts", "\" \\");
    let mut hidden: Vec<Uuid> = Vec::new();
    for line in run(&pool, hide.trim_start_matches("-c \"")).await {
        let shown = run(&restored, &line.get::<String, _>(0)).await;
        hidden.extend(shown.iter().map(|row| row.get::<Uuid, _>("id")));
    }
    let [kept, gone] = [
        customers(&pool, &[1, 2, 32, 36, 37, 39]).await,
        customers(&pool, &[33, 34, 40]).await,
    ];
    assert!(kept.iter().all(|id| !hidden.contains(id)), "{hidden:?}");
    assert!(gone.iter().all(|id| hidden.contains(id)), "{hidden:?}");
    puts_back_the_files_of(&pool, &[32, 36, 37, 39]).await;
    let lost = lost_requests(&pool, &restored, "passed on after").await;
    assert_eq!(lost, customers(&pool, &[1, 2, 34, 36, 36, 39]).await);
    let open: Vec<Uuid> = sqlx::query_scalar(
        "SELECT r.contact_id FROM customers.broker_requests r JOIN customers.contacts c ON c.id = r.contact_id \
         WHERE r.answer IS NULL AND c.deleted_at IS NULL ORDER BY 1",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(open, customers(&pool, &[2, 32, 37]).await);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

pub(super) async fn keep_from(pool: &PgPool, restored: &PgPool) -> Vec<sqlx::postgres::PgRow> {
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(pool)
        .await
        .unwrap();
    run(restored, &KEEP.replace("imobflix_before", &current)).await
}

/// 31 comes from the package of the backup, 32 from the original there, and 33 has neither. 34 was erased and
/// 35 removed in the individual account; 36 and 38 asked to be erased, and 37 shares a deal with 36.
#[sqlx::test(migrations = false)]
async fn who_arrived_and_left_the_agency_by_the_term_comes_back_from_what_the_backup_has(
    pool: PgPool,
) {
    let (name, restored) = left_by_the_term(&pool).await;

    // The plain restore: only who asked is hidden, and only the files of who did not are put back.
    let hide = command_between("-c \"SELECT format('UPDATE customers.contacts", "\" \\");
    let hidden = run(&pool, hide.trim_start_matches("-c \"")).await;
    let hidden: Vec<String> = hidden.iter().map(|row| row.get(0)).collect();
    let asked: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id('c', n) FROM unnest(ARRAY[31, 35, 38, 41, 42, 43, 44, 54]) n",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(hidden.len(), asked.len(), "{hidden:?}");
    for id in asked {
        assert!(
            hidden.iter().any(|line| line.contains(&id.to_string())),
            "{hidden:?}"
        );
    }
    let again = lost_requests(&pool, &restored, "asked after").await;
    assert_eq!(again, customers(&pool, &[35]).await, "to record again");
    let again = lost_requests(&pool, &restored, "passed on after").await;
    assert_eq!(again, customers(&pool, &[36, 36]).await, "to pass on again");

    puts_back_the_files_of(&pool, &[32, 33, 34, 36, 37, 39, 40]).await;

    let lists = keep_from(&pool, &restored).await;
    let mut listed: Vec<(String, Uuid)> = Vec::new();
    for row in lists {
        let Ok(lost) = row.try_get::<String, _>("lost") else {
            continue;
        };
        if lost.contains("arrive") {
            listed.push((lost, row.get("id")));
        }
    }
    let open: Vec<Vec<u8>> = sqlx::query_scalar(
        "SELECT customer_name FROM customers.broker_requests WHERE answer IS NULL",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    assert_eq!(open, [vec![6]], "what was passed on is still open");
    listed.sort();
    let mut expected = Vec::new();
    for (lost, sql) in [
        (
            "customer who arrived in an individual account and has nowhere to come from",
            "SELECT id('c', n) FROM unnest(ARRAY[33, 36, 37, 38, 39, 40, 42]) n",
        ),
        (
            "file of a customer who arrives again, to put back",
            "VALUES (id('q', 31)), (id('q', 41)), (id('b', 32))",
        ),
    ] {
        let ids: Vec<Uuid> = sqlx::query_scalar(sql).fetch_all(&pool).await.unwrap();
        expected.extend(ids.into_iter().map(|id| (lost.to_string(), id)));
    }
    expected.sort();
    assert_eq!(listed, expected);

    let states = run(&restored, include_str!("restore/term_expected.sql")).await;
    let states: Vec<String> = states.iter().map(|row| row.get("state")).collect();
    assert_eq!(
        states,
        [
            "31 waits 1/1/1 erased 0/0/0 gone left",
            "32 to copy 0/0/0 original 4/1/1 here left",
            "33 empty 0/0/0 erased 0/0/0 gone left",
            "34 empty 0/0/0 erased 0/0/0 gone left hash",
            "35 empty 0/0/0 erased 0/0/0 gone left",
            "36 empty 0/0/0 erased 0/0/0 gone left",
            "37 empty 0/0/0 erased 0/0/0 gone left",
            "38 empty 0/0/0 erased 0/0/0 gone left",
            "39 empty 0/0/0 erased 0/0/0 gone left",
            "40 empty 0/0/0 erased 0/0/0 gone left",
            "41 waits 1/1/1 erased 0/0/0 gone left",
            "42 empty 0/0/0 erased 0/0/0 gone left",
        ]
    );
    let has_the_whole_term: bool = sqlx::query_scalar(
        "SELECT bool_and((answer_until = current_date + 10 AND told_at IS NULL) = (contact_id = id('c', 31))) \
         FROM customers.departure_requests WHERE answer IS NULL",
    )
    .fetch_one(&restored)
    .await
    .unwrap();
    assert!(
        has_the_whole_term,
        "31 is asked again, and 42 has nothing to be asked about"
    );
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// Each case is in the seeds: what waits stays, and what arrived after the backup arrives again.
#[sqlx::test(migrations = false)]
async fn a_property_that_left_with_its_broker_is_neither_lost_nor_delivered_twice(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/packages_backup.sql")).await;
    }
    run(&pool, include_str!("restore/packages_after.sql")).await;

    let mut listed: Vec<(String, Uuid)> = Vec::new();
    for row in keep_from(&pool, &restored).await {
        let Ok(lost) = row.try_get::<String, _>("lost") else {
            continue;
        };
        if lost.contains("arrive") || lost.contains("not copied") {
            listed.push((lost, row.get("id")));
        }
    }
    listed.sort();
    let mut expected = Vec::new();
    for (lost, sql) in [
        (
            "property that arrived in an individual account and has nowhere to come from",
            "SELECT id('i', n) FROM unnest(ARRAY[56, 61]) n",
        ),
        (
            "file of a property that arrives again, to put back",
            "VALUES (id('pf-document', 54)), (id('id', 55))",
        ),
        (
            "property of a broker who left, registered after the backup and not copied",
            "SELECT id('i', 59)",
        ),
    ] {
        let ids: Vec<Uuid> = sqlx::query_scalar(sql).fetch_all(&pool).await.unwrap();
        expected.extend(ids.into_iter().map(|id| (lost.to_string(), id)));
    }
    expected.sort();
    assert_eq!(listed, expected);

    let states = run(&restored, include_str!("restore/packages_expected.sql")).await;
    let states: Vec<String> = states.iter().map(|row| row.get("state")).collect();
    assert_eq!(
        states,
        [
            "50 waits 2/1 street 50 1/1",
            "51 arrived 1/1 street 51 1/1 there",
            "52 to copy 0/0 street 52 1/1",
            "53 arrived 0/1 emptied 0/0 erased",
            "54 waits 2/1 emptied 0/0 erased",
            "55 to copy 0/0 street 55 1/1",
            "56 arrived 1/1 emptied 0/0 erased",
            "57 arrived 0/1 emptied 0/0 erased",
            "58 waits 2/1 lost 0/0",
            "59 to copy 0/0 lost 0/0",
            "60 erased 0/0 street 60 1/1",
            "61 arrived 0/1 emptied 0/0 erased",
        ]
    );
    let decided: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM properties.departure_losses WHERE id = id('l', 50) AND ended_at IS NULL",
    )
    .fetch_one(&restored)
    .await
    .unwrap();
    assert_eq!(decided, 1);

    // What the guide takes out of the storage of the backup.
    let ids: Vec<String> = expected
        .iter()
        .map(|(_, id)| format!("('{id}'::uuid)"))
        .collect();
    let files = command_between(
        "WITH listed (id) AS (VALUES ('<id>'::uuid), ('<id>'))\n   SELECT k.",
        "\n   SQL",
    );
    let files = files.replace("('<id>'::uuid), ('<id>')", &ids.join(", "));
    let mut files: Vec<String> = run(&restored, &files)
        .await
        .iter()
        .map(|row| row.get(0))
        .collect();
    files.sort();
    let mut paths: Vec<String> = sqlx::query_scalar(
        "VALUES (id('x', 1) || '/departure-property-packages/document54'), (id('a', 1) || '/property-documents/55')",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    paths.sort();
    assert_eq!(files, paths);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn only_an_answered_request_or_an_erased_package_keeps_a_customer_from_coming_back(
    pool: PgPool,
) {
    let (name, restored) = left_by_the_term(&pool).await;
    run(&pool, include_str!("restore/term_asked.sql")).await;

    keep_from(&pool, &restored).await;

    let states = run(&restored, include_str!("restore/term_expected.sql")).await;
    let states: Vec<String> = states.iter().map(|row| row.get("state")).collect();
    let about = |n: &str| {
        let line = states.iter().find(|state| state.starts_with(n));
        line.unwrap().as_str()
    };
    for (n, expected) in [
        ("31", "31 empty 0/0/0 erased 0/0/0 gone left"),
        ("32", "32 to copy 0/0/0 original 4/1/1 here left"),
        ("36", "36 empty 0/0/0 erased 0/0/0 gone left"),
        ("37", "37 empty 0/0/0 erased 0/0/0 gone left"),
        ("41", "41 empty 0/0/0 erased 0/0/0 gone left"),
        ("42", "42 to copy 0/0/0 original 4/1/1 here left"),
    ] {
        assert_eq!(about(n), expected);
    }
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn every_column_was_considered_in_the_way_back(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let columns: Vec<String> = sqlx::query_scalar(COLUMNS).fetch_all(&pool).await.unwrap();
    let known: Vec<&str> = include_str!("restore/columns.txt").lines().collect();
    assert_eq!(
        columns, known,
        "decide what docs/ops/restore-keep.sql does with it, then update restore/columns.txt; \
         if its table is already in production, decide whether the column enters the refusal at the top of the script"
    );
}

#[sqlx::test(migrations = false)]
async fn a_plain_restore_stops_before_anything_while_a_property_was_copied(pool: PgPool) {
    let stop = command_between(
        "DO 'BEGIN IF to_regclass(''properties.departure_packages",
        "\" \\",
    );
    let stops = async || {
        let stop = sqlx::raw_sql(stop).execute(&pool).await;
        stop.err().map(|error| error.to_string())
    };
    // A version from before the copies has nothing to lose.
    assert_eq!(stops().await, None);
    migrate(&pool).await.unwrap();
    assert_eq!(stops().await, None);
    // Also one that already arrived: the backup may not know it, and would deliver it again.
    let copied = "INSERT INTO properties.departure_packages \
                  (id, workspace_id, departure_id, property_id, checked_at, arrived_at, arrived_as) \
                  SELECT id, id, id, id, now(), now(), id FROM gen_random_uuid() id";
    run(&pool, copied).await;
    let refused = stops().await.unwrap();
    assert!(refused.contains("properties were copied"), "{refused}");
    // It is the first thing that is read, and what it stops is only written after it.
    let first = command_between("-qAt \\\n     -c \"", "\" \\\n     -c \"SELECT");
    assert!(first.ends_with(stop), "{first}");
}

fn referred(rows: &str) -> String {
    format!(
        "INSERT INTO customers.referrals (workspace_id, contact_id, referrer_id, note, recorded_at, recorded_by_user_id) \
         SELECT id('a', 1), id('c', referred), id('c', referrer), note, now(), id('u', 1) \
         FROM (VALUES {rows}) rows (referred, referrer, note)"
    )
}

/// Going back to a backup keeps the referrals of now: one changed, emptied or removed since does not come back.
#[sqlx::test(migrations = false)]
async fn a_restored_backup_brings_back_no_referral_changed_since(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = restored_database(&pool).await;
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, &referred("(5, 6, 'old'), (8, 9, 'old')")).await;
    }
    let since = "DELETE FROM customers.referrals WHERE contact_id = id('c', 8); \
                 UPDATE customers.referrals SET note = NULL, version = 2";
    run(&pool, since).await;
    run(&pool, &referred("(4, 5, 'new')")).await;
    // Registered after the backup, on one side and on the other: lost, and so are their referrals.
    let after = "INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, \
                 first_contact_on, legal_basis, version, created_at, updated_at, ownership) \
                 SELECT id('c', n), id('a', 1), 'person', 'Cliente', '', '{}', current_date, 'consent', 1, now(), now(), 'agency' \
                 FROM generate_series(901, 902) n";
    run(&pool, after).await;
    run(&pool, &referred("(901, 6, 'lost'), (9, 902, 'lost')")).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let rows = "SELECT format('%s %s %s', contact_id = id('c', 4), note, version) AS found \
                FROM customers.referrals ORDER BY version";
    let left: Vec<String> = run(&restored, rows)
        .await
        .iter()
        .map(|row| row.get("found"))
        .collect();
    assert_eq!(left, ["t new 1", "f  2"]);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

fn looking(rows: &str) -> String {
    format!(
        "INSERT INTO customers.property_searches (workspace_id, contact_id, districts, categories, bedrooms_from, \
         recorded_by_user_id, updated_at) SELECT id('a', 1), id('c', contact), '{{}}', '{{}}', bedrooms, id('u', 1), now() \
         FROM (VALUES {rows}) rows (contact, bedrooms)"
    )
}

/// The same for what each customer looks for: emptied or erased since, it does not come back.
#[sqlx::test(migrations = false)]
async fn a_restored_backup_brings_back_no_search_emptied_or_erased_since(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = restored_database(&pool).await;
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, &looking("(5, 1), (8, 1)")).await;
    }
    let since = "DELETE FROM customers.property_searches WHERE contact_id = id('c', 8); \
                 UPDATE customers.property_searches SET bedrooms_from = NULL, version = 2";
    run(&pool, since).await;
    run(&pool, &looking("(4, 3)")).await;
    // Registered after the backup: lost, and so is what they look for.
    let after = "INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, \
                 first_contact_on, legal_basis, version, created_at, updated_at, ownership) \
                 VALUES (id('c', 901), id('a', 1), 'person', 'Cliente', '', '{}', current_date, 'consent', 1, now(), now(), 'agency')";
    run(&pool, after).await;
    run(&pool, &looking("(901, 2)")).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let rows = "SELECT format('%s %s %s', contact_id = id('c', 4), bedrooms_from, version) AS found \
                FROM customers.property_searches ORDER BY version";
    let left: Vec<String> = run(&restored, rows)
        .await
        .iter()
        .map(|row| row.get("found"))
        .collect();
    assert_eq!(left, ["t 3 1", "f  2"]);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn a_version_without_referrals_goes_on_and_loses_only_them(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate_customers_to(&restored, BEFORE_REFERRALS).await;
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
    }
    run(&pool, &referred("(5, 6, 'lost')")).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let left = "SELECT to_regclass('customers.referrals') IS NULL AS is_absent, \
                (SELECT count(*) FROM customers.contacts WHERE id IN (id('c', 5), id('c', 6))) AS customers";
    let left = &run(&restored, left).await[0];
    assert_eq!(
        (left.get("is_absent"), left.get("customers")),
        (true, 2_i64)
    );
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// The same of who referred a property. Property 1 is of customer 5 on both sides, and 4 only exists there.
#[sqlx::test(migrations = false)]
async fn a_restored_backup_brings_back_no_referral_of_a_property_changed_since(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    let referred = |rows: &str| {
        format!(
            "INSERT INTO properties.referrals (workspace_id, property_id, referrer_id, note, recorded_at, recorded_by_member_id) \
             SELECT id('a', 1), id('i', property), id('c', referrer), note, now(), id('m', 3) \
             FROM (VALUES {rows}) rows (property, referrer, note)"
        )
    };
    let changed = "INSERT INTO properties.history (id, workspace_id, property_id, kind, sections, changed_by_member_id, \
                   changed_at, referral_reason, referrer_ids) SELECT id('ir', n), id('a', 1), id('i', n), 'updated', \
                   '{referral}', id('m', 3), now(), 'old', ARRAY[id('c', 6)] FROM generate_series(1, 2) n";
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/modules_backup.sql")).await;
        run(database, &referred("(1, 6, 'old'), (2, 6, 'old')")).await;
        run(database, changed).await;
    }
    // As who referred was erased in 1, and the referral of 2 was removed.
    let since = "UPDATE properties.referrals SET referrer_id = NULL, note = NULL, version = 2 WHERE property_id = id('i', 1); \
                 DELETE FROM properties.referrals WHERE property_id = id('i', 2); \
                 UPDATE properties.history SET referral_reason = NULL, referrer_ids = NULL WHERE id = id('ir', 1)";
    run(&pool, since).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let rows = "SELECT format('%s %s %s %s', property_id = id('i', 1), referrer_id, note, version) AS found \
                FROM properties.referrals UNION ALL SELECT format('%s %s', id = id('ir', 2), referral_reason) \
                FROM properties.history WHERE id IN (id('ir', 1), id('ir', 2)) ORDER BY found";
    let left: Vec<String> = run(&restored, rows)
        .await
        .iter()
        .map(|row| row.get("found"))
        .collect();
    assert_eq!(left, ["f ", "t   2", "t old"]);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// That version refuses the lines of the history that are only of the referral, and they do not stop the others.
#[sqlx::test(migrations = false)]
async fn a_version_without_referrals_of_a_property_keeps_the_rest_of_its_history(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    shared_kernel::migrate(&restored).await.unwrap();
    audit::migrate(&restored).await.unwrap();
    auth::migrate(&restored).await.unwrap();
    billing::migrate(&restored).await.unwrap();
    customers::migrate(&restored).await.unwrap();
    finance::migrate(&restored).await.unwrap();
    assistant::migrate(&restored).await.unwrap();
    dashboards::migrate(&restored).await.unwrap();
    migrate_properties_to(&restored, BEFORE_PROPERTY_REFERRALS).await;
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/modules_backup.sql")).await;
    }
    let since = "UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = id('m', 1) WHERE id = id('i', 1); \
                 INSERT INTO properties.referrals (workspace_id, property_id, referrer_id, recorded_at, recorded_by_member_id) \
                 VALUES (id('a', 1), id('i', 1), id('c', 6), now(), id('m', 3)); \
                 INSERT INTO properties.history (id, workspace_id, property_id, kind, sections, changed_by_member_id, \
                 changed_at, referral_reason, referrer_ids) VALUES \
                 (id('ir', 1), id('a', 1), id('i', 1), 'updated', '{referral}', id('m', 3), now(), 'new', ARRAY[id('c', 6)]), \
                 (id('ir', 2), id('a', 1), id('i', 1), 'updated', '{referral}', id('m', 3), now(), NULL, NULL), \
                 (id('ir', 3), id('a', 1), id('i', 1), 'updated', '{prices}', id('m', 3), now(), NULL, NULL)";
    run(&pool, since).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let left = "SELECT to_regclass('properties.referrals') IS NULL AS is_absent, \
                (SELECT deleted_at IS NOT NULL FROM properties.properties WHERE id = id('i', 1)) AS is_removed, \
                (SELECT array_agg(id = id('ir', 3)) FROM properties.history \
                WHERE id IN (id('ir', 1), id('ir', 2), id('ir', 3))) AS lines";
    let left = &run(&restored, left).await[0];
    assert_eq!(
        (
            left.get("is_absent"),
            left.get("is_removed"),
            left.get("lines")
        ),
        (true, true, vec![true])
    );
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// The place and the note of a visit are texts of a customer, and what was emptied since the backup stays empty.
#[sqlx::test(migrations = false)]
async fn a_restored_backup_brings_back_no_text_of_a_visit_erased_since(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = restored_database(&pool).await;
    let visits = "UPDATE customers.follow_ups SET is_visit = true, note = 'old' WHERE id IN (id('w', 1), id('w', 2))";
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, visits).await;
    }
    let since = "UPDATE customers.follow_ups SET action = '', note = NULL WHERE id = id('w', 1)";
    run(&pool, since).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let rows = "SELECT format('%s %s %s', action, is_visit, note) AS found FROM customers.follow_ups \
                WHERE id IN (id('w', 1), id('w', 2)) ORDER BY id = id('w', 2)";
    let left: Vec<String> = run(&restored, rows)
        .await
        .iter()
        .map(|row| row.get("found"))
        .collect();
    assert_eq!(left, [" t ", "old t old"]);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// Without conditions, a proposal is copied as if it had been emptied: its state must not come along.
#[sqlx::test(migrations = false)]
async fn a_restored_backup_keeps_one_accepted_proposal_after_another_was_accepted(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = restored_database(&pool).await;
    let proposals = "INSERT INTO customers.activities \
             (id, workspace_id, deal_id, kind, body, amount_cents, details, occurred_at, created_at, updated_at) \
         SELECT id('v', n), id('a', 1), id('d', 1), 'proposal', body, 100, \
             jsonb_build_object('proposal', jsonb_build_object('made_by', 'buyer', 'status', status)), now(), now(), now() \
         FROM (VALUES (11, 'Entrada', 'accepted'), (12, NULL, 'open'), (13, NULL, 'open')) p (n, body, status)";
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, proposals).await;
    }
    let since = "UPDATE customers.activities SET details = jsonb_set(details, '{proposal,status}', '\"open\"') \
             WHERE id = id('v', 11); \
         UPDATE customers.activities SET details = jsonb_set(details, '{proposal,status}', '\"accepted\"') \
             WHERE id = id('v', 12); \
         UPDATE customers.activities SET deleted_at = now() WHERE id = id('v', 13)";
    run(&pool, since).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let left: Vec<(String, bool)> = sqlx::query_as(
        "SELECT details -> 'proposal' ->> 'status', deleted_at IS NOT NULL FROM customers.activities \
         WHERE kind = 'proposal' ORDER BY array_position(ARRAY[id('v', 11), id('v', 12), id('v', 13)], id)",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    let expected = [("accepted", false), ("open", false), ("open", true)];
    assert_eq!(
        left,
        expected.map(|(status, gone)| (status.to_owned(), gone))
    );
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

#[sqlx::test(migrations = false)]
async fn a_restored_proposal_never_mixes_the_state_and_the_amount_of_two_days(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = restored_database(&pool).await;
    let accepted = "INSERT INTO customers.activities \
             (id, workspace_id, deal_id, kind, body, amount_cents, details, occurred_at, created_at, updated_at) \
         SELECT id('v', n), id('a', 1), id('d', 1), 'proposal', body, 48000000, \
             jsonb_build_object('proposal', jsonb_build_object('made_by', 'buyer', 'status', status)), now(), now(), now() \
         FROM (VALUES (11, NULL, 'accepted'), (12, 'Entrada', 'open')) p (n, body, status)";
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, accepted).await;
    }
    let since = "UPDATE customers.activities SET amount_cents = 49000000, body = NULL, version = version + 1, \
             details = jsonb_set(details, '{proposal,status}', '\"open\"') WHERE id IN (id('v', 11), id('v', 12))";
    run(&pool, since).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;

    let left: Vec<(String, i64, Option<String>)> = sqlx::query_as(
        "SELECT details -> 'proposal' ->> 'status', amount_cents, body FROM customers.activities \
         WHERE id IN (id('v', 11), id('v', 12)) ORDER BY details -> 'proposal' ->> 'status'",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    let expected = ["accepted", "open"].map(|status| (status.to_owned(), 48_000_000, None));
    assert_eq!(left, expected);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

/// A version from before `has_other_author` loses it, and the migration that creates it finds it again by `version`:
/// a referral that somebody else may have written in never goes with a broker.
#[sqlx::test(migrations = false)]
async fn a_referral_changed_before_the_mark_counts_as_written_by_others(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate_customers_to(&restored, BEFORE_REFERRAL_AUTHORS).await;
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
    }
    run(&pool, &referred("(5, 6, 'same'), (8, 9, 'changed')")).await;
    let change = "UPDATE customers.referrals SET version = 2, has_other_author = true WHERE note = 'changed'";
    run(&pool, change).await;

    run(&restored, &KEEP.replace("imobflix_before", &current)).await;
    migrate(&restored).await.unwrap();

    let marked: Vec<(String, bool)> =
        sqlx::query_as("SELECT note, has_other_author FROM customers.referrals ORDER BY note")
            .fetch_all(&restored)
            .await
            .unwrap();
    let expected = [("changed".to_owned(), true), ("same".to_owned(), false)];
    assert_eq!(marked, expected);
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}
