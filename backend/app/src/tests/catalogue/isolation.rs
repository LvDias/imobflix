use super::super::*;
use super::scene::{Account, Offered, Scene, creci_of, ended};

const SEARCH: &str = "/api/catalogue/brokers/search";

async fn change_number(scene: &Scene, owner: &Account, id: Uuid, number: &str) {
    let uri = format!("/api/properties/{id}");
    let router = scene.router();
    let (_, stored) = get_as(&router, &owner.session, &uri).await;
    let body = json!({ "version": stored["data"]["version"], "number": number });
    let (status, saved) = call(&router, &owner.session, "PATCH", &uri, body).await;
    assert_eq!(status, 200, "{saved}");
}

/// Criterion 53, "at once": done and undone before the next request, with the routine and the consumers stopped.
#[sqlx::test(migrations = false)]
async fn what_is_done_and_undone_still_ends_a_release_at_once(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let readers = Some(json!([creci_of(bruno.creci)]));
    let Offered {
        property_id,
        offer_id,
    } = scene.offer(&ana, json!({}), readers).await;
    let suspend_and_lift = |account: &Account| {
        let id = account.person.workspace_id;
        // As the two steps of `docs/ops/suspend-account.sql`.
        format!(
            "UPDATE auth.workspaces SET suspended_at = now(), access_epoch = access_epoch + 1 WHERE id = '{id}'; \
             UPDATE auth.workspaces SET suspended_at = NULL WHERE id = '{id}'"
        )
    };
    for cause in [
        "captor suspended",
        "asker suspended",
        "address",
        "offer_closed",
    ] {
        let request = scene.released(&ana, &bruno, offer_id).await;
        assert_eq!(scene.open(&bruno, &request).await.0, 200, "{cause}");
        let stored = match cause {
            "captor suspended" => {
                scene.run(&suspend_and_lift(&ana)).await;
                "participation"
            }
            "asker suspended" => {
                scene.run(&suspend_and_lift(&bruno)).await;
                "participation"
            }
            "address" => {
                change_number(&scene, &ana, property_id, "78").await;
                change_number(&scene, &ana, property_id, "77").await;
                cause
            }
            _ => {
                let uri = format!("/api/catalogue/desk/{property_id}");
                let router = scene.router();
                let (_, draft) = get_as(&router, &ana.session, &uri).await;
                let uri = format!("{uri}?version={}", draft["data"]["version"]);
                let taken = call(&router, &ana.session, "DELETE", &uri, json!({})).await;
                assert_eq!(taken.0, 200, "{}", taken.1);
                cause
            }
        };
        assert_eq!(scene.open(&bruno, &request).await.0, 404, "{cause}");
        // With the consumers and the routine running again, the captor has the true cause.
        dispatch_all(&scene.app).await;
        ::catalogue::end_requests(&scene.context()).await.unwrap();
        assert_eq!(scene.state_of(&request).await, ended("ended", stored));
    }
    scene.app.close().await;
}

/// A property is removed also while the catalogue is off, and its event does not wait.
#[sqlx::test(migrations = false)]
async fn a_property_removed_with_the_catalogue_off_ends_its_requests(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let offer = scene.offer(&ana, json!({}), None).await;
    let (_, asked) = scene.ask(&bruno, offer.offer_id).await;
    scene.switches.is_enabled = false;
    let uri = format!("/api/properties/{}", offer.property_id);
    let router = scene.router();
    let (_, stored) = get_as(&router, &ana.session, &uri).await;
    let uri = format!("{uri}?version={}", stored["data"]["version"]);
    let removed = call(&router, &ana.session, "DELETE", &uri, json!({})).await;
    assert!((200..300).contains(&removed.0), "{}", removed.1);
    dispatch_all(&scene.app).await;
    let id = asked["data"]["id"].as_str().unwrap();
    assert_eq!(scene.state_of(id).await, ended("cancelled", "offer_closed"));
    scene.app.close().await;
}

/// Criterion 34: the offer keeps its id, so what is told of the removal may arrive after a new release.
#[sqlx::test(migrations = false)]
async fn a_late_event_of_a_held_offer_does_not_end_what_was_asked_after_it(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let offer = scene.offer(&ana, json!({}), None).await;
    let before = scene.released(&ana, &bruno, offer.offer_id).await;
    let hold = "UPDATE properties.catalogue_offers SET held_at = now()";
    scene.run(hold).await;
    let uri = format!("/api/properties/{}", offer.property_id);
    let router = scene.router();
    let version = async || {
        let (_, stored) = get_as(&router, &ana.session, &uri).await;
        stored["data"]["version"].clone()
    };
    let removing = format!("{uri}?version={}", version().await);
    let removed = call(&router, &ana.session, "DELETE", &removing, json!({})).await;
    assert!((200..300).contains(&removed.0), "{}", removed.1);
    let removed = "SELECT version FROM properties.properties WHERE deleted_at IS NOT NULL";
    let removed: i64 = sqlx::query_scalar(removed).fetch_one(&pool).await.unwrap();
    let (body, back) = (json!({ "version": removed }), format!("{uri}/restoration"));
    let restored = call(&router, &ana.session, "POST", &back, body).await;
    assert!((200..300).contains(&restored.0), "{}", restored.1);
    let let_go = "UPDATE properties.catalogue_offers SET held_at = NULL";
    scene.run(let_go).await;
    let (status, saved) = scene.save(&ana, offer.property_id, None).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["data"]["offer_id"], json!(offer.offer_id), "{saved}");
    assert_eq!(saved["data"]["is_shown"], true, "{saved}");

    assert_eq!(scene.open(&bruno, &before).await.0, 404);
    let after = scene.released(&ana, &bruno, offer.offer_id).await;
    dispatch_all(&scene.app).await;
    assert_eq!(
        scene.state_of(&before).await,
        ended("ended", "offer_closed")
    );
    assert_eq!(scene.state_of(&after).await, ("released".into(), None));
    assert_eq!(scene.open(&bruno, &after).await.0, 200);
    scene.app.close().await;
}

/// Criterion 13, from the search to the saving and back.
#[sqlx::test(migrations = false)]
async fn a_company_and_a_person_with_one_number_are_never_taken_for_each_other(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, person] = scene.ana_and_bruno().await;
    let without_the_letter = Person::insert(
        &pool,
        "caio@example.com",
        "+5562900000003",
        "39053344705",
        "owner",
    )
    .await;
    let with_the_letter = Person::insert(
        &pool,
        "duda@example.com",
        "+5562900000004",
        "15350946056",
        "owner",
    )
    .await;
    let mut companies = Vec::new();
    for (one, name, crecis) in [
        (without_the_letter, "Empresa Um", ("20002-J", "20002")),
        (with_the_letter, "Empresa Dois", ("30003-J", "30003-J")),
    ] {
        let company = scene.listed(one, name, crecis, "company").await;
        scene.accept(&company).await;
        companies.push(company);
    }
    let router = scene.router();
    let search =
        async |number: &str| call(&router, &ana.session, "POST", SEARCH, creci_of(number)).await;
    let property = scene.property(&ana, json!({})).await;
    for (account, name, shown) in [
        (&person, "Bruno Inventado", "020002"),
        (&companies[0], "Empresa Um", "20002"),
        (&companies[1], "Empresa Dois", "30003"),
    ] {
        let (status, found) = search(account.creci).await;
        assert_eq!(status, 200, "{found}");
        let found = &found["data"];
        assert_eq!(found["professional_name"], name);
        // The J is said apart, so the screen writes it once.
        assert_eq!(found["creci"]["number"], shown);
        assert_eq!(found["creci"]["is_company"], name.starts_with("Empresa"));

        let readers = Some(json!([creci_of(account.creci)]));
        let (status, saved) = scene.save(&ana, property, readers).await;
        assert_eq!(status, 200, "{saved}");
        let uri = format!("/api/catalogue/desk/{property}");
        let (_, draft) = get_as(&router, &ana.session, &uri).await;
        assert_eq!(draft["data"]["readers"], json!([found]), "{draft}");
        let offer_id = saved["data"]["offer_id"].as_str().unwrap();
        let offer = format!("/api/catalogue/offers/{offer_id}");
        for reader in [&person, &companies[0], &companies[1]] {
            let expected = if reader.creci == account.creci {
                200
            } else {
                404
            };
            let (status, _) = get_as(&router, &reader.session, &offer).await;
            assert_eq!(status, expected, "{name} chosen, {} looks", reader.creci);
        }
    }
    assert_eq!(search("30003").await.0, 404, "no person has it");
    scene.app.close().await;
}

/// Who is blocked or did not accept the rules is not found, and does not hide another one with the same number.
#[sqlx::test(migrations = false)]
async fn who_is_out_is_not_named_by_a_search_nor_hides_who_is_in(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let twin = Person::insert(
        &pool,
        "caio@example.com",
        "+5562900000003",
        "39053344705",
        "owner",
    )
    .await;
    let twin = scene
        .listed(twin, "Outro Inventado", ("20002", "20002"), "individual")
        .await;
    let router = scene.router();
    let search = async || {
        let answer = call(&router, &ana.session, "POST", SEARCH, creci_of("20002")).await;
        (answer.0, answer.1["data"]["professional_name"].clone())
    };
    let found = (200, json!("Bruno Inventado"));
    assert_eq!(search().await, found, "the twin did not accept the rules");
    scene.accept(&twin).await;
    assert_eq!(search().await.0, 404, "of two of them");
    let block = |account: &Account| {
        let id = account.person.workspace_id;
        format!("INSERT INTO catalogue.blocks VALUES ('{id}', now())")
    };
    scene.run(&block(&twin)).await;
    assert_eq!(search().await, found);
    scene.run(&block(&bruno)).await;
    assert_eq!(search().await.0, 404);

    // A suspended account lacks something that no list of items says.
    let id = bruno.person.workspace_id;
    let account = ::catalogue::ListedAccount {
        workspace_id: id,
        creci: scene.switches.accounts[&id].clone(),
    };
    let brokers = scene.context().ports.brokers;
    assert!(brokers.missing(&account).await.unwrap().is_empty());
    let suspend = format!("UPDATE auth.workspaces SET suspended_at = now() WHERE id = '{id}'");
    scene.run(&suspend).await;
    let missing = brokers.missing(&account).await;
    assert!(
        matches!(missing, Err(UseCaseError::NotFound(_))),
        "{missing:?}"
    );

    // Nobody is a member of the account of another one.
    let of_ana = ana.person.workspace_id;
    let outsider = brokers.member_of(of_ana, twin.person.user_id).await;
    assert_eq!(outsider.unwrap(), None);
    let own = brokers.member_of(of_ana, ana.person.user_id).await;
    assert!(own.unwrap().is_some());
    scene.app.close().await;
}

/// Criteria 13 and 31.
#[sqlx::test(migrations = false)]
async fn the_31st_page_of_the_minute_and_the_21st_search_of_the_day_are_refused(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let router = scene.router();
    let places = "/api/catalogue/places";
    for asked in 1..=31 {
        let (status, answer) = get_as(&router, &ana.session, places).await;
        let expected = if asked == 31 { 429 } else { 200 };
        assert_eq!(status, expected, "{asked}: {answer}");
    }
    let (status, _) = get_as(&router, &bruno.session, places).await;
    assert_eq!(status, 200, "the number is of each person");

    let search = async |number: &str| {
        let body = creci_of(number);
        call(&router, &ana.session, "POST", SEARCH, body).await.0
    };
    assert_eq!(search(bruno.creci).await, 200);
    for number in 1..20 {
        assert_eq!(search(&format!("9{number:04}")).await, 404);
    }
    assert_eq!(search("90020").await, 429);
    assert_eq!(search(bruno.creci).await, 200, "it was searched today");
    // Saving with who was searched is not another search, and with somebody new it is.
    let property = scene.property(&ana, json!({})).await;
    let chosen = |number: &str| Some(json!([creci_of(number)]));
    let (status, saved) = scene.save(&ana, property, chosen("90021")).await;
    assert_eq!(status, 429, "{saved}");
    let (status, saved) = scene.save(&ana, property, chosen(bruno.creci)).await;
    assert_eq!(status, 200, "{saved}");
    scene.app.close().await;
}

/// Criterion 42: only the confirmation puts an offer back, and never one to chosen ones by the list.
#[sqlx::test(migrations = false)]
async fn after_a_restore_the_offers_come_back_by_the_confirmation_all_or_none(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let to_all = scene.offer(&ana, json!({}), None).await;
    let chosen = Some(json!([creci_of(bruno.creci)]));
    let to_bruno = scene.offer(&ana, json!({}), chosen).await;
    scene
        .run("UPDATE properties.catalogue_offers SET restored_from = now()")
        .await;
    let router = scene.router();
    let sees = async |offer: &Offered| {
        let uri = format!("/api/catalogue/offers/{}", offer.offer_id);
        get_as(&router, &bruno.session, &uri).await.0 == 200
    };
    let (status, saved) = scene.save(&ana, to_all.property_id, None).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["data"]["is_shown"], false, "{saved}");
    assert!(!sees(&to_all).await, "saving is not confirming");

    let mut offers = Vec::new();
    for offer in [&to_all, &to_bruno] {
        let uri = format!("/api/catalogue/desk/{}", offer.property_id);
        let (_, draft) = get_as(&router, &ana.session, &uri).await;
        assert_eq!(draft["data"]["holds"][0], "restored", "{draft}");
        offers
            .push(json!({ "property_id": offer.property_id, "version": draft["data"]["version"] }));
    }
    let confirm =
        async |uri: &str, body: Value| call(&router, &ana.session, "POST", uri, body).await;
    let list = "/api/catalogue/desk/confirm";
    let (status, answer) = confirm(list, json!({ "offers": offers })).await;
    assert_eq!(status, 422, "{answer}");
    assert!(!sees(&to_all).await && !sees(&to_bruno).await);
    let (status, answer) = confirm(list, json!({ "offers": [offers[0]] })).await;
    assert_eq!(status, 200, "{answer}");
    assert!(sees(&to_all).await && !sees(&to_bruno).await);

    let one = format!("/api/catalogue/desk/{}/confirm", to_bruno.property_id);
    let readers = json!([creci_of(bruno.creci)]);
    let body = json!({ "version": offers[1]["version"], "readers": readers });
    let (status, answer) = confirm(&one, body).await;
    assert_eq!(status, 200, "{answer}");
    assert!(sees(&to_bruno).await);
    scene.app.close().await;
}

/// Criterion 32, in the role of the API.
#[sqlx::test(migrations = false)]
async fn the_cleanup_erases_only_the_readings_past_their_days(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    sqlx::raw_sql(
        "INSERT INTO catalogue.readings SELECT gen_random_uuid(), gen_random_uuid(), current_date - days, \
         gen_random_uuid(), now() FROM unnest(ARRAY[1, 80, 95]) days; \
         INSERT INTO catalogue.showings SELECT gen_random_uuid(), gen_random_uuid(), current_date - days \
         FROM unnest(ARRAY[1, 25, 40]) days; \
         INSERT INTO catalogue.daily_totals SELECT gen_random_uuid(), current_date - days, 1, 1, 1 \
         FROM unnest(ARRAY[1, 80, 95]) days",
    )
    .execute(&pool)
    .await
    .unwrap();
    ::catalogue::erase_old_readings(&app).await.unwrap();
    let left: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM catalogue.readings), (SELECT count(*) FROM catalogue.showings), \
         (SELECT count(*) FROM catalogue.daily_totals)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, (2, 2, 2));
    app.close().await;
}
