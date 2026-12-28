use super::super::catalogue_operation::block;
use super::super::own_data::download;
use super::super::platform_team::{ask, enter_the_team};
use super::super::*;
use super::scene::{Five, LIST, Scene, creci_of, ended, raw};

/// Criteria 45, 48, 49 and 50, by every route of the contract and with what is really behind it.
#[sqlx::test(migrations = false)]
async fn each_account_reaches_only_its_side_of_every_route(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let five = scene.five().await;
    let Five {
        ana,
        bruno,
        caio,
        duda,
        eva,
    } = &five;
    let readers = json!([creci_of(bruno.creci), creci_of(eva.creci)]);
    let offer = scene.offer(ana, json!({}), Some(readers)).await;
    let (offer_id, property_id) = (offer.offer_id, offer.property_id);
    let released = scene.released(ana, bruno, offer_id).await;
    let (_, asked) = scene.ask(eva, offer_id).await;
    let waiting = asked["data"]["id"].as_str().unwrap();
    let cover = scene.cover(bruno, offer_id).await;
    let key = cover.split('/').nth(6).unwrap();
    let router = scene.router();
    let page_of = |id: Uuid| format!("/api/catalogue/offers/{id}");
    let asking = |id: Uuid| format!("/api/catalogue/offers/{id}/requests");
    let of_request = |id: &str, action: &str| format!("/api/catalogue/requests/{id}/{action}");
    let ask = json!({ "action_id": Uuid::now_v7(), "reason": "visit" });

    // Duda, in all of them, with the ids of what exists.
    let nothing = page_of(Uuid::now_v7());
    let never = raw(&router, duda, ("GET", &nothing), &json!({})).await;
    assert_eq!(never.0, 404);
    let contract = serde_json::to_value(::catalogue::ApiDoc::openapi()).unwrap();
    let mut count = 0;
    for (path, operations) in contract["paths"].as_object().unwrap() {
        let uri = format!("/api{path}")
            .replace("{property_id}", &property_id.to_string())
            .replace("{offer_id}", &offer_id.to_string())
            .replace("{catalogue_key}", key)
            .replace("{width}", "320")
            .replace("{id}", &released);
        assert!(!uri.contains('{'), "{uri}");
        for method in operations.as_object().unwrap().keys() {
            let method = method.to_uppercase();
            let answer = raw(&router, duda, (&method, &uri), &json!({})).await;
            assert_eq!(answer, never, "{method} {uri}");
            count += 1;
        }
    }
    assert_eq!(count, 22);

    // Caio, for what is not for him: as what never existed.
    let missing = raw(&router, caio, ("GET", &nothing), &json!({})).await;
    assert_eq!(missing.0, 404);
    for uri in [&page_of(offer_id), &cover] {
        let answer = raw(&router, caio, ("GET", uri), &json!({})).await;
        assert_eq!(answer, missing, "{uri}");
    }
    let unknown = raw(&router, caio, ("POST", &asking(Uuid::now_v7())), &ask).await;
    let hidden = raw(&router, caio, ("POST", &asking(offer_id)), &ask).await;
    assert_eq!(hidden.0, 404);
    assert_eq!(hidden, unknown);
    let (_, list) = get_as(&router, &caio.session, LIST).await;
    assert_eq!(list["data"], json!([]));
    assert_eq!(list["meta"]["total"], 0);
    let (_, places) = get_as(&router, &caio.session, "/api/catalogue/places").await;
    assert_eq!(places["data"]["cities"], json!([]), "{places}");

    let desk = format!("/api/catalogue/desk/{property_id}");
    for (uri, expected) in [
        (&page_of(offer_id), [200, 200, 404, 200]),
        (&cover, [200, 200, 404, 200]),
        (&desk, [200, 404, 404, 404]),
    ] {
        for (account, status) in [ana, bruno, caio, eva].into_iter().zip(expected) {
            let answer = get_as(&router, &account.session, uri).await;
            assert_eq!(answer.0.as_u16(), status, "{} {uri}", account.creci);
        }
    }

    // What only one of them may do, with a body that would do it.
    let everyone = scene.save_body(ana, property_id, None).await;
    let version = everyone["version"].clone();
    let confirm_one = json!({ "version": version, "readers": [creci_of(ana.creci)] });
    let confirm_all = json!({ "offers": [{ "property_id": property_id, "version": version }] });
    let first = json!({ "version": 1 });
    let second = json!({ "version": 2 });
    let release = json!({ "version": 1, "days": 7, "owner_agreed_version": 1 });
    let empty = json!({});
    let others = vec![bruno, caio, eva];
    let refused = [
        ("PUT", desk.clone(), &everyone, others.clone()),
        (
            "DELETE",
            format!("{desk}?version={version}"),
            &empty,
            others.clone(),
        ),
        (
            "POST",
            format!("{desk}/confirm"),
            &confirm_one,
            others.clone(),
        ),
        (
            "POST",
            "/api/catalogue/desk/confirm".into(),
            &confirm_all,
            others.clone(),
        ),
        (
            "POST",
            of_request(waiting, "release"),
            &release,
            others.clone(),
        ),
        (
            "POST",
            of_request(waiting, "refuse"),
            &first,
            others.clone(),
        ),
        ("POST", of_request(&released, "end"), &second, others),
        (
            "POST",
            of_request(waiting, "withdraw"),
            &first,
            vec![ana, bruno, caio],
        ),
        (
            "POST",
            of_request(&released, "address"),
            &empty,
            vec![ana, caio, eva],
        ),
        (
            "POST",
            of_request(waiting, "address"),
            &empty,
            vec![ana, bruno, caio, eva],
        ),
    ];
    for (method, uri, body, accounts) in refused {
        for account in accounts {
            let answer = call(&router, &account.session, method, &uri, body.clone()).await;
            let who = account.creci;
            assert_eq!(answer.0, 404, "{who} {method} {uri}: {}", answer.1);
        }
    }
    let uri = asking(offer_id);
    let own = call(&router, &ana.session, "POST", &uri, ask.clone()).await;
    assert_eq!(own.0, 409, "{}", own.1);
    assert_eq!(scene.state_of(&released).await.0, "released");
    assert_eq!(scene.state_of(waiting).await.0, "open");
    let audience: String = sqlx::query_scalar("SELECT audience FROM properties.catalogue_offers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(audience, "chosen");

    // The id of somebody or of something else, in the address and in the body.
    let [of_ana, of_bruno, of_caio] = [ana, bruno, caio].map(|one| one.person.workspace_id);
    let another = scene.offer(ana, json!({}), None).await.offer_id;
    for id in [of_ana, of_caio, property_id] {
        for (method, uri) in [
            ("GET", page_of(id)),
            ("POST", asking(id)),
            ("POST", of_request(&id.to_string(), "address")),
        ] {
            let answer = call(&router, &bruno.session, method, &uri, ask.clone()).await;
            assert_eq!(answer.0, 404, "{method} {uri}");
        }
    }
    let mut body = ask.clone();
    for name in ["workspace_id", "captor_workspace_id", "asker_workspace_id"] {
        body[name] = json!(of_caio);
    }
    let made = call(&router, &bruno.session, "POST", &asking(another), body).await;
    assert_eq!(made.0, 201, "{}", made.1);
    let sides: (Uuid, Uuid) = sqlx::query_as(
        "SELECT captor_workspace_id, asker_workspace_id FROM catalogue.address_requests WHERE offer_id = $1",
    )
    .bind(another)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(sides, (of_ana, of_bruno));

    // Of what the others did, nothing is with Caio, and each act is only in the audit of who did it.
    dispatch_all(&scene.app).await;
    for side in ["sent", "received"] {
        let uri = format!("/api/catalogue/requests/{side}");
        let (_, page) = get_as(&router, &caio.session, &uri).await;
        assert_eq!(page["data"], json!([]), "{side}");
    }
    let (_, notices) = get_as(&router, &caio.session, "/api/catalogue/notices").await;
    assert_eq!(notices["data"]["waiting_requests"], 0, "{notices}");
    let copy = download(&router, &caio.session).await.json();
    assert!(copy.get("catalogue_requests").is_none(), "{copy}");
    let acts: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT workspace_id, actor_id FROM audit.records WHERE entity = 'catalogue_request'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(acts.len(), 4, "three requests and a release");
    for (workspace_id, actor_id) in acts {
        let mut who = [ana, bruno, eva].into_iter();
        let who = who.find(|one| one.person.user_id == actor_id).unwrap();
        assert_eq!(workspace_id, who.person.workspace_id);
    }
    scene.app.close().await;
}

/// Criterion 53: of who stops taking part, on either side, nothing opens, also with an address that was known. What our
/// team did ends the release, and what is undone before the routine sees it does not.
#[sqlx::test(migrations = false)]
async fn whoever_is_out_opens_and_shows_nothing_from_that_instant(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    scene.switches.limits.pages_per_day = 1_000;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let offer_id = scene.offer(&ana, json!({}), None).await.offer_id;
    let cover = scene.cover(&bruno, offer_id).await;
    let page = format!("/api/catalogue/offers/{offer_id}");
    for (account, is_captor) in [(&ana, true), (&bruno, false)] {
        let (id, user_id) = (account.person.workspace_id, account.person.user_id);
        let number = |number: &str| {
            format!(
                "UPDATE auth.broker_profiles SET creci_number = '{number}' WHERE user_id = '{user_id}'"
            )
        };
        let account_is =
            |step: &str| format!("UPDATE auth.workspaces SET {step} WHERE id = '{id}'");
        for reason in [
            "the switch",
            "the list",
            "suspended",
            "blocked",
            "the CRECI",
        ] {
            let what = format!("{reason}, captor: {is_captor}");
            scene.forget_the_limits().await;
            scene.forget_the_requests().await;
            let request = scene.released(&ana, &bruno, offer_id).await;
            assert_eq!(scene.open(&bruno, &request).await.0, 200, "{what}");
            assert!(scene.sees(&bruno, offer_id, &cover).await, "{what}");
            let accounts = scene.switches.accounts.clone();
            match reason {
                "the switch" => scene.switches.is_enabled = false,
                "the list" => {
                    scene.switches.accounts.remove(&id);
                }
                "suspended" => {
                    let step = "suspended_at = now(), access_epoch = access_epoch + 1";
                    scene.run(&account_is(step)).await;
                }
                "blocked" => {
                    let said = block(&pool, "block", &id.to_string()).await;
                    assert_eq!(said.unwrap(), "blocked now");
                }
                _ => scene.run(&number("99999")).await,
            }

            // Whose account is suspended is refused before any route.
            let is_shut = reason == "suspended" && !is_captor;
            let refused: u16 = if is_shut { 403 } else { 404 };
            let router = scene.router();
            for uri in [&page, &cover] {
                let (status, _) = get_as(&router, &bruno.session, uri).await;
                assert_eq!(status.as_u16(), refused, "{what}: {uri}");
            }
            assert_eq!(scene.open(&bruno, &request).await.0, refused, "{what}");
            let (status, list) = get_as(&router, &bruno.session, LIST).await;
            if is_captor && reason != "the switch" {
                assert_eq!(status, 200, "{what}: {list}");
                assert_eq!(list["meta"]["total"], 0, "{what}");
            } else {
                assert_eq!(status.as_u16(), refused, "{what}: {list}");
            }

            scene.switches.is_enabled = true;
            scene.switches.accounts = accounts;
            scene.run(&account_is("suspended_at = NULL")).await;
            scene.run("DELETE FROM catalogue.blocks").await;
            scene.run(&number(account.creci)).await;
            assert!(scene.sees(&bruno, offer_id, &cover).await, "{what}");
            let is_of_our_team = ["suspended", "blocked"].contains(&reason);
            let expected = if is_of_our_team { 404 } else { 200 };
            assert_eq!(scene.open(&bruno, &request).await.0, expected, "{what}");
        }
    }
    scene.app.close().await;
}

/// Criterion 29: approved again before the routine runs. Our team suspends by its area; the approval, which needs the
/// photo of the card, is written as that area stores it.
#[sqlx::test(migrations = false)]
async fn who_our_team_suspended_and_approved_again_does_not_get_the_address_back(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let offer_id = scene.offer(&ana, json!({}), None).await.offer_id;
    let cover = scene.cover(&bruno, offer_id).await;
    let router = scene.router();
    let caio = Person::insert(
        &pool,
        "caio@example.com",
        "+5562900000003",
        "39053344705",
        "owner",
    );
    let caio = caio.await;
    let team = enter_the_team(&pool, &router, &caio).await;
    for account in [&ana, &bruno] {
        let (person, by) = (account.person.user_id, caio.user_id);
        let what = account.person.email;
        scene
            .run(&format!(
                "INSERT INTO auth.creci_checks (user_id, full_name, professional_name, document_type, document, creci_number, \
                 creci_state, creci_type, decision, source, decided_at, decided_by_user_id, check_again_on, version, \
                 created_at, updated_at) \
                 SELECT user_id, full_name, professional_name, document_type, document, creci_number, creci_state, creci_type, \
                 'approved', 'council_search', now(), '{by}', current_date + 180, 1, now(), now() \
                 FROM auth.broker_profiles WHERE user_id = '{person}'; \
                 INSERT INTO auth.creci_check_events (id, user_id, team_user_id, event, creci_number, creci_state, source, \
                 session_id, occurred_at) \
                 SELECT gen_random_uuid(), user_id, '{by}', 'approved', creci_number, creci_state, 'council_search', \
                 gen_random_uuid(), now() FROM auth.broker_profiles WHERE user_id = '{person}'"
            ))
            .await;
        scene.forget_the_limits().await;
        scene.forget_the_requests().await;
        let request = scene.released(&ana, &bruno, offer_id).await;
        assert_eq!(scene.open(&bruno, &request).await.0, 200, "{what}");

        let uri = format!("/api/platform/creci-checks/{person}/suspension");
        let reason = json!({ "reason": "reported" }).to_string();
        let suspended = ask(&router, &team, "same-origin", "POST", &uri, &reason).await;
        assert_eq!(suspended.0, 204, "{what}");
        assert_eq!(scene.open(&bruno, &request).await.0, 404, "{what}");

        scene
            .run(&format!(
                "UPDATE auth.creci_checks SET decision = 'approved', reason = NULL, source = 'council_search', \
                 check_again_on = current_date + 180, barred_at = NULL, version = version + 1 WHERE user_id = '{person}'"
            ))
            .await;
        assert!(scene.sees(&bruno, offer_id, &cover).await, "{what}");
        assert_eq!(scene.open(&bruno, &request).await.0, 404, "{what}");
        let state = scene.state_of(&request).await;
        assert_eq!(state, ended("ended", "participation"), "{what}");
    }
    scene.app.close().await;
}
