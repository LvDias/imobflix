use super::*;

async fn ask(router: &Router, session: &str, contact: Uuid) -> (u16, Value) {
    let uri = format!("/api/contacts/{contact}/ownership-requests");
    let body = json!({ "reason": "Conheci numa visita" });
    call(router, session, "POST", &uri, body).await
}

async fn answer(router: &Router, session: &str, request: Uuid, verb: &str) -> (u16, Value) {
    let body = if verb == "accept" {
        let (_, listed) = get_as(router, session, "/api/ownership-requests?per_page=100").await;
        let rows = listed["data"].as_array().unwrap();
        let row = rows.iter().find(|row| row["id"] == json!(request));
        let contact = row.map_or(Uuid::now_v7(), |row| {
            row["contact_id"].as_str().unwrap().parse().unwrap()
        });
        let (_, read) = get_as(router, session, &format!("/api/contacts/{contact}")).await;
        json!({ "version": read["data"]["version"].as_i64().unwrap_or(0) })
    } else {
        Value::Null
    };
    let uri = format!("/api/ownership-requests/{request}/{verb}");
    call(router, session, "POST", &uri, body).await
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
        let open = &origin(&router, session, contact).await["open_request"];
        for field in [
            "id",
            "to",
            "requested_by_id",
            "reason",
            "created_at",
            "can_answer",
            "can_cancel",
        ] {
            assert!(!open[field].is_null(), "{field}");
            assert_eq!(open[field], listed[field], "{field}");
        }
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
    const AT_AGENCY: &str = "A imobiliária já tem um cadastro com este documento e o mesmo responsável. Troque o responsável de um dos dois e tente de novo.";
    const AT_BROKER: &str = "Este corretor já tem um cadastro com este documento. Este cliente não pode passar para ele.";
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let contact = with_cpf(&router, &of_bia, "me").await;
    let own = with_cpf(&router, &of_bia, "agency").await;
    assert_eq!(message(&ask(&router, &of_bia, contact).await), AT_AGENCY);
    assert_eq!(message(&ask(&router, &of_ana, own).await), AT_BROKER);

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
    let authors: Vec<Option<Uuid>> = sqlx::query_scalar(
        "SELECT author_id FROM customers.activities WHERE kind = 'ownership_answered'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(authors, [None]);

    assert_eq!(message(&ask(&router, &of_ana, contact).await), AT_AGENCY);
    let (status, asked) = ask(&router, &of_bia, contact).await;
    assert_eq!(status, 201, "{asked}");
    let request = id_of(&asked);
    assert_eq!(
        message(&answer(&router, &of_ana, request, "accept").await),
        AT_AGENCY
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
async fn two_answers_that_wait_for_the_same_customer_never_both_count(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    for (rival, verb) in [
        (&of_ana, "accept"),
        (&of_ana, "refuse"),
        (&of_bia, "cancel"),
    ] {
        let contact = register(&router, &of_bia, "Cliente", Some("me")).await;
        let request = id_of(&ask(&router, &of_bia, contact).await.1);
        let mut other = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
            .bind(contact)
            .execute(&mut *other)
            .await
            .unwrap();
        let release = async {
            wait_for_locks(&pool, 2).await;
            other.rollback().await.unwrap();
        };
        let (accepted, rivaled, ()) = tokio::join!(
            answer(&router, &of_ana, request, "accept"),
            answer(&router, rival, request, verb),
            release,
        );
        let answers = [&accepted, &rivaled];
        let counted = answers.iter().filter(|answer| answer.0 == 204).count();
        assert_eq!(counted, 1, "{verb} {answers:?}");
        let lost = answers.into_iter().find(|answer| answer.0 != 204).unwrap();
        assert_eq!(message(lost), "Este pedido não vale mais.", "{verb}");
        let written: Vec<String> = sqlx::query_scalar(
            "SELECT details->'ownership'->>'status' FROM customers.activities \
             WHERE kind = 'ownership_answered' AND contact_id = $1",
        )
        .bind(contact)
        .fetch_all(&pool)
        .await
        .unwrap();
        let has_moved = accepted.0 == 204 || verb == "accept";
        let status = match (has_moved, verb) {
            (true, _) => "accepted",
            (_, "refuse") => "refused",
            _ => "cancelled",
        };
        assert_eq!(written, [status], "{verb}");
        assert_eq!(status_of(&pool, request).await, status);
        let ownership = origin(&router, &of_ana, contact).await["ownership"].clone();
        assert_eq!(ownership == "agency", has_moved, "{verb}");
    }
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

#[sqlx::test(migrations = false)]
async fn the_agency_asks_for_a_customer_and_who_attends_one_asks_for_it(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let of_broker = register(&router, &of_bia, "Da Bia", Some("me")).await;
    let request = id_of(&ask(&router, &of_ana, of_broker).await.1);
    assert_eq!(answer(&router, &of_bia, request, "accept").await.0, 204);
    let now = origin(&router, &of_bia, of_broker).await;
    assert_eq!(now["ownership"], "agency");
    let request = id_of(&ask(&router, &of_bia, of_broker).await.1);
    assert_eq!(answer(&router, &of_ana, request, "accept").await.0, 204);
    let now = origin(&router, &of_bia, of_broker).await;
    assert_eq!(now["owner_id"], json!(member_of(&pool, &bia).await));

    let of_owner = register(&router, &of_ana, "Da Ana", Some("me")).await;
    let alone = ask(&router, &of_ana, of_owner).await;
    assert_eq!(
        message(&alone),
        "Precisa de outro administrador para responder."
    );
    sqlx::query("UPDATE auth.members SET role = 'admin' WHERE user_id = $1")
        .bind(caio.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let request = id_of(&ask(&router, &of_ana, of_owner).await.1);
    assert_eq!(answer(&router, &of_ana, request, "accept").await.0, 403);
    assert_eq!(answer(&router, &of_bia, request, "accept").await.0, 404);
    assert_eq!(answer(&router, &of_caio, request, "accept").await.0, 204);
}

#[sqlx::test(migrations = false)]
async fn a_repeated_document_that_arrives_during_the_acceptance_changes_nothing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    for (ownership, document, asks, answers) in [
        ("me", "52998224725", &of_bia, &of_ana),
        ("agency", "11144477735", &of_ana, &of_bia),
    ] {
        let body = json!({
            "name": "Com CPF", "whatsapp": "62987654321", "ownership": ownership,
            "document": { "type": "cpf", "value": document },
        });
        let contact = create(&router, &of_bia, "/api/contacts", body).await;
        let request = id_of(&ask(&router, asks, contact).await.1);
        let before = origin(&router, &of_bia, contact).await;

        let mut other = pool.begin().await.unwrap();
        sqlx::query(
            "INSERT INTO customers.contacts (id, workspace_id, version, contact_type, name, whatsapp, document_type, \
             document, profiles, first_contact_on, legal_basis, ownership, owner_member_id, \
             assignee_member_id, created_at, updated_at) \
             SELECT $2, workspace_id, 1, contact_type, 'Outro', whatsapp, document_type, document, profiles, \
             first_contact_on, legal_basis, CASE ownership WHEN 'broker' THEN 'agency' ELSE 'broker' END, \
             CASE ownership WHEN 'agency' THEN assignee_member_id END, assignee_member_id, now(), now() \
             FROM customers.contacts WHERE id = $1",
        )
        .bind(contact)
        .bind(Uuid::now_v7())
        .execute(&mut *other)
        .await
        .unwrap();
        let finish = async {
            wait_for_a_lock(&pool).await;
            other.commit().await.unwrap();
        };
        let (answered, ()) = tokio::join!(answer(&router, answers, request, "accept"), finish);
        assert_eq!(
            (answered.0, &answered.1["error"]["code"]),
            (409, &json!("conflict"))
        );
        assert_eq!(status_of(&pool, request).await, "open alone");
        assert_eq!(origin(&router, &of_bia, contact).await, before);
        let again = answer(&router, answers, request, "accept").await;
        assert!(
            message(&again).contains("já tem um cadastro com este documento"),
            "{}",
            again.1
        );
        if ownership == "me" {
            hand_over(&router, &of_ana, contact, member_of(&pool, &caio).await).await;
            assert_eq!(answer(&router, answers, request, "accept").await.0, 204);
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_list_goes_page_by_page_and_counts_only_what_the_person_sees(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let mut newest_first = Vec::new();
    for session in [&of_bia, &of_caio, &of_bia, &of_bia, &of_caio] {
        let contact = register(&router, session, "Cliente", Some("me")).await;
        newest_first.insert(0, id_of(&ask(&router, session, contact).await.1));
    }
    assert_eq!(
        answer(&router, &of_bia, newest_first[1], "cancel").await.0,
        204
    );
    let list = async |session: &str, query: &str| {
        let (status, page) = get_as(
            &router,
            session,
            &format!("/api/ownership-requests?{query}"),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let rows = page["data"].as_array().unwrap().iter();
        let ids: Vec<Uuid> = rows
            .map(|row| row["id"].as_str().unwrap().parse().unwrap())
            .collect();
        (ids, page["meta"]["total"].as_u64().unwrap())
    };
    let mut read = Vec::new();
    for (page, size) in [(1, 2), (2, 2), (3, 1)] {
        let (ids, total) = list(&of_ana, &format!("per_page=2&page={page}")).await;
        assert_eq!((ids.len(), total), (size, 5));
        read.extend(ids);
    }
    assert_eq!(read, newest_first);
    let of_bia_only = [newest_first[1], newest_first[2], newest_first[4]];
    assert_eq!(list(&of_bia, "").await, (of_bia_only.to_vec(), 3));
    assert_eq!(
        list(&of_bia, "status=open&per_page=1").await,
        (vec![newest_first[2]], 2)
    );
    assert_eq!(
        list(&of_ana, "status=cancelled").await,
        (vec![newest_first[1]], 1)
    );
}

#[sqlx::test(migrations = false)]
async fn accepting_and_merging_at_the_same_moment_never_both_count(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let kept = register(&router, &of_bia, "Fica", Some("me")).await;
    let asked = register(&router, &of_bia, "Pedido", Some("me")).await;
    let request = id_of(&ask(&router, &of_bia, asked).await.1);
    let body = json!({ "version": 1, "other_id": asked, "other_version": 1 });
    let uri = format!("/api/contacts/{kept}/merge");
    let (accepted, merged) = tokio::join!(
        answer(&router, &of_ana, request, "accept"),
        call(&router, &of_bia, "POST", &uri, body),
    );
    assert_eq!((accepted.0, merged.0), (204, 409), "{}", merged.1);
    assert_eq!(origin(&router, &of_bia, asked).await["ownership"], "agency");
}

#[sqlx::test(migrations = false)]
async fn a_customer_that_changed_since_it_was_shown_is_not_accepted(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = register(&router, &of_bia, "Cliente", Some("me")).await;
    let request = id_of(&ask(&router, &of_ana, contact).await.1);
    hand_over(&router, &of_ana, contact, member_of(&pool, &caio).await).await;
    let uri = format!("/api/ownership-requests/{request}/accept");
    for (body, status) in [(json!({ "version": 1 }), 409), (json!({}), 422)] {
        let refused = call(&router, &of_bia, "POST", &uri, body).await;
        assert_eq!(refused.0, status, "{}", refused.1);
    }
    assert_eq!(status_of(&pool, request).await, "open alone");
    assert_eq!(
        origin(&router, &of_bia, contact).await["ownership"],
        "broker"
    );
    assert_eq!(answer(&router, &of_bia, request, "accept").await.0, 204);
    let (status, _) = get_as(&router, &of_bia, &format!("/api/contacts/{contact}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn what_waits_for_a_person_is_what_the_whole_list_says_they_can_answer(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    sqlx::query("UPDATE auth.members SET role = 'admin' WHERE user_id = $1")
        .bind(caio.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let mut requests = Vec::new();
    for (brings, asks) in [
        (&of_bia, &of_bia),
        (&of_bia, &of_ana),
        (&of_caio, &of_caio),
        (&of_caio, &of_ana),
        (&of_bia, &of_caio),
        (&of_bia, &of_bia),
    ] {
        let contact = register(&router, brings, "Cliente", Some("me")).await;
        requests.push(id_of(&ask(&router, asks, contact).await.1));
    }
    let attended = register(&router, &of_caio, "Atendido pela Bia", Some("me")).await;
    hand_over(&router, &of_ana, attended, member_of(&pool, &bia).await).await;
    requests.push(id_of(&ask(&router, &of_ana, attended).await.1));
    assert_eq!(answer(&router, &of_ana, requests[5], "refuse").await.0, 204);

    for (session, waiting) in [
        (&of_ana, vec![2, 0]),
        (&of_caio, vec![6, 3, 0]),
        (&of_bia, vec![4, 1]),
    ] {
        let (_, all) = get_as(&router, session, "/api/ownership-requests?per_page=100").await;
        let (_, page) = get_as(&router, session, "/api/ownership-requests?answerable=true").await;
        let rows = all["data"].as_array().unwrap().iter();
        let said: Vec<&Value> = rows.filter(|row| row["can_answer"] == true).collect();
        assert_eq!(
            page["data"].as_array().unwrap().iter().collect::<Vec<_>>(),
            said
        );
        assert_eq!(page["meta"]["total"], json!(waiting.len()));
        let ids: Vec<_> = said.iter().map(|row| row["id"].clone()).collect();
        let expected: Vec<_> = waiting
            .iter()
            .map(|index| json!(requests[*index]))
            .collect();
        assert_eq!(ids, expected);
    }
}

#[sqlx::test(migrations = false)]
async fn a_customer_that_goes_to_a_broker_by_request_is_not_to_review(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let to_review = async || {
        let (_, page) = get_as(&router, &of_ana, "/api/contacts/ownership-reviews").await;
        page["meta"]["total"].clone()
    };
    for whatsapp in ["62987650001", "62987650002"] {
        if whatsapp.ends_with('2') {
            let older =
                json!({ "name": "Mais antigo", "whatsapp": whatsapp, "ownership": "agency" });
            create(&router, &of_ana, "/api/contacts", older).await;
        }
        let body = json!({ "name": "Cliente", "whatsapp": whatsapp, "ownership": "agency" });
        let contact = create(&router, &of_bia, "/api/contacts", body).await;
        let request = id_of(&ask(&router, &of_bia, contact).await.1);
        assert_eq!(answer(&router, &of_ana, request, "accept").await.0, 204);
        assert_eq!(
            origin(&router, &of_bia, contact).await["ownership"],
            "broker"
        );
        assert_eq!(to_review().await, 0, "{whatsapp}");
    }
    let body = json!({ "name": "Novo", "whatsapp": "62987650002", "ownership": "me" });
    create(&router, &of_bia, "/api/contacts", body).await;
    assert_eq!(to_review().await, 1);
}
