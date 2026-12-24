use super::*;

const SHARED: &str = "62987654321";

/// Customers with the same WhatsApp, of Bia and of Caio, who both left.
async fn family(pool: PgPool, of_bia: &[&str], of_caio: &[&str]) -> Asked {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_ana = people[0].sign_in(&router).await;
    for (person, names) in people[1..].iter().zip([of_bia, of_caio]) {
        let session = person.sign_in(&router).await;
        for name in names {
            register(&router, &session, name, Some("me")).await;
        }
        let mine = preview(&router, &session, "").await;
        let member_id = member_of(&pool, person).await;
        leave(&app, workspace_id, person, member_id, version(&mine))
            .await
            .unwrap();
    }
    let emails = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(app.clone(), emails.clone(), Arc::default());
    Asked {
        context: customers_context(&app, &auth),
        pool,
        app,
        router,
        emails,
        of_ana,
        people,
    }
}

/// The names of the records found, which the answer never has.
async fn found(asked: &Asked, name: &str) -> Vec<String> {
    let (status, answer) = asked.search_named(&asked.of_ana, SHARED, Some(name)).await;
    assert_eq!(status, 200, "{answer}");
    let mut names = Vec::new();
    for one in answer["data"].as_array().unwrap() {
        let id: Uuid = one["contact_id"].as_str().unwrap().parse().unwrap();
        let name = sqlx::query_scalar("SELECT name FROM customers.contacts WHERE id = $1");
        names.push(name.bind(id).fetch_one(&asked.pool).await.unwrap());
    }
    names
}

#[sqlx::test(migrations = false)]
async fn each_one_of_a_couple_finds_only_their_own_record(pool: PgPool) {
    let asked = family(pool, &["Ana Souza Inventada", "Rui Inventado"], &[]).await;
    for name in ["ana  SOUZA", "Ána", "Ana Inventada Souza de Teste"] {
        assert_eq!(found(&asked, name).await, ["Ana Souza Inventada"], "{name}");
    }
    assert_eq!(found(&asked, "Rui").await, ["Rui Inventado"]);
    for name in ["Ana Lima", "Souza", "An"] {
        assert!(found(&asked, name).await.is_empty(), "{name}");
    }
}

#[sqlx::test(migrations = false)]
async fn who_is_not_registered_reads_the_same_as_a_number_of_nobody(pool: PgPool) {
    let asked = family(pool, &["Ana Inventada"], &[]).await;
    let of_ana = &asked.of_ana;
    let nobody = asked.search_named(of_ana, "62911112222", Some("Rui")).await;
    assert_eq!(nobody, (200, json!({ "data": [] })));
    assert_eq!(
        asked.search_named(of_ana, SHARED, Some("Rui")).await,
        nobody
    );
    for name in [None, Some("  ")] {
        let (status, answer) = asked.search_named(of_ana, SHARED, name).await;
        assert_eq!(status, 422, "{answer}");
        assert_eq!(answer["error"]["field"], "name", "{answer}");
    }
}

#[sqlx::test(migrations = false)]
async fn two_of_the_same_broker_with_the_name_are_not_found(pool: PgPool) {
    let of_bia = ["Pedro Inventado", "Pedro Inventado Filho"];
    let asked = family(pool, &of_bia, &["Pedro Inventado"]).await;
    let of_caio: Uuid = sqlx::query_scalar(
        "SELECT c.id FROM customers.contacts c JOIN customers.departures e ON e.member_id = c.owner_member_id \
         WHERE e.user_id = $1",
    )
    .bind(asked.people[2].user_id)
    .fetch_one(&asked.pool)
    .await
    .unwrap();
    let search = asked.search_named(&asked.of_ana, SHARED, Some("Pedro Inventado"));
    let (_, answer) = search.await;
    let [one] = &answer["data"].as_array().unwrap()[..] else {
        panic!("{answer}");
    };
    assert_eq!(
        one["contact_id"],
        json!(of_caio),
        "another broker counts apart"
    );

    // They have the same short name for Bia too.
    let bia = &asked.people[1];
    let (status, answer) = asked.looks_for(bia, SHARED).await;
    assert_eq!(status, 422, "{answer}");
    assert_eq!(answer["error"]["field"], "number", "{answer}");
}

#[sqlx::test(migrations = false)]
async fn who_already_asked_to_be_erased_still_counts(pool: PgPool) {
    let asked = family(pool, &["Pedro Inventado", "Pedro Inventado Filho"], &[]).await;
    let father = "SELECT '/api/member-departures/' || l.departure_id || '/customers/' || c.id || '/requests' \
                  FROM customers.contacts c JOIN customers.departure_contacts l ON l.contact_id = c.id \
                  WHERE c.name = 'Pedro Inventado'";
    let uri = text(&asked.pool, father).await;
    let body = json!({ "kind": "erasure", "current_password": PASSWORD });
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, body).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(asked.copies().await, "agency true true, waits 0");
    assert!(found(&asked, "Pedro Inventado").await.is_empty());
}

/// A CPF of nobody that is also a phone.
const AMBIGUOUS: &str = "62987654332";

#[sqlx::test(migrations = false)]
async fn a_number_that_may_be_a_cpf_and_a_phone_asks_for_the_name(pool: PgPool) {
    let asked = family(pool, &["Ana Inventada", "Rui Inventado"], &[]).await;
    for sql in [
        "UPDATE customers.contacts SET whatsapp = '+5562987654332' WHERE name = 'Ana Inventada'",
        "UPDATE customers.contacts SET document_type = 'cpf', document = '62987654332' WHERE name = 'Rui Inventado'",
    ] {
        let changed = sqlx::query(sql).execute(&asked.pool).await.unwrap();
        assert_eq!(changed.rows_affected(), 1);
    }
    let of_ana = &asked.of_ana;
    let (status, answer) = asked.search_named(of_ana, AMBIGUOUS, None).await;
    assert_eq!(status, 422, "{answer}");
    assert_eq!(answer["error"]["field"], "name", "{answer}");
    for (name, expected) in [("Ana", 2), ("Rui", 1), ("Bruna", 1)] {
        let (status, answer) = asked.search_named(of_ana, AMBIGUOUS, Some(name)).await;
        assert_eq!(status, 200, "{answer}");
        let found = answer["data"].as_array().unwrap().len();
        assert_eq!(found, expected, "the CPF needs no name: {name}");
    }
}

#[sqlx::test(migrations = false)]
async fn who_is_held_or_was_removed_still_counts(pool: PgPool) {
    let asked = family(pool, &["Pedro Inventado", "Pedro Inventado Filho"], &[]).await;
    for (sql, undo) in [
        (
            "UPDATE customers.contacts SET deleted_at = now() WHERE name = 'Pedro Inventado'",
            "UPDATE customers.contacts SET deleted_at = NULL WHERE name = 'Pedro Inventado'",
        ),
        (
            "UPDATE customers.departure_contacts SET left_at = NULL WHERE contact_id = \
             (SELECT id FROM customers.contacts WHERE name = 'Pedro Inventado')",
            "UPDATE customers.contacts SET whatsapp = '+5562900000000' WHERE name = 'Pedro Inventado'",
        ),
    ] {
        let changed = sqlx::query(sql).execute(&asked.pool).await.unwrap();
        assert_eq!(changed.rows_affected(), 1, "{sql}");
        assert!(found(&asked, "Pedro Inventado").await.is_empty(), "{sql}");
        sqlx::query(undo).execute(&asked.pool).await.unwrap();
    }
    assert_eq!(
        found(&asked, "Pedro Inventado").await,
        ["Pedro Inventado Filho"],
        "only with another number"
    );
}

#[sqlx::test(migrations = false)]
async fn the_name_of_who_asks_is_not_audited(pool: PgPool) {
    let asked = family(pool, &["Ana Inventada"], &[]).await;
    sqlx::query("DELETE FROM kernel.outbox")
        .execute(&asked.pool)
        .await
        .unwrap();
    assert_eq!(found(&asked, "Ana Inventada").await.len(), 1);
    assert!(found(&asked, "Pessoa Estranha").await.is_empty());
    let audited = "SELECT string_agg(payload::text, ' ') FROM kernel.outbox";
    let audited = text(&asked.pool, audited).await;
    for word in ["Inventada", "Estranha", SHARED] {
        assert!(!audited.contains(word), "{audited}");
    }
}

#[sqlx::test(migrations = false)]
async fn who_left_reads_the_short_names_when_they_differ(pool: PgPool) {
    let asked = family(pool, &["Ana Inventada", "Rui Inventado"], &[]).await;
    let (status, answer) = asked.looks_for(&asked.people[1], SHARED).await;
    assert_eq!(status, 200, "{answer}");
    let rows = answer["data"].as_array().unwrap().iter();
    let mut names: Vec<_> = rows.map(|row| row["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(names, ["Ana I.", "Rui I."]);
}
