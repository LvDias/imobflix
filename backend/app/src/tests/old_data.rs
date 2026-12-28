use shared_kernel::Storage;

use super::commissions::business_book;
use super::deal_properties::{change, deal, read};
use super::property_owners::{anonymize, contact, property, set_owners};
use super::property_rentals::{Ready, registered};
use super::restore::{migrate_to_one_account, run};
use super::uploads::{JPG, upload};
use super::*;

const TABLES: &str = "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables \
     WHERE schemaname IN ('auth', 'audit', 'billing', 'customers', 'finance', 'kernel') \
     AND tablename NOT LIKE '\\_%' ORDER BY 1";
/// Created after the backup, by the closed accounts, the check of the CRECI, our team, the copy of the own data, the files of the accounts, the morning e-mails, the devices with reminders, the recovery links and the versions of the terms: they come empty.
const NEW_TABLES: [&str; 14] = [
    "auth.account_closures",
    "auth.account_exports",
    "auth.creci_case_views",
    "auth.creci_check_events",
    "auth.creci_checks",
    "auth.morning_emails",
    "auth.platform_entries",
    "auth.platform_members",
    "auth.previous_emails",
    "auth.push_devices",
    "auth.recovery_links",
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
        // Without the empty columns, which a migration may add, and the one that it adds with a zero.
        let sql = format!(
            "SELECT concat(ctid, xmin, jsonb_strip_nulls(to_jsonb(t) - 'access_epoch')) FROM {table} t ORDER BY 1"
        );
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
    // What the API of today reads in every request, and its own migration adds.
    run(
        &pool,
        "ALTER TABLE auth.workspaces ADD COLUMN suspended_at TIMESTAMPTZ",
    )
    .await;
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

    run(
        &pool,
        "ALTER TABLE auth.workspaces DROP COLUMN suspended_at",
    )
    .await;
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

/// `PROPERTIES_ENABLED` on a site that people already use, and off again after they registered properties.
#[sqlx::test(migrations = false)]
async fn turning_properties_on_and_off_loses_nothing_of_before_nor_of_the_properties(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let storage = Arc::new(InMemoryStorage::default());
    let [off, on] = [false, true].map(|properties_enabled| {
        let config = AuthConfig {
            properties_enabled,
            ..auth_config()
        };
        properties::configured_with(&app, config, storage.clone())
    });
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&off).await;
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000008" });
    let rui = contact(&off, &session, person("Rui Inventado")).await;
    let lia = contact(&off, &session, person("Lia Inventada")).await;
    let sol = contact(&off, &session, person("Sol Inventada")).await;
    let old_deal = async |title: &str| {
        let card = json!({ "contact_id": lia, "property_title": title });
        let (status, created) = deal(&off, &session, card).await;
        assert_eq!(status, 201, "{created}");
        format!("/api/deals/{}", created["data"]["id"].as_str().unwrap())
    };
    let (untouched, linked) = (old_deal("Casa antiga").await, old_deal("Outra casa").await);
    let snapshot = async |router: &Router, pages: &[String]| {
        let mut answers = Vec::new();
        for page in pages {
            answers.push((
                page.clone(),
                read(router, &session, page).await["data"].clone(),
            ));
        }
        answers
    };
    let old = [&rui, &lia, &sol].map(|id| format!("/api/contacts/{id}"));
    let old = [old.as_slice(), &[untouched]].concat();
    let before = snapshot(&off, &old).await;

    // On: what was already there enters a property, a rental and a deal.
    assert_eq!(snapshot(&on, &old).await, before);
    let flat = property(&on, &session, json!({ "purpose": "sale_and_rent" })).await;
    let of_sol = property(&on, &session, json!({ "street": "Rua da Sol" })).await;
    for (id, owner) in [(&flat, &rui), (&of_sol, &sol)] {
        let set = set_owners(&on, &session, id, (1, &[owner])).await;
        assert_eq!(set.0, 200, "{}", set.1);
    }
    let terms = json!({ "kind": "residential", "landlord_ids": [&rui], "tenant_ids": [&lia],
        "starts_on": "2026-01-01", "has_no_end": true, "rent_cents": 250_000, "due_day": 5 });
    let ready = Ready {
        rentals: format!("/api/properties/{flat}/rentals"),
        registration: json!({ "property_version": 2, "terms": terms }),
        rui: rui.clone(),
        lia: lia.clone(),
    };
    let (rental, _) = registered(&on, &session, &ready, json!({})).await;
    let files = async || {
        let mut files = Vec::new();
        for folder in ["property-documents", "property-photos", "property-rentals"] {
            files.extend(storage.list(ana.workspace_id, folder).await.unwrap());
        }
        files.sort();
        files
    };
    let send = async |uri: String| {
        let sent = upload(&on, &session, ("POST", &uri), JPG.to_vec()).await;
        assert_eq!(sent.0, 201, "{uri} {}", sent.1);
    };
    let photo = |property: &str| {
        let key = Uuid::now_v7();
        format!("/api/properties/{property}/photos?action_id={key}&batch_id={key}&place=1")
    };
    send(format!("{rental}/files?kind=contract")).await;
    send(photo(&flat)).await;
    let of_flat_only = files().await;
    assert_eq!(of_flat_only.len(), 2);
    send(format!("/api/properties/{of_sol}/documents?kind=other")).await;
    send(photo(&of_sol)).await;
    assert_eq!(files().await.len(), 4);
    let link = json!({ "version": 1, "property_id": flat });
    let (status, answer) = change(&on, &session, &linked, link).await;
    assert_eq!(status, 200, "{answer}");
    let of_flat = ["", "/owners", "/history", "/photos", "/rentals"];
    let mut new = of_flat
        .map(|page| format!("/api/properties/{flat}{page}"))
        .to_vec();
    new.extend([format!("{rental}/files"), linked]);
    let registered = snapshot(&on, &new).await;
    for (page, answer) in &registered {
        assert!(!answer.as_array().is_some_and(Vec::is_empty), "{page}");
    }

    // Off again: nothing of it opens, and each customer is still exported and erased.
    assert_eq!(snapshot(&off, &old).await, before);
    for page in &new[..new.len() - 1] {
        assert_eq!(get_as(&off, &session, page).await.0, 404, "{page}");
    }
    for (id, properties, rentals) in [(&rui, 1, 1), (&lia, 0, 1), (&sol, 1, 0)] {
        let uri = format!("/api/contacts/{id}/exports");
        let (status, export) = call(&off, &session, "POST", &uri, Value::Null).await;
        assert_eq!(status, 200, "{export}");
        // An empty list does not come in the file.
        let count = |list: &str| export["data"][list].as_array().map_or(0, Vec::len);
        assert_eq!(
            (count("properties"), count("rentals")),
            (properties, rentals),
            "{export}"
        );
    }
    let uri = format!("/api/contacts/{sol}");
    let refused = call(&off, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(refused.0, 409, "{}", refused.1);
    for (id, name, expected) in [
        (&rui, "Rui Inventado", 409),
        (&lia, "Lia Inventada", 409),
        (&sol, "Sol Inventada", 204),
    ] {
        assert_eq!(
            anonymize(&off, &session, id, name).await,
            expected,
            "{name}"
        );
    }
    assert_eq!(files().await, of_flat_only, "only the ones of Sol went");

    // On again: all of it is there, except what went with who was erased.
    assert_eq!(snapshot(&on, &new).await, registered);
    let emptied = read(&on, &session, &format!("/api/properties/{of_sol}")).await;
    assert!(emptied["data"]["anonymized_at"].is_string(), "{emptied}");
    assert!(!emptied.to_string().contains("Rua da Sol"), "{emptied}");
    app.close().await;
}
