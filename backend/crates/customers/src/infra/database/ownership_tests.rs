use shared_kernel::clock;
use sqlx::PgPool;
use time::Duration;
use uuid::Uuid;

use super::data_facts;

const BEFORE_THE_OWNERSHIP: i64 = 20261222210801;

async fn rows(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT * FROM (SELECT (to_jsonb(c) - ARRAY['ownership', 'owner_member_id', 'assignee_member_id', 'transferred_at', \
         'ownership_reviewed_at', 'ownership_reviewed_as_repeated'])::text || c.xmin::text \
         FROM customers.contacts c \
         UNION ALL SELECT (to_jsonb(d) - ARRAY['transferred_at', 'property_id', 'development_id', 'floor_plan_id', 'unit_id', \
         'simple_stage_since', 'lost_on', 'action_hash', 'action_content_hash', 'action_user_id'])::text \
         || d.xmin::text FROM customers.deals d \
         UNION ALL SELECT (to_jsonb(f) - 'sender_member_id')::text || f.xmin::text \
         FROM customers.contact_documents f) old (line) ORDER BY line",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn insert(
    pool: &PgPool,
    workspace_id: Uuid,
    document: &str,
    is_removed: bool,
) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, document_type, document, \
         profiles, first_contact_on, legal_basis, version, created_at, updated_at, deleted_at) \
         VALUES (gen_random_uuid(), $1, 'person', 'Pessoa Inventada', '+5562900000001', 'cpf', $2, '{}', \
         current_date, 'pre_contract', 1, now(), now(), CASE WHEN $3 THEN now() END)",
    )
    .bind(workspace_id)
    .bind(document)
    .bind(is_removed)
    .execute(pool)
    .await
    .map(|_| ())
    .map_err(|error| {
        error
            .as_database_error()
            .and_then(|error| error.constraint())
            .unwrap_or("another error")
            .to_string()
    })
}

#[sqlx::test(migrations = false)]
async fn the_migration_touches_no_old_row_and_one_cpf_per_account_never_stops_being_refused(
    pool: PgPool,
) {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("customers");
    migrator.run_to(BEFORE_THE_OWNERSHIP, &pool).await.unwrap();
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    for (workspace_id, is_removed) in [(ana, false), (ana, true), (bia, false)] {
        insert(&pool, workspace_id, "52998224725", is_removed)
            .await
            .unwrap();
    }
    for sql in [
        "INSERT INTO customers.stages (id, workspace_id, name, kind, position, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, 'Etapa', 'open', 1, now(), now())",
        "INSERT INTO customers.deals (id, workspace_id, version, stage_id, position, created_at, updated_at, deleted_at) \
         SELECT gen_random_uuid(), $1, 1, id, 1, now(), now(), gone FROM customers.stages, \
         unnest(ARRAY[NULL, now()]) gone",
        "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, storage_key, \
         content_type, size_bytes, created_at, updated_at) SELECT gen_random_uuid(), $1, id, 'cpf', 'cpf.pdf', \
         id::text, 'application/pdf', 1, now(), now() FROM customers.contacts WHERE workspace_id = $1",
    ] {
        sqlx::query(sql).bind(ana).execute(&pool).await.unwrap();
    }
    let before = rows(&pool).await;
    assert_eq!(before.len(), 7);
    assert_eq!(
        insert(&pool, ana, "52998224725", false).await.unwrap_err(),
        "contacts_document_unique"
    );

    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let during = tokio::spawn({
        let (pool, stop) = (pool.clone(), stop.clone());
        async move {
            let mut refused = Vec::new();
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                refused.push(insert(&pool, ana, "52998224725", false).await);
            }
            refused.push(insert(&pool, ana, "52998224725", false).await);
            refused
        }
    });
    migrator.run(&pool).await.unwrap();
    stop.store(true, std::sync::atomic::Ordering::Relaxed);

    let during = during.await.unwrap();
    assert!(during.iter().all(Result::is_err), "{during:?}");
    assert_eq!(
        during.last().unwrap().as_ref().unwrap_err(),
        "contacts_document_without_ownership_unique"
    );
    assert_eq!(rows(&pool).await, before);
    let marked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM customers.contacts WHERE num_nonnulls(ownership, owner_member_id, \
         assignee_member_id, transferred_at, ownership_reviewed_at) > 0",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(marked, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_kept_value_is_erased_after_its_time_and_the_fact_stays(pool: PgPool) {
    let workspace_id = Uuid::now_v7();
    insert(&pool, workspace_id, "52998224725", false)
        .await
        .unwrap();
    let now = clock::now();
    for (block, days) in [("address", 31), ("profession", 29)] {
        sqlx::query(
            "INSERT INTO customers.contact_data_facts (workspace_id, contact_id, block, member_id, recorded_at, \
             replaced_at, kept_value) SELECT $1, id, $2, gen_random_uuid(), $3, $3, '\\x01' FROM customers.contacts",
        )
        .bind(workspace_id)
        .bind(block)
        .bind(now - Duration::days(days))
        .execute(&pool)
        .await
        .unwrap();
    }

    let mut conn = pool.acquire().await.unwrap();
    data_facts::erase_kept_before(&mut conn, now - Duration::days(30))
        .await
        .unwrap();

    let kept: Vec<(String, bool)> = sqlx::query_as(
        "SELECT block, kept_value IS NOT NULL FROM customers.contact_data_facts ORDER BY block",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        kept,
        [("address".into(), false), ("profession".into(), true)]
    );
}
