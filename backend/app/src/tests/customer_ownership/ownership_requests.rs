use super::*;

async fn ask(router: &Router, session: &str, contact: Uuid) -> (u16, Value) {
    let uri = format!("/api/contacts/{contact}/ownership-requests");
    let body = json!({ "reason": "Conheci numa visita" });
    call(router, session, "POST", &uri, body).await
}

async fn answer(router: &Router, session: &str, request: Uuid, verb: &str) -> (u16, Value) {
    let uri = format!("/api/ownership-requests/{request}/{verb}");
    call(router, session, "POST", &uri, Value::Null).await
}

async fn origin(router: &Router, session: &str, contact: Uuid) -> Value {
    let (status, read) = get_as(router, session, &format!("/api/contacts/{contact}")).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    read["data"]["origin"].clone()
}

async fn hand_over(router: &Router, session: &str, contact: Uuid, member: Uuid) {
    let uri = format!("/api/contacts/{contact}");
    let body = with_version(router, session, &uri, json!({ "assignee_id": member })).await;
    let (status, answer) = call(router, session, "PUT", &format!("{uri}/assignee"), body).await;
    assert_eq!(status, 200, "{answer}");
}

async fn with_cpf(router: &Router, session: &str, ownership: &str) -> Uuid {
    let body = json!({
        "name": "Com CPF", "whatsapp": "62987654321", "ownership": ownership,
        "document": { "type": "cpf", "value": "52998224725" },
    });
    create(router, session, "/api/contacts", body).await
}

async fn status_of(pool: &PgPool, request: Uuid) -> String {
    let sql = "SELECT status || CASE WHEN answered_by_member_id IS NULL THEN ' alone' ELSE '' END \
               FROM customers.ownership_requests WHERE id = $1";
    let status = sqlx::query_scalar(sql).bind(request);
    status.fetch_one(pool).await.unwrap()
}

fn message(answer: &(u16, Value)) -> &str {
    assert_eq!(answer.0, 409, "{}", answer.1);
    answer.1["error"]["message"].as_str().unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_customer_changes_hands_only_when_the_other_side_accepts(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let member = member_of(&pool, &bia).await;
    let body = json!({ "name": "Cliente", "whatsapp": "62987654321", "ownership": "me", "profession": "Médica" });
    let contact = create(&router, &of_bia, "/api/contacts", body).await;
    let uri = format!("/api/contacts/{contact}");
    let body = json!({ "version": 1, "profession": "Dentista" });
    assert_eq!(call(&router, &of_ana, "PATCH", &uri, body).await.0, 200);
    let kept = "SELECT count(*) FROM customers.contact_data_facts WHERE kept_value IS NOT NULL";
    let count = async |sql| -> i64 { sqlx::query_scalar(sql).fetch_one(&pool).await.unwrap() };
    assert_eq!(count(kept).await, 1);

    let request = id_of(&ask(&router, &of_bia, contact).await.1);
    for session in [&of_bia, &of_ana] {
        let again = ask(&router, session, contact).await;
        assert_eq!(
            message(&again),
            "Já existe um pedido aberto para este cliente."
        );
    }
    for (session, can_answer, can_cancel) in [(&of_ana, true, false), (&of_bia, false, true)] {
        let (_, listed) = get_as(&router, session, "/api/ownership-requests?status=open").await;
        let listed = &listed["data"][0];
        assert_eq!(listed["contact_name"], "Cliente");
        assert_eq!(listed["reason"], "Conheci numa visita");
        assert_eq!(
            (&listed["to"], &listed["broker_id"]),
            (&json!("agency"), &json!(member))
        );
        let open = json!({ "id": request, "to": "agency", "can_answer": can_answer, "can_cancel": can_cancel });
        assert_eq!(
            origin(&router, session, contact).await["open_request"],
            open
        );
        assert_eq!(
            (&listed["can_answer"], &listed["can_cancel"]),
            (&json!(can_answer), &json!(can_cancel))
        );
    }
    for (session, verb, status) in [
        (&of_bia, "accept", 403),
        (&of_bia, "refuse", 403),
        (&of_ana, "cancel", 403),
        (&of_caio, "accept", 404),
        (&of_ana, "accept", 204),
    ] {
        let (answered, body) = answer(&router, session, request, verb).await;
        assert_eq!(answered, status, "{verb} {body}");
    }
    let again = answer(&router, &of_ana, request, "refuse").await;
    assert_eq!(message(&again), "Este pedido não vale mais.");
    let now = origin(&router, &of_bia, contact).await;
    assert_eq!(
        (&now["ownership"], &now["owner_id"]),
        (&json!("agency"), &Value::Null)
    );
    assert_eq!(
        (&now["assignee_id"], &now["open_request"]),
        (&json!(member), &Value::Null)
    );
    assert_eq!(count(kept).await, 0);

    let back = id_of(&ask(&router, &of_ana, contact).await.1);
    assert_eq!(answer(&router, &of_bia, back, "refuse").await.0, 204);
    let now = origin(&router, &of_bia, contact).await;
    assert_eq!(now["ownership"], "agency");
    let back = id_of(&ask(&router, &of_ana, contact).await.1);
    assert_eq!(answer(&router, &of_bia, back, "accept").await.0, 204);
    let now = origin(&router, &of_bia, contact).await;
    assert_eq!(
        (&now["ownership"], &now["owner_id"]),
        (&json!("broker"), &json!(member))
    );

    let (_, timeline) = get_as(&router, &of_bia, &format!("{uri}/timeline")).await;
    let timeline = timeline.to_string();
    let (_, export) = call(
        &router,
        &of_ana,
        "POST",
        &format!("{uri}/exports"),
        Value::Null,
    )
    .await;
    let exported = export["data"]["ownership_requests"].as_array().unwrap();
    assert_eq!(exported.len(), 3, "{export}");
    assert_eq!(exported[0]["status"], "accepted");
    assert_eq!(exported[0]["reason"], "Conheci numa visita");
    for kind in ["ownership_requested", "ownership_answered"] {
        assert_eq!(timeline.matches(kind).count(), 3, "{timeline}");
    }
    assert!(!timeline.contains("visita"));
    let told = "SELECT count(*) FROM kernel.outbox WHERE payload::text LIKE '%visita%'";
    assert_eq!(count(told).await, 0);
    let audited =
        "SELECT count(*) FROM kernel.outbox WHERE payload->'changes' ? 'ownership_request'";
    assert_eq!(count(audited).await, 6);
}

#[sqlx::test(migrations = false)]
async fn a_repeated_document_is_told_only_to_who_sees_both(pool: PgPool) {
    const REPEATED: &str =
        "Já existe outro cadastro com este documento do mesmo lado. Una os dois cadastros antes.";
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let contact = with_cpf(&router, &of_bia, "me").await;
    let own = with_cpf(&router, &of_bia, "agency").await;
    assert_eq!(message(&ask(&router, &of_bia, contact).await), REPEATED);
    assert_eq!(message(&ask(&router, &of_ana, own).await), REPEATED);

    let attends = member_of(&pool, &caio).await;
    hand_over(&router, &of_ana, contact, attends).await;
    let request = id_of(&ask(&router, &of_ana, contact).await.1);
    with_cpf(&router, &of_caio, "agency").await;
    let answered = answer(&router, &of_bia, request, "accept").await;
    assert_eq!(message(&answered), "Este pedido não vale mais.");
    assert_eq!(status_of(&pool, request).await, "cancelled alone");
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kernel.outbox WHERE payload->'changes'->>'repeated_document' = 'true'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);

    assert_eq!(message(&ask(&router, &of_ana, contact).await), REPEATED);
    let (status, asked) = ask(&router, &of_bia, contact).await;
    assert_eq!(status, 201, "{asked}");
    let request = id_of(&asked);
    assert_eq!(
        message(&answer(&router, &of_ana, request, "accept").await),
        REPEATED
    );
    assert_eq!(status_of(&pool, request).await, "open alone");
    assert_eq!(
        origin(&router, &of_bia, contact).await["ownership"],
        "broker"
    );
}

#[sqlx::test(migrations = false)]
async fn what_makes_a_request_lose_its_sense_closes_it(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let register =
        async |name: &str, ownership| register(&router, &of_bia, name, Some(ownership)).await;
    let [kept, removed] = [register("Fica", "me").await, register("Sai", "me").await];
    let request = id_of(&ask(&router, &of_bia, removed).await.1);
    let merge = async || {
        let body = json!({ "version": 1, "other_id": removed, "other_version": 1 });
        call(
            &router,
            &of_bia,
            "POST",
            &format!("/api/contacts/{kept}/merge"),
            body,
        )
        .await
    };
    let refused = merge().await;
    assert!(message(&refused).starts_with("Há um pedido aberto"));
    assert_eq!(answer(&router, &of_bia, request, "cancel").await.0, 204);
    let (status, merged) = merge().await;
    assert_eq!(status, 200, "{merged}");
    let (_, listed) = get_as(&router, &of_bia, "/api/ownership-requests").await;
    assert_eq!(listed["data"][0]["contact_id"], json!(kept));

    let gone = register("Removido", "me").await;
    let request = id_of(&ask(&router, &of_bia, gone).await.1);
    let uri = format!("/api/contacts/{gone}");
    let (status, deleted) = call(&router, &of_bia, "DELETE", &uri, Value::Null).await;
    assert_eq!(status, 200, "{deleted}");
    assert_eq!(status_of(&pool, request).await, "cancelled alone");
    let (_, listed) = get_as(&router, &of_ana, "/api/ownership-requests").await;
    let listed = &listed["data"][0];
    assert_eq!(
        (&listed["contact_name"], &listed["reason"]),
        (&Value::Null, &Value::Null)
    );

    let attended = register("Atendido", "agency").await;
    let request = id_of(&ask(&router, &of_bia, attended).await.1);
    hand_over(&router, &of_ana, attended, member_of(&pool, &caio).await).await;
    assert_eq!(status_of(&pool, request).await, "cancelled alone");
    let (_, listed) = get_as(&router, &of_bia, "/api/ownership-requests").await;
    let listed = &listed["data"][0];
    assert_eq!(
        (&listed["id"], &listed["contact_name"]),
        (&json!(request), &Value::Null)
    );

    assert_eq!(listed["reason"], Value::Null);
    let (_, of_owner) = get_as(&router, &of_ana, "/api/ownership-requests").await;
    assert_eq!(of_owner["data"][0]["reason"], "Conheci numa visita");

    let erased = register("Apagado", "agency").await;
    let request = id_of(&ask(&router, &of_bia, erased).await.1);
    let uri = format!("/api/contacts/{erased}/anonymize");
    let (status, answer) = call(&router, &of_ana, "POST", &uri, json!({ "name": "Apagado" })).await;
    assert!((200..300).contains(&status), "{status} {answer}");
    assert_eq!(status_of(&pool, request).await, "cancelled alone");
    let reason: Option<String> =
        sqlx::query_scalar("SELECT reason FROM customers.ownership_requests WHERE id = $1")
            .bind(request)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(reason, None);
    let audited: Vec<String> = sqlx::query_scalar(
        "SELECT payload->>'action' FROM kernel.outbox \
         WHERE payload->'changes'->>'ownership_request' = 'cancelled' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audited, ["updated", "deleted", "updated", "deleted"]);
}

#[sqlx::test(migrations = false)]
async fn at_the_same_moment_only_one_request_opens_and_only_one_answer_counts(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = register(&router, &of_bia, "Cliente", Some("me")).await;
    let asked = tokio::join!(
        ask(&router, &of_bia, contact),
        ask(&router, &of_ana, contact)
    );
    let mut statuses = [asked.0.0, asked.1.0];
    statuses.sort();
    assert_eq!(statuses, [201, 409]);
    let (asker, other, asked) = match asked.0.0 {
        201 => (&of_bia, &of_ana, asked.0.1),
        _ => (&of_ana, &of_bia, asked.1.1),
    };
    let request = id_of(&asked);
    let answered = tokio::join!(
        answer(&router, other, request, "accept"),
        answer(&router, other, request, "refuse"),
        answer(&router, asker, request, "cancel"),
    );
    let mut statuses = [answered.0.0, answered.1.0, answered.2.0];
    statuses.sort();
    assert_eq!(statuses, [204, 409, 409]);
    let is_agency = origin(&router, &of_ana, contact).await["ownership"] == "agency";
    assert_eq!(is_agency, answered.0.0 == 204);
}

#[sqlx::test(migrations = false)]
async fn the_app_role_never_rewrites_who_asked_nor_deletes_a_request(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    for sql in [
        "UPDATE customers.ownership_requests SET side = 'agency'",
        "UPDATE customers.ownership_requests SET to_member_id = NULL",
        "UPDATE customers.ownership_requests SET requested_by_member_id = id",
        "DELETE FROM customers.ownership_requests",
    ] {
        let refused = sqlx::query(sql).execute(&app).await.unwrap_err();
        let code = refused.as_database_error().unwrap().code().unwrap();
        assert_eq!(code, "42501", "{sql}");
    }
}
