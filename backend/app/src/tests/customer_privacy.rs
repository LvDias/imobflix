use super::*;

#[sqlx::test(migrations = false)]
async fn a_merged_and_anonymized_person_leaves_nothing_in_the_database_nor_in_the_audit(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let api =
        async |method: &str, uri: &str, body| call(&router, &session, method, uri, body).await;

    let kept = json!({ "name": "Reservado Curto", "whatsapp": "62987654321" });
    let (_, kept) = api("POST", "/api/contacts", kept).await;
    let kept = kept["data"]["id"].as_str().unwrap().to_string();
    let other = json!({
        "name": "Nome Reservado", "whatsapp": "62987654321", "email": "reservado@example.com",
        "document": { "type": "cpf", "value": "111.444.777-35" }, "rg": "7654321",
        "rg_issuer": "Órgão Reservado", "birth_date": "1971-08-19", "notes": "Anotação reservada",
    });
    let (_, other) = api("POST", "/api/contacts", other).await;
    let other = other["data"]["id"].as_str().unwrap().to_string();
    let card = json!({ "contact_id": other, "description": "Descrição reservada" });
    let (status, card) = api("POST", "/api/deals", card).await;
    assert_eq!(status, 201, "{card}");
    let deal = card["data"]["id"].as_str().unwrap().to_string();
    let item = json!({ "text": "Item reservado" });
    let checklist = format!("/api/deals/{deal}/checklist");
    assert_eq!(api("POST", &checklist, item).await.0, 201);

    let merge = format!("/api/contacts/{kept}/merge");
    let body = json!({ "version": 1, "other_id": other, "other_version": 1 });
    let (status, merged) = api("POST", &merge, body).await;
    assert_eq!(status, 200, "{merged}");
    let exports = format!("/api/contacts/{kept}/exports");
    let (status, export) = api("POST", &exports, json!({})).await;
    assert_eq!(status, 200, "{export}");
    let data = &export["data"];
    assert_eq!(data["contact"]["document"]["number"], "11144477735");
    assert_eq!(data["merged_contacts"][0]["name"], "Nome Reservado");
    assert_eq!(data["deals"][0]["checklist"][0]["text"], "Item reservado");
    let anonymize = format!("/api/contacts/{kept}/anonymize");
    let name = json!({ "name": "reservado curto" });
    assert_eq!(api("POST", &anonymize, name).await.0, 204);
    let (_, shown) = api("GET", &format!("/api/contacts/{kept}"), json!({})).await;
    assert_eq!(shown["data"]["name"], "Pessoa removida");

    dispatch_all(&pool).await;
    let actions: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit.records WHERE entity = 'contact' ORDER BY action",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        actions,
        [
            "created", "created", "deleted", "deleted", "revealed", "updated"
        ]
    );
    let stored: String = sqlx::query_scalar(
        "SELECT (SELECT string_agg(payload::text, ' ') FROM kernel.outbox) \
         || (SELECT string_agg(changes::text, ' ') FROM audit.records) \
         || (SELECT string_agg(t::text, ' ') FROM customers.contacts t) \
         || (SELECT string_agg(t::text, ' ') FROM customers.deals t) \
         || (SELECT string_agg(t::text, ' ') FROM customers.activities t) \
         || (SELECT string_agg(t::text, ' ') FROM customers.deal_checklist_items t)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for original in [
        "reservad",
        "987654321",
        "11144477735",
        "111.444.777-35",
        "7654321",
        "1971-08-19",
        "19/08/1971",
    ] {
        assert!(
            !stored.to_lowercase().contains(original),
            "{original}: {stored}"
        );
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn only_owner_and_admin_merge_export_and_anonymize_and_only_in_their_workspace(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let contact = json!({ "name": "Caio Inventado", "whatsapp": "62900000003" });
    let (_, contact) = call(&router, &ana, "POST", "/api/contacts", contact).await;
    let id = contact["data"]["id"].as_str().unwrap();
    let bia = Person::bia(&pool, "owner").await;
    let session = bia.sign_in(&router).await;
    for (role, expected) in [
        ("owner", 404),
        ("admin", 404),
        ("broker", 403),
        ("finance", 403),
        ("assistant", 403),
    ] {
        sqlx::query("UPDATE auth.members SET role = $2 WHERE user_id = $1")
            .bind(bia.user_id)
            .bind(role)
            .execute(&pool)
            .await
            .unwrap();
        for (action, body) in [
            (
                "merge",
                json!({ "version": 1, "other_id": Uuid::now_v7(), "other_version": 1 }),
            ),
            ("exports", json!({})),
            ("anonymize", json!({ "name": "Caio Inventado" })),
        ] {
            let uri = format!("/api/contacts/{id}/{action}");
            let (status, _) = call(&router, &session, "POST", &uri, body).await;
            assert_eq!(status, expected, "{role} {action}");
        }
    }
    let (status, _) = call(
        &router,
        &ana,
        "GET",
        &format!("/api/contacts/{id}"),
        json!({}),
    )
    .await;
    assert_eq!(status, 200);
}
