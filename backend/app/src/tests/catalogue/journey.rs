use super::super::own_data::download;
use super::super::*;
use super::scene::{STREET, Scene, ended};

const LIST: &str = "/api/catalogue/offers?state=GO&city=goiania";

/// Criterion 54, but for the 16th day, and criterion 39.
#[sqlx::test(migrations = false)]
async fn a_property_is_offered_found_and_its_address_released_and_opened(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let flat = json!({ "bedrooms": 3, "parking_spaces": 2, "sale_price_cents": 50_000_000 });
    let offer = scene.offer(&ana, flat, None).await;
    let router = scene.router();
    let (_, me) = get_as(&router, &bruno.session, "/api/me").await;
    assert_eq!(me["data"]["catalogue_enabled"], true);

    // Each filter, on the side that finds it and on the one that does not.
    for (filter, total) in [
        ("", 1),
        ("&category=apartment", 1),
        ("&category=house", 0),
        ("&district=setor%20bueno", 1),
        ("&district=Centro", 0),
        ("&min_price_cents=50000000&max_price_cents=50000000", 1),
        ("&min_price_cents=50000001", 0),
        ("&max_price_cents=49999999", 0),
        ("&min_bedrooms=3", 1),
        ("&min_bedrooms=4", 0),
        ("&min_parking_spaces=2", 1),
        ("&min_parking_spaces=3", 0),
        ("&sort=price_asc", 1),
    ] {
        let uri = format!("{LIST}{filter}");
        let (status, page) = get_as(&router, &bruno.session, &uri).await;
        assert_eq!(status, 200, "{filter}: {page}");
        assert_eq!(page["meta"]["total"], total, "{filter}: {page}");
        assert!(!page.to_string().contains("Marcada"), "{page}");
    }
    let (_, places) = get_as(&router, &bruno.session, "/api/catalogue/places").await;
    assert_eq!(places["data"]["first_city"]["name"], "Goiânia", "{places}");

    let page_of = format!("/api/catalogue/offers/{}", offer.offer_id);
    let (status, page) = get_as(&router, &bruno.session, &page_of).await;
    assert_eq!(status, 200, "{page}");
    assert_eq!(page["data"]["request"], Value::Null);
    assert_eq!(page["data"]["captor"]["professional_name"], "Ana Exemplo");
    assert!(!page.to_string().contains("Marcada"), "{page}");
    let photo = page["data"]["cover"]["images"][0]["url"].as_str().unwrap();
    let photo = Request::get(photo).header(header::COOKIE, &bruno.session);
    let photo = photo.body(Body::empty()).unwrap();
    let photo = router.clone().oneshot(photo).await.unwrap();
    assert_eq!(photo.status(), 200);

    let (status, asked) = scene.ask(&bruno, offer.offer_id).await;
    assert_eq!(status, 201, "{asked}");
    let (_, page) = get_as(&router, &bruno.session, &page_of).await;
    assert_eq!(page["data"]["request"]["id"], asked["data"]["id"], "{page}");
    assert_eq!(page["data"]["request"]["status"], "open", "{page}");
    let (_, own) = get_as(&router, &ana.session, &page_of).await;
    assert_eq!(own["data"]["request"], Value::Null, "{own}");
    let (_, notices) = get_as(&router, &ana.session, "/api/catalogue/notices").await;
    assert_eq!(notices["data"]["waiting_requests"], 1, "{notices}");

    let id = asked["data"]["id"].as_str().unwrap();
    assert_eq!(scene.open(&bruno, id).await.0, 404, "it was not released");
    let (status, released) = scene.release(&ana, &asked["data"]).await;
    assert_eq!(status, 200, "{released}");
    let (status, address) = scene.open(&bruno, id).await;
    assert_eq!(status, 200, "{address}");
    assert_eq!(address["data"]["street"], STREET);
    assert_eq!(address["data"]["street_number"], "77");
    let received = "/api/catalogue/requests/received";
    let (_, received) = get_as(&router, &ana.session, received).await;
    let opened = received["data"][0]["opened_on"].as_array().unwrap();
    assert_eq!(opened.len(), 1, "{received}");

    // The file of each one: the other side is a name and a CRECI, and never the address.
    let of_bruno = download(&router, &bruno.session).await;
    let json = of_bruno.json();
    let request = &json["catalogue_requests"][0];
    assert_eq!(request["side"], "asked", "{json}");
    assert_eq!(request["other_side"], "Ana Exemplo · CRECI GO 10.001");
    assert_eq!(request["opened_on"].as_array().unwrap().len(), 1);
    assert!(request.get("asker_whatsapp").is_none(), "{json}");
    assert_eq!(json["catalogue_participation"][0]["rules_version"], "1");
    assert_eq!(json["catalogue_readings"].as_array().unwrap().len(), 1);
    assert!(json.get("catalogue_offers").is_none(), "{json}");
    let of_ana = download(&router, &ana.session).await;
    let json = of_ana.json();
    assert_eq!(json["catalogue_requests"][0]["side"], "answered", "{json}");
    assert_eq!(json["catalogue_offers"][0]["code"], "IM-0001", "{json}");
    for file in [of_bruno, of_ana] {
        let accounts = [&ana, &bruno].map(|one| one.person.workspace_id.to_string());
        for hidden in accounts.iter().map(String::as_str).chain(["Marcada"]) {
            assert!(!file.everything().contains(hidden), "{hidden}");
        }
    }

    // The asker never reads that the captor ended it.
    let end = format!("/api/catalogue/requests/{id}/end");
    let body = json!({ "version": received["data"][0]["version"] });
    let (status, answer) = call(&router, &ana.session, "POST", &end, body).await;
    assert_eq!(status, 200, "{answer}");
    let of_bruno = download(&router, &bruno.session).await.json();
    let of_ana = download(&router, &ana.session).await.json();
    let cause = |file: &Value| file["catalogue_requests"][0]["end_cause"].clone();
    assert_eq!(cause(&of_bruno), Value::Null);
    assert_eq!(cause(&of_ana), "captor");
    assert_eq!(scene.open(&bruno, id).await.0, 404);
    scene.app.close().await;
}

/// Criteria 29 and 53: off, no route of it exists. On again it opens, but not for who was out in a round of the routine.
#[sqlx::test(migrations = false)]
async fn turned_off_nothing_opens_and_on_again_before_the_date_it_does(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let offer = scene.offer(&ana, json!({}), None).await;
    let request = scene.released(&ana, &bruno, offer.offer_id).await;
    assert_eq!(scene.open(&bruno, &request).await.0, 200);

    scene.switches.is_enabled = false;
    assert_eq!(scene.open(&bruno, &request).await.0, 404);
    let (_, me) = get_as(&scene.router(), &bruno.session, "/api/me").await;
    assert_eq!(me["data"].get("catalogue_enabled"), None, "{me}");
    ::catalogue::end_requests(&scene.context()).await.unwrap();
    scene.switches.is_enabled = true;
    assert_eq!(scene.open(&bruno, &request).await.0, 200);

    // Out of the list, with the first round of a start of the API, and in again with another.
    let id = bruno.person.workspace_id;
    let creci = scene.switches.accounts.remove(&id).unwrap();
    assert_eq!(scene.open(&bruno, &request).await.0, 404);
    let count = ::catalogue::end_requests(&scene.context()).await.unwrap();
    assert_eq!(count, 1);
    scene.switches.accounts.insert(id, creci);
    assert_eq!(scene.open(&bruno, &request).await.0, 404);
    let state = scene.state_of(&request).await;
    assert_eq!(state, ended("ended", "participation"));
    scene.app.close().await;
}
