use super::commissions::business_book;
use super::restore::migrate_to_one_account;
use super::*;

const TABLES: &str = "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables \
     WHERE schemaname IN ('auth', 'audit', 'billing', 'customers', 'finance', 'kernel') \
     AND tablename NOT LIKE '\\_%' ORDER BY 1";
/// Created after the backup, by the copy of the own data and the versions of the terms: they come empty.
const NEW_TABLES: [&str; 4] = [
    "auth.previous_emails",
    "auth.terms_acceptances",
    "auth.terms_emails",
    "auth.terms_notices",
];
const REMOVED: &str = "UPDATE customers.deals SET deleted_at = now() WHERE id = id('d', 1); \
     UPDATE auth.members SET deleted_at = now() WHERE id = id('m', 4); \
     INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at) \
     VALUES (id('a', 2), 'Conta Individual', 'cpf', '11144477735', now(), now()); \
     INSERT INTO auth.users (id, name, email, email_normalized, phone, password_hash, created_at, updated_at) \
     SELECT id('u', n), 'Pessoa', 'q' || n || '@example.com', 'q' || n || '@example.com', '+55629111111' || n, 'x', now(), now() \
     FROM generate_series(11, 15) n; \
     INSERT INTO auth.members (id, workspace_id, user_id, role, created_at, updated_at) \
     SELECT id('m', 10 + n), id('a', 2), id('u', 10 + n), (ARRAY['owner', 'admin', 'broker', 'assistant', 'finance'])[n], now(), now() \
     FROM generate_series(1, 5) n;";

async fn rows(pool: &PgPool) -> Vec<(String, Vec<String>)> {
    let tables: Vec<String> = sqlx::query_scalar(TABLES).fetch_all(pool).await.unwrap();
    let mut rows = Vec::new();
    for table in tables {
        let sql = format!("SELECT concat(ctid, xmin, to_jsonb(t)) FROM {table} t ORDER BY 1");
        let of_table = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_all(pool)
            .await
            .unwrap();
        rows.push((table, of_table));
    }
    rows
}

async fn sell(
    pool: &PgPool,
    router: &Router,
    session: &str,
    document: &str,
    book: &(Value, Value),
) {
    let (book, category) = book;
    let person = json!({
        "name": "Cliente Inventado", "whatsapp": "62900000009", "rg": "1234567",
        "document": { "type": "cpf", "value": document },
        "zip_code": "74000000", "street": "Rua das Flores", "number": "10",
        "district": "Centro", "city": "Goiânia", "state": "GO",
    });
    let (status, contact) = call(router, session, "POST", "/api/contacts", person).await;
    assert_eq!(status, 201, "{contact}");
    let card = json!({ "contact_id": contact["data"]["id"] });
    let (_, deal) = call(router, session, "POST", "/api/deals", card).await;
    let close = json!({
        "version": 1, "property_title": "Casa Inventada", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-12-20",
    });
    let uri = format!("/api/deals/{}/close", deal["data"]["id"].as_str().unwrap());
    let (status, answer) = call(router, session, "POST", &uri, close).await;
    assert_eq!(status, 200, "{answer}");
    dispatch_all(pool).await;
    let uri = "/api/finance/commissions?view=to_review";
    let (_, commissions) = get_as(router, session, uri).await;
    let id = commissions["data"][0]["id"].as_str().unwrap();
    let uri = format!("/api/finance/commissions/{id}/confirmation");
    let confirm = json!({
        "book": book, "category": category, "amount": 910_000, "date": "2026-12-30", "installments": 3,
    });
    let (status, answer) = call(router, session, "POST", &uri, confirm).await;
    assert_eq!(status, 200, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn old_data_stays_as_it_was_and_keeps_working_without_the_old_index(pool: PgPool) {
    migrate_to_one_account(&pool).await;
    let router = router(pool.clone());
    let ana = Person::insert(
        &pool,
        "ana@example.com",
        "+5562900000009",
        "52998224725",
        "owner",
    )
    .await;
    let session = ana.sign_in(&router).await;
    let book = business_book(&router, &session).await;
    sell(&pool, &router, &session, "39053344705", &book).await;
    for sql in [include_str!("restore/backup.sql"), REMOVED] {
        sqlx::raw_sql(sql).execute(&pool).await.unwrap();
    }
    let before = rows(&pool).await;
    let filled = before.iter().filter(|(_, rows)| !rows.is_empty()).count();
    assert!(filled > 30, "{filled}");

    migrate(&pool).await.unwrap();

    let (new, after): (Vec<_>, Vec<_>) = rows(&pool)
        .await
        .into_iter()
        .partition(|(table, _)| NEW_TABLES.contains(&table.as_str()));
    assert_eq!(new, NEW_TABLES.map(|table| (table.to_owned(), vec![])));
    assert_eq!(after, before);
    sqlx::query("DELETE FROM kernel.outbox WHERE id = id('q', 1)")
        .execute(&pool)
        .await
        .unwrap();
    sell(&pool, &router, &session, "12345678909", &book).await;
    let (_, contacts) = get_as(&router, &session, "/api/contacts").await;
    assert_eq!(contacts["meta"]["total"], 2);
    let repeated = json!({
        "name": "Outro", "whatsapp": "62900000008",
        "document": { "type": "cpf", "value": "39053344705" },
    });
    let (status, _) = call(&router, &session, "POST", "/api/contacts", repeated).await;
    assert_eq!(status, 422);
}
