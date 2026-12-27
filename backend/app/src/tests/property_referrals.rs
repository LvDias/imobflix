use super::agency_property_people::{Team, refused};
use super::customer_referrals::switched;
use super::property_owners::{anonymize, contact, property, set_owners, shown_to_go};
use super::property_rentals::{one_after_the_other, one_after_the_other_at};
use super::*;

const HIDDEN: &str = "A indicação deste imóvel já foi registrada e você não pode mudar. Fale com o titular ou um administrador da conta.";

fn person(name: &str) -> Value {
    json!({ "name": name, "whatsapp": "62900000008" })
}

fn by(referrer: &str) -> Value {
    json!({ "referrer_id": referrer, "note": "Vizinha da casa" })
}

/// Everything stored of the referrals, of the history and of the audit.
async fn stored(pool: &PgPool) -> String {
    dispatch_all(pool).await;
    let stored = "SELECT concat((SELECT string_agg(t::text, ' ') FROM properties.referrals t), \
                  (SELECT string_agg(t::text, ' ') FROM properties.history t), \
                  (SELECT string_agg(changes::text, ' ') FROM audit.records))";
    sqlx::query_scalar(stored).fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn off_no_property_says_who_referred_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    for is_on in [false, true] {
        let router = switched(&app, DepartureSwitches::default(), is_on);
        let session = ana.sign_in(&router).await;
        let rosa = contact(&router, &session, person("Rosa Indica")).await;
        let id = property(&router, &session, json!({})).await;
        let uri = format!("/api/properties/{id}");
        let (_, shown) = get_as(&router, &session, &uri).await;
        let told = shown["data"].get("has_referrals");
        assert_eq!(told, is_on.then_some(&json!(true)));
        let referral = format!("{uri}/referral");
        let read = get_as(&router, &session, &referral).await.0;
        assert_eq!(read, if is_on { 200 } else { 404 });
        let saved = call(&router, &session, "PUT", &referral, by(&rosa)).await.0;
        assert_eq!(saved, if is_on { 204 } else { 404 });
        let list = format!("/api/properties/referred-by/{rosa}");
        let listed = get_as(&router, &session, &list).await.0;
        assert_eq!(listed, if is_on { 200 } else { 404 });
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_referral_of_a_property_is_recorded_changed_marked_and_removed(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let rosa = contact(&router, &session, person("Rosa Indica")).await;
    let bento = contact(&router, &session, person("Bento Indica")).await;
    let id = property(&router, &session, json!({})).await;
    let one = format!("/api/properties/{id}");
    let uri = format!("{one}/referral");
    let send = async |method: &str, end: &str, body: Value| {
        call(&router, &session, method, &format!("{uri}{end}"), body).await
    };
    let read = async || get_as(&router, &session, &uri).await.1["data"].clone();
    assert_eq!(read().await, Value::Null);

    assert_eq!(send("PUT", "", by(&rosa)).await.0, 204);
    let shown = read().await["details"].clone();
    let recorded_at = shown["recorded_at"].clone();
    assert!(recorded_at.is_string());
    let expected = json!({
        "version": 1, "state": "in_progress",
        "referrer": { "id": rosa, "name": "Rosa Indica", "is_anonymized": false },
        "note": "Vizinha da casa", "invalid_reason": null, "recorded_at": recorded_at,
        "recorded_by": "Pessoa Inventada", "registered_on": null, "is_old": false,
    });
    assert_eq!(shown, expected);
    // Two tabs, or an answer that was lost: the second one neither records nor changes.
    refused(&send("PUT", "", by(&bento)).await, 409, "conflict");

    let change = json!({ "referrer_id": bento, "version": 1 });
    refused(&send("PUT", "", change).await, 422, "reason");
    let change = json!({ "referrer_id": bento, "version": 1, "reason": "Disse o nome errado" });
    assert_eq!(send("PUT", "", change.clone()).await.0, 204);
    refused(&send("PUT", "", change).await, 409, "conflict");
    let shown = read().await["details"].clone();
    assert_eq!(shown["recorded_at"], recorded_at);
    assert_eq!(shown["note"], Value::Null);

    // The property is the one that says how it went, and its version is not of the referral.
    let list = format!("/api/properties/referred-by/{bento}");
    for (version, status, state, succeeded) in [
        (1, "sold", "succeeded", 1),
        (2, "off_market", "not_advanced", 0),
        (3, "available", "in_progress", 0),
    ] {
        let body = json!({ "version": version, "status": status });
        let set = call(&router, &session, "PUT", &format!("{one}/status"), body).await;
        assert!(set.0 < 300, "{}", set.1);
        assert_eq!(read().await["details"]["state"], state);
        let (_, listed) = get_as(&router, &session, &list).await;
        assert_eq!(listed["data"][0]["property_id"], json!(id));
        assert_eq!(listed["data"][0]["state"], state);
        assert_eq!(listed["succeeded"], succeeded);
        assert_eq!(listed["meta"]["total"], 1);
    }

    let mark = json!({ "version": 2, "is_valid": false });
    refused(&send("PUT", "/validity", mark).await, 422, "reason");
    let mark = json!({ "version": 2, "is_valid": false, "reason": "Já anunciava com a gente" });
    assert_eq!(send("PUT", "/validity", mark).await.0, 204);
    let shown = read().await["details"].clone();
    assert_eq!(shown["state"], "invalid");
    assert_eq!(shown["invalid_reason"], "Já anunciava com a gente");
    let mark = json!({ "version": 3, "is_valid": true });
    assert_eq!(send("PUT", "/validity", mark).await.0, 204);
    let shown = read().await["details"].clone();
    assert_eq!(shown["state"], "in_progress");
    assert_eq!(shown["invalid_reason"], Value::Null);

    refused(
        &send("POST", "/remove", json!({ "version": 4 })).await,
        422,
        "reason",
    );
    let removal = json!({ "version": 4, "reason": "Engano" });
    assert_eq!(send("POST", "/remove", removal).await.0, 204);
    assert_eq!(read().await, Value::Null);

    let (_, history) = get_as(&router, &session, &format!("{one}/history")).await;
    let reasons: Vec<&Value> = history["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|line| line["sections"] == json!(["referral"]))
        .map(|line| &line["reason"])
        .collect();
    assert_eq!(reasons, ["Engano", "Disse o nome errado"]);
    assert!(!history.to_string().contains("Indica"), "{history}");
    dispatch_all(&pool).await;
    let audit: String =
        sqlx::query_scalar("SELECT string_agg(changes::text, ' ') FROM audit.records")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(audit.contains(&bento), "{audit}");
    for typed in ["Vizinha", "errado", "Engano", "Já anunciava", "Rosa Indica"] {
        assert!(!audit.contains(typed), "{typed} {audit}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn nobody_owns_and_refers_the_same_property(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let rosa = contact(&router, &session, person("Rosa Indica")).await;
    let rui = contact(&router, &session, person("Rui Dono")).await;
    let id = property(&router, &session, json!({})).await;
    assert_eq!(
        set_owners(&router, &session, &id, (1, &[&rui])).await.0,
        200
    );
    let uri = format!("/api/properties/{id}/referral");
    let of_the_owner = call(&router, &session, "PUT", &uri, by(&rui)).await;
    refused(&of_the_owner, 422, "referrer_id");
    let message = "Esta pessoa é proprietária do imóvel. Escolha outra.";
    assert_eq!(of_the_owner.1["error"]["message"], message);
    assert_eq!(call(&router, &session, "PUT", &uri, by(&rosa)).await.0, 204);
    let owner = set_owners(&router, &session, &id, (2, &[&rui, &rosa])).await;
    refused(&owner, 422, "contact_ids");
    let message = "Este cliente é quem indicou o imóvel. Remova a indicação antes.";
    assert_eq!(owner.1["error"]["message"], message);
    app.close().await;
}

/// No screen removes the referral then, so it would close the door to the owner for good.
#[sqlx::test(migrations = false)]
async fn off_who_becomes_an_owner_loses_the_referral_and_no_other(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let on = switched(&app, DepartureSwitches::default(), true);
    let off = switched(&app, DepartureSwitches::default(), false);
    let session = ana.sign_in(&on).await;
    let rosa = contact(&on, &session, person("Rosa Indica")).await;
    let rui = contact(&on, &session, person("Rui Dono")).await;
    let id = property(&on, &session, json!({ "unit": "1" })).await;
    let other = property(&on, &session, json!({ "unit": "2" })).await;
    let referral = |id: &str| format!("/api/properties/{id}/referral");
    for id in [&id, &other] {
        let saved = call(&on, &session, "PUT", &referral(id), by(&rosa)).await;
        assert_eq!(saved.0, 204, "{}", saved.1);
    }
    let of_ana = ana.sign_in(&off).await;
    for (version, owners, is_kept) in [
        (1, vec![rui.as_str()], true),
        (2, vec![rui.as_str(), &rosa], false),
    ] {
        let set = set_owners(&off, &of_ana, &id, (version, &owners)).await;
        assert_eq!(set.0, 200, "{}", set.1);
        let left: Vec<Uuid> =
            sqlx::query_scalar("SELECT property_id FROM properties.referrals ORDER BY property_id")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(left.len(), if is_kept { 2 } else { 1 });
        assert!(left.contains(&other.parse().unwrap()), "{left:?}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn two_tabs_never_make_the_same_person_owner_and_referrer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for owner_is_first in [true, false] {
        let rosa = contact(&router, &session, person("Rosa Indica")).await;
        let id = property(&router, &session, json!({})).await;
        let uri = format!("/api/properties/{id}");
        let owners = json!({ "version": 1, "contact_ids": [rosa] });
        let mut requests = [
            ("PUT", format!("{uri}/owners"), owners),
            ("PUT", format!("{uri}/referral"), by(&rosa)),
        ];
        if !owner_is_first {
            requests.reverse();
        }
        let answers = one_after_the_other(&pool, (&router, &session), requests).await;
        let (saved, field) = match owner_is_first {
            true => (200, "referrer_id"),
            false => (204, "contact_ids"),
        };
        assert_eq!(answers[0].0, saved, "{answers:?}");
        refused(&answers[1], 422, field);
        let both: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.owners o \
             JOIN properties.referrals r ON r.property_id = o.property_id AND r.referrer_id = o.contact_id",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(both, 0);
    }
    app.close().await;
}

/// The referrer's record is merged into another while the owner, or that referrer, is erased.
#[sqlx::test(migrations = false)]
async fn an_erasure_and_a_merge_in_the_same_referrals_leave_nothing_of_who_went(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for (of_the_owner, erasure_is_first, expected) in [
        (true, true, [204, 200]),
        (true, false, [200, 204]),
        (false, true, [204, 409]),
        (false, false, [200, 404]),
    ] {
        let bento = contact(&router, &session, person("Bento Indica")).await;
        let rosa = contact(&router, &session, person("Rosa Indica")).await;
        let twin = contact(&router, &session, person("Rosa de novo")).await;
        let rui = contact(&router, &session, person("Rui Dono")).await;
        let text = format!("Texto-{}", Uuid::now_v7());
        let mut referrals = Vec::new();
        // Two, so that taking them in different orders would stop both.
        for _ in 0..2 {
            let id = property(&router, &session, json!({})).await;
            let set = set_owners(&router, &session, &id, (1, &[&rui])).await;
            assert_eq!(set.0, 200, "{}", set.1);
            let uri = format!("/api/properties/{id}/referral");
            assert_eq!(
                call(&router, &session, "PUT", &uri, by(&bento)).await.0,
                204
            );
            let change = json!({ "referrer_id": twin, "version": 1, "note": text, "reason": text });
            let changed = call(&router, &session, "PUT", &uri, change).await;
            assert_eq!(changed.0, 204, "{}", changed.1);
            referrals.push(uri);
        }

        let (erased, name) = match of_the_owner {
            true => (&rui, "Rui Dono"),
            false => (&twin, "Rosa de novo"),
        };
        let shown = shown_to_go(&router, &session, erased, name).await;
        let merge = json!({ "version": 1, "other_id": twin, "other_version": 1 });
        let mut requests = [
            ("POST", format!("/api/contacts/{erased}/anonymize"), shown),
            ("POST", format!("/api/contacts/{rosa}/merge"), merge),
        ];
        if !erasure_is_first {
            requests.reverse();
        }
        let at = "SELECT 1 FROM properties.referrals ORDER BY property_id FOR UPDATE";
        let answers = one_after_the_other_at(&pool, at, (&router, &session), requests).await;
        assert_eq!([answers[0].0, answers[1].0], expected, "{answers:?}");

        let is_erased = of_the_owner || erasure_is_first;
        for uri in &referrals {
            let (_, shown) = get_as(&router, &session, uri).await;
            let details = &shown["data"]["details"];
            let referrer = match (of_the_owner, erasure_is_first) {
                (true, _) => Value::Null,
                (false, true) => {
                    json!({ "id": null, "name": "Pessoa removida", "is_anonymized": true })
                }
                (false, false) => {
                    json!({ "id": rosa, "name": "Rosa Indica", "is_anonymized": false })
                }
            };
            assert_eq!(details["referrer"], referrer, "{shown}");
        }
        assert_eq!(stored(&pool).await.contains(&text), !is_erased);
        let of_the_twin: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM properties.referrals WHERE referrer_id = $1::uuid) \
             OR EXISTS (SELECT 1 FROM properties.history WHERE $1::uuid = ANY (referrer_ids))",
        )
        .bind(&twin)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(!of_the_twin);
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_referral_of_a_property_follows_the_role_and_stays_in_its_account(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let rosa = contact(&router, &session, person("Rosa Indica")).await;
    let id = property(&router, &session, json!({})).await;
    let uri = format!("/api/properties/{id}/referral");
    assert_eq!(call(&router, &session, "PUT", &uri, by(&rosa)).await.0, 204);
    let change = json!({ "referrer_id": rosa, "version": 1 });
    let reasoned = json!({ "version": 1, "is_valid": false, "reason": "Não" });
    let list = format!("/api/properties/referred-by/{rosa}");
    let requests = [
        ("GET", uri.clone(), json!({})),
        ("PUT", uri.clone(), change),
        ("POST", format!("{uri}/remove"), reasoned.clone()),
        ("PUT", format!("{uri}/validity"), reasoned),
        ("GET", list, json!({})),
    ];
    let bia = Person::bia(&pool, "owner").await;
    let of_bia = bia.sign_in(&router).await;
    for (role, expected) in [("owner", 404), ("finance", 403)] {
        sqlx::query("UPDATE auth.members SET role = $2 WHERE user_id = $1")
            .bind(bia.user_id)
            .bind(role)
            .execute(&pool)
            .await
            .unwrap();
        for (method, uri, body) in &requests {
            let (status, answer) = call(&router, &of_bia, method, uri, body.clone()).await;
            assert_eq!(status, expected, "{role} {method} {uri} {answer}");
        }
    }
    let (_, untouched) = get_as(&router, &session, &uri).await;
    assert_eq!(untouched["data"]["details"]["version"], 1);
    app.close().await;
}

/// Rosa is only seen by Caio, and the property is captured by Bia.
#[sqlx::test(migrations = false)]
async fn a_colleague_learns_neither_who_referred_nor_which_property(pool: PgPool) {
    let team = Team::new(&pool).await;
    let rosa = team.customer(&team.of_caio, "Rosa do Caio").await;
    let bento = team.customer(&team.of_bia, "Bento da Bia").await;
    let id = team.property("agency", team.bia_id, &[]).await;
    let uri = format!("/api/properties/{id}/referral");
    let of_an_unseen = team
        .call(&team.of_bia, "PUT", &uri, by(&rosa.to_string()))
        .await;
    refused(&of_an_unseen, 422, "referrer_id");
    let nobody = by(&Uuid::now_v7().to_string());
    assert_eq!(
        team.call(&team.of_bia, "PUT", &uri, nobody).await,
        of_an_unseen
    );
    // Who changes it is somebody who sees both.
    let saved = team
        .call(&team.of_ana, "PUT", &uri, by(&bento.to_string()))
        .await;
    assert_eq!(saved.0, 204, "{}", saved.1);
    let change = json!({ "referrer_id": rosa, "version": 1, "reason": "Foi a Rosa" });
    assert_eq!(team.call(&team.of_ana, "PUT", &uri, change).await.0, 204);

    let (_, shown) = team.call(&team.of_bia, "GET", &uri, Value::Null).await;
    assert_eq!(shown, json!({ "data": { "details": null } }));
    for (method, end, body) in [
        ("PUT", "", by(&bento.to_string())),
        ("POST", "/remove", json!({ "version": 2, "reason": "x" })),
        (
            "PUT",
            "/validity",
            json!({ "version": 2, "is_valid": false, "reason": "x" }),
        ),
    ] {
        let answer = team
            .call(&team.of_bia, method, &format!("{uri}{end}"), body)
            .await;
        refused(&answer, 409, "refused");
        assert_eq!(answer.1["error"]["message"], HIDDEN);
    }
    let history = format!("/api/properties/{id}/history");
    for (session, reads) in [(&team.of_ana, true), (&team.of_bia, false)] {
        let (_, lines) = team.call(session, "GET", &history, Value::Null).await;
        let line = &lines["data"][0];
        assert_eq!(line["sections"], json!(["referral"]), "{lines}");
        assert_eq!(line.get("reason").is_some(), reads, "{lines}");
    }

    // The broker of who referred learns neither the property nor that there is one.
    let list = format!("/api/properties/referred-by/{rosa}");
    let (_, listed) = team.call(&team.of_caio, "GET", &list, Value::Null).await;
    assert_eq!(
        (&listed["data"], &listed["meta"]["total"]),
        (&json!([]), &json!(0))
    );
    let (_, listed) = team.call(&team.of_ana, "GET", &list, Value::Null).await;
    assert_eq!(listed["meta"]["total"], 1);
    for (method, end, body) in [
        ("GET", "", Value::Null),
        ("PUT", "", by(&rosa.to_string())),
        ("POST", "/remove", json!({ "version": 2, "reason": "x" })),
    ] {
        let uri = format!("{uri}{end}");
        let answer = team.call(&team.of_caio, method, &uri, body).await;
        assert!(matches!(answer.0, 403 | 404), "{method} {}", answer.1);
    }
}

#[sqlx::test(migrations = false)]
async fn a_merge_moves_the_referral_and_erases_the_one_of_an_own_property(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let rosa = contact(&router, &session, person("Rosa Indica")).await;
    let twin = contact(&router, &session, person("Rosa de novo")).await;
    let bento = contact(&router, &session, person("Bento Indica")).await;
    let of_others = property(&router, &session, json!({ "unit": "1" })).await;
    let own = property(&router, &session, json!({ "unit": "2" })).await;
    let set = set_owners(&router, &session, &own, (1, &[&rosa])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let referral = |id: &str| format!("/api/properties/{id}/referral");
    for id in [&of_others, &own] {
        let saved = call(&router, &session, "PUT", &referral(id), by(&bento)).await;
        assert_eq!(saved.0, 204, "{}", saved.1);
        let change = json!({ "referrer_id": twin, "version": 1, "reason": "Era a outra" });
        let changed = call(&router, &session, "PUT", &referral(id), change).await;
        assert_eq!(changed.0, 204, "{}", changed.1);
    }
    let body = json!({ "version": 1, "other_id": twin, "other_version": 1 });
    let merge = format!("/api/contacts/{rosa}/merge");
    let merged = call(&router, &session, "POST", &merge, body).await;
    assert_eq!(merged.0, 200, "{}", merged.1);

    let (_, kept) = get_as(&router, &session, &referral(&of_others)).await;
    let details = &kept["data"]["details"];
    assert_eq!(details["referrer"]["id"], json!(rosa), "{kept}");
    assert_eq!(details["version"], 3);
    let (_, gone) = get_as(&router, &session, &referral(&own)).await;
    assert_eq!(gone["data"], Value::Null);
    let left = "SELECT count(*) FROM properties.history WHERE $1::uuid = ANY (referrer_ids)";
    for (id, expected) in [(&twin, 0), (&rosa, 2)] {
        let left: i64 = sqlx::query_scalar(left)
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, expected);
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn who_is_erased_leaves_no_text_in_a_referral_of_a_property(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let rosa = contact(&router, &session, person("Rosa Indica")).await;
    let bento = contact(&router, &session, person("Bento Indica")).await;
    let rui = contact(&router, &session, person("Rui Dono")).await;
    let referred = property(&router, &session, json!({ "unit": "1" })).await;
    let of_rui = property(&router, &session, json!({ "unit": "2" })).await;
    let set = set_owners(&router, &session, &of_rui, (1, &[&rui])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let referral = |id: &str| format!("/api/properties/{id}/referral");
    for (id, last) in [(&referred, &rosa), (&of_rui, &bento)] {
        let first = if last == &rosa { &bento } else { &rosa };
        assert_eq!(
            call(&router, &session, "PUT", &referral(id), by(first))
                .await
                .0,
            204
        );
        let change = json!({ "referrer_id": last, "version": 1, "note": "Texto-da-nota",
            "reason": "Texto-da-troca" });
        let changed = call(&router, &session, "PUT", &referral(id), change).await;
        assert_eq!(changed.0, 204, "{}", changed.1);
        let mark = json!({ "version": 2, "is_valid": false, "reason": "Texto-do-motivo" });
        let uri = format!("{}/validity", referral(id));
        assert_eq!(call(&router, &session, "PUT", &uri, mark).await.0, 204);
    }

    let export = async |id: &str| {
        let uri = format!("/api/contacts/{id}/exports");
        let (status, export) = call(&router, &session, "POST", &uri, json!({})).await;
        assert_eq!(status, 200, "{export}");
        export["data"].clone()
    };
    let of_the_owner = export(&rui).await;
    let received = &of_the_owner["property_referrals"][0];
    assert_eq!(received["property_code"], "IM-0002");
    assert_eq!(received["note"], "Texto-da-nota");
    assert_eq!(received["invalid_reason"], "Texto-do-motivo");
    assert_eq!(received["change_reasons"], json!(["Texto-da-troca"]));
    assert!(
        !of_the_owner.to_string().contains("Indica"),
        "{of_the_owner}"
    );
    let of_rosa = export(&rosa).await;
    let made = of_rosa["property_referrals_made"].as_array().unwrap();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0]["state"], "invalid");
    assert_eq!(made[0].as_object().unwrap().len(), 2);
    for private in ["Texto-", "IM-0001", &referred] {
        assert!(!of_rosa.to_string().contains(private), "{of_rosa}");
    }

    assert_eq!(
        anonymize(&router, &session, &rosa, "Rosa Indica").await,
        204
    );
    let (_, shown) = get_as(&router, &session, &referral(&referred)).await;
    let details = &shown["data"]["details"];
    let referrer = json!({ "id": null, "name": "Pessoa removida", "is_anonymized": true });
    assert_eq!(details["referrer"], referrer);
    assert_eq!(details["state"], "invalid");
    assert_eq!(details["note"], Value::Null);
    assert_eq!(details["invalid_reason"], Value::Null);
    // Nobody is left for a reason to be about.
    let removal = json!({ "version": details["version"], "reason": "Texto-da-saida" });
    let uri = format!("{}/remove", referral(&referred));
    let removed = call(&router, &session, "POST", &uri, removal).await;
    assert_eq!(removed.0, 204, "{}", removed.1);
    let history = format!("/api/properties/{referred}/history");
    let (_, history) = get_as(&router, &session, &history).await;
    let line = &history["data"][0];
    assert_eq!(line["sections"], json!(["referral"]), "{history}");
    assert_eq!(line.get("reason"), None, "{history}");
    // Bento still refers the one of Rui, whose history no longer says why it stopped being Rosa.
    let (_, shown) = get_as(&router, &session, &referral(&of_rui)).await;
    assert_eq!(shown["data"]["details"]["note"], "Texto-da-nota");
    let left = stored(&pool).await;
    for gone in ["Texto-da-troca", "Texto-da-saida"] {
        assert!(!left.contains(gone), "{gone} {left}");
    }

    assert_eq!(anonymize(&router, &session, &rui, "Rui Dono").await, 204);
    let (_, shown) = get_as(&router, &session, &referral(&of_rui)).await;
    assert_eq!(shown["data"], Value::Null);
    let left = stored(&pool).await;
    assert!(!left.contains("Texto-"), "{left}");
    app.close().await;
}
