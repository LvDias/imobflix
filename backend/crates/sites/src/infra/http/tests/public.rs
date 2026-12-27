use std::collections::BTreeSet;

use axum::body::Body;
use axum::http::header;
use serde_json::json;
use uuid::Uuid;

use super::{Answer, Scene, every_route};
use crate::application::door::SiteAccounts;
use crate::application::fakes::{actor_with, address, listing, owner, rent, sale};
use crate::application::ports::{ListingSort, MissingItem, Purpose};
use crate::application::usecases::public::receive_lead::LeadFields;
use crate::enterprise::entities::{Portrait, PortraitSize, Site};

fn names(value: &serde_json::Value) -> BTreeSet<&str> {
    let fields = value.as_object().unwrap().keys();
    fields.map(String::as_str).collect()
}

fn with_portrait(scene: &Scene) -> Uuid {
    let key = Uuid::new_v4();
    let site = scene.sites.site(scene.ana).unwrap();
    scene.sites.put(Site {
        portrait: Some(Portrait {
            key,
            source: "photos/first.jpg".into(),
            sizes: vec![PortraitSize {
                width: 160,
                height: 160,
            }],
        }),
        ..site
    });
    key
}

async fn store_portrait(scene: &Scene, key: Uuid) {
    use shared_kernel::Storage;
    let file = Portrait::file_of(key, 160);
    let stored = scene
        .storage
        .put(scene.ana, &file, b"retrato".to_vec(), "image/webp");
    stored.await.unwrap();
}

/// Everything that a visitor of the site of Ana may read or send.
async fn whole_site(scene: &Scene, photo: Uuid, portrait: Uuid) -> Vec<Answer> {
    let mut answers = Vec::new();
    for path in [
        "/public/sites/ana-exemplo".to_string(),
        "/public/sites/ana-exemplo/listings".into(),
        "/public/sites/ana-exemplo/listings/IM-0042".into(),
        "/public/sites/ana-exemplo/sitemap".into(),
        format!("/public/site-photos/{photo}/320"),
        format!("/public/site-portraits/{portrait}/160"),
    ] {
        answers.push(scene.read(&path).await);
    }
    let lead = json!({ "submission_id": Uuid::now_v7() });
    let path = "/public/sites/ana-exemplo/leads";
    answers.push(scene.send(path, lead).await);
    answers
}

#[tokio::test]
async fn a_closed_site_answers_as_one_that_never_existed_whatever_the_reason() {
    let scene = Scene::new();
    let photo = scene
        .world
        .put_listing(scene.ana, listing(42, sale(), None));
    let portrait = with_portrait(&scene);
    store_portrait(&scene, portrait).await;
    let never = scene.read("/public/sites/ninguem").await;
    assert_eq!(never.status, 404);
    for answer in whole_site(&scene, photo, portrait).await {
        assert!(answer.status.is_success(), "{}", answer.json());
    }

    let open = scene.sites.site(scene.ana).unwrap();
    let broker = scene.world.brokers.lock().unwrap()[&scene.ana].clone();
    type Close = fn(&Scene);
    let reasons: [(&str, Close); 7] = [
        ("turned off", |scene| {
            let site = scene.sites.site(scene.ana).unwrap();
            let now = site.updated_at;
            scene.sites.put(site.turned(false, now));
        }),
        ("suspended, closed or an agency", |scene| {
            scene.world.brokers.lock().unwrap().remove(&scene.ana);
        }),
        ("the CRECI is not active", |scene| {
            let missing = vec![MissingItem::Creci];
            let change = |broker: &mut crate::Broker| broker.missing = missing;
            scene.world.change_broker(scene.ana, change);
        }),
        ("the CRECI is not checked", |scene| {
            let missing = vec![MissingItem::CreciCheck];
            let change = |broker: &mut crate::Broker| broker.missing = missing;
            scene.world.change_broker(scene.ana, change);
        }),
        ("without a CRECI", |scene| {
            let change = |broker: &mut crate::Broker| broker.creci = None;
            scene.world.change_broker(scene.ana, change);
        }),
        ("without a name", |scene| {
            let change = |broker: &mut crate::Broker| broker.professional_name = None;
            scene.world.change_broker(scene.ana, change);
        }),
        ("without a way to answer", |scene| {
            let site = scene.sites.site(scene.ana).unwrap();
            scene.sites.put(Site {
                whatsapp: None,
                ..site
            });
            scene.world.put_form(scene.ana, false);
        }),
    ];
    for (reason, close) in reasons {
        close(&scene);
        for answer in whole_site(&scene, photo, portrait).await {
            assert_eq!(answer.status, never.status, "{reason}");
            assert_eq!(answer.bytes, never.bytes, "{reason}");
            assert_eq!(answer.headers, never.headers, "{reason}");
        }
        let path = "/public/sites/ana-exemplo/resolution?path=/sobre";
        let unknown = "/public/sites/ninguem/resolution?path=/sobre";
        assert_eq!(
            scene.read(path).await.bytes,
            scene.read(unknown).await.bytes
        );

        scene.sites.put(open.clone());
        let whole = broker.clone();
        scene.world.brokers.lock().unwrap().insert(scene.ana, whole);
        scene.world.put_form(scene.ana, true);
        let again = scene.read("/public/sites/ana-exemplo").await;
        assert_eq!(again.status, 200, "{reason}");
    }
    assert_eq!(scene.world.leads.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn what_is_not_an_address_a_code_or_a_key_is_the_same_404() {
    let scene = Scene::new();
    let never = scene.read("/public/sites/ninguem").await;
    let nil = Uuid::nil();
    for path in [
        "/public/sites/%FF".to_string(),
        "/public/sites/a%00b".into(),
        "/public/sites/ana%2Fexemplo".into(),
        "/public/sites/ana-exemplo/listings/42".into(),
        "/public/sites/ana-exemplo/listings/IM-0042".into(),
        "/public/sites/ana-exemplo/listings/%FF".into(),
        "/public/site-photos/foto/320".into(),
        format!("/public/site-photos/{nil}/320"),
        format!("/public/site-photos/{nil}/-1"),
        format!("/public/site-portraits/{nil}/160"),
        format!("/public/site-portraits/{nil}/x"),
    ] {
        let answer = scene.read(&path).await;
        assert_eq!(
            (answer.status, answer.bytes),
            (never.status, never.bytes.clone()),
            "{path}"
        );
    }
}

#[tokio::test]
async fn who_is_signed_in_gets_the_same_as_a_visitor() {
    let scene = Scene::new();
    let photo = scene
        .world
        .put_listing(scene.ana, listing(42, sale(), rent()));
    let portrait = with_portrait(&scene);
    store_portrait(&scene, portrait).await;
    let nobody = actor_with(Uuid::now_v7(), &[]);
    let mut visited = 0;
    for (method, path) in every_route() {
        if method != "GET" || !path.starts_with("/public") {
            continue;
        }
        let nil = Uuid::nil().to_string();
        let key = match path.contains("portraits") {
            true => portrait,
            false => photo,
        };
        let path = path.replace(&nil, &key.to_string());
        let path = match path.contains("portraits") {
            true => path.replace("/320", "/160"),
            false => path,
        };
        let visitor = scene.read(&path).await;
        assert_eq!(visitor.status, 200, "{path}");
        assert!(!visitor.headers.contains_key(header::SET_COOKIE));
        for actor in [&owner(scene.ana), &owner(scene.bia), &nobody] {
            let same = scene.signed_in(actor, "GET", &path, json!({})).await;
            assert_eq!(same.bytes, visitor.bytes, "{path}");
            assert_eq!(same.headers, visitor.headers, "{path}");
        }
        visited += 1;
    }
    assert_eq!(visited, 7);
    assert!(scene.sites.take_events().is_empty());
}

#[tokio::test]
async fn the_home_has_only_these_fields_and_nothing_private() {
    let scene = Scene::new();
    let private = listing(42, sale(), rent());
    let property_id = private.card.property_id.to_string();
    scene.world.put_listing(scene.ana, private);
    let portrait = with_portrait(&scene);
    let answer = scene.read("/public/sites/ana-exemplo").await;
    let site = answer.data();
    let expected = [
        "accent",
        "address",
        "cities",
        "creci",
        "form",
        "headline",
        "highlights",
        "languages",
        "look",
        "name",
        "neighborhoods",
        "portrait",
        "presentation",
        "purposes",
        "specialties",
        "total",
        "whatsapp",
    ];
    assert_eq!(names(&site), BTreeSet::from(expected));
    assert_eq!(
        names(&site["creci"]),
        ["is_company", "number", "state"].into()
    );
    let url = format!("/api/public/site-portraits/{portrait}/160");
    assert_eq!(
        site["portrait"],
        json!([{ "width": 160, "height": 160, "url": url }])
    );
    assert_eq!(site["whatsapp"], "5562900000000");
    assert_eq!(
        (&site["total"], &site["accent"]),
        (&json!(1), &json!("black"))
    );
    let counts = json!([{ "purpose": "sale", "count": 1 }, { "purpose": "rent", "count": 1 }]);
    assert_eq!(site["purposes"], counts);
    let text = String::from_utf8(answer.bytes).unwrap();
    let user = scene.world.brokers.lock().unwrap()[&scene.ana].user_id;
    for private in [
        scene.ana.to_string(),
        user.to_string(),
        property_id,
        "photos/first.jpg".into(),
        scene.sites.site(scene.ana).unwrap().id.to_string(),
    ] {
        assert!(!text.contains(&private), "{private}");
    }
}

#[tokio::test]
async fn a_list_has_one_purpose_and_sale_comes_first() {
    let scene = Scene::new();
    let list = "/public/sites/ana-exemplo/listings";
    let empty = scene.read(list).await.json();
    assert_eq!(
        (&empty["purpose"], &empty["meta"]["total"]),
        (&json!("sale"), &json!(0))
    );
    scene.world.put_listing(scene.ana, listing(1, None, rent()));
    assert_eq!(scene.read(list).await.json()["purpose"], "rent");
    scene.world.put_listing(scene.ana, listing(2, sale(), None));
    let both = scene.read(list).await.json();
    assert_eq!(both["purpose"], "sale");
    assert_eq!(
        both["meta"],
        json!({ "page": 1, "per_page": 12, "total": 2 })
    );
    assert_eq!(
        names(&both),
        ["data", "facets", "meta", "purpose", "purposes"].into()
    );

    let query = "?purpose=rent&category=house&city=%20&district=Setor%20Exemplo&min_price_cents=0\
                 &max_price_cents=900&min_bedrooms=1&min_parking_spaces=4&sort=area_desc&page=3";
    let answer = scene.read(&format!("{list}{query}")).await;
    assert_eq!(answer.json()["purpose"], "rent");
    let (filter, page) = scene.world.asked.lock().unwrap().pop().unwrap();
    assert_eq!((page.page, page.per_page), (3, 12));
    assert_eq!(
        (filter.purpose, filter.sort),
        (Purpose::Rent, ListingSort::AreaDesc)
    );
    assert_eq!(
        (filter.city, filter.district.as_deref()),
        (None, Some("Setor Exemplo"))
    );
    assert_eq!(
        (filter.min_bedrooms, filter.min_parking_spaces),
        (Some(1), Some(4))
    );

    // The properties answer with the newest first: an area is only compared inside a category.
    let answer = scene.read(&format!("{list}?sort=area_desc")).await;
    assert_eq!(answer.status, 200);

    for (query, field) in [
        ("page=0", "page"),
        ("min_price_cents=-1", "min_price_cents"),
        ("max_price_cents=-1", "max_price_cents"),
        ("min_bedrooms=0", "min_bedrooms"),
        ("min_bedrooms=5", "min_bedrooms"),
        ("min_parking_spaces=5", "min_parking_spaces"),
        ("purpose=season", "purpose"),
    ] {
        let refused = scene.read(&format!("{list}?{query}")).await.error();
        assert_eq!(
            (refused.0, refused.2.as_deref()),
            (422, Some(field)),
            "{query}"
        );
        let closed = format!("/public/sites/ninguem/listings?{query}");
        assert_eq!(scene.read(&closed).await.status, 404, "{query}");
    }
}

#[tokio::test]
async fn each_site_has_only_its_own_properties_with_the_same_code() {
    let scene = Scene::new();
    let mut of_bia = listing(42, sale(), None);
    of_bia.card.title = "Apartamento, Setor Inventado".into();
    let photo_of_ana = scene
        .world
        .put_listing(scene.ana, listing(42, sale(), None));
    scene.world.put_listing(scene.bia, of_bia);
    scene.world.put_listing(scene.bia, listing(7, sale(), None));
    let title = async |site: &str, code: &str| {
        let path = format!("/public/sites/{site}/listings/{code}");
        scene.read(&path).await.json()["data"]["title"].clone()
    };
    assert_eq!(title("ana-exemplo", "IM-0042").await, "Casa, Setor Exemplo");
    assert_eq!(
        title("bia-exemplo", "IM-0042").await,
        "Apartamento, Setor Inventado"
    );
    assert_eq!(title("ana-exemplo", "IM-0007").await, json!(null));

    let photo = format!("/public/site-photos/{photo_of_ana}/320");
    let answer = scene.read(&photo).await;
    assert_eq!(
        (answer.status.as_u16(), answer.bytes.as_slice()),
        (200, &b"photo"[..])
    );
    assert_eq!(answer.headers[header::CONTENT_TYPE], "image/webp");
    let other_width = format!("/public/site-photos/{photo_of_ana}/9");
    assert_eq!(scene.read(&other_width).await.status, 404);
    let preview = format!("/site/preview/photos/{photo_of_ana}/320");
    let ana = scene.as_ana("GET", &preview, json!({})).await;
    let bia = owner(scene.bia);
    let bia = scene.signed_in(&bia, "GET", &preview, json!({})).await;
    assert_eq!((ana.status.as_u16(), bia.status.as_u16()), (200, 404));
}

#[tokio::test]
async fn an_old_address_and_old_words_lead_to_the_ones_of_now() {
    let scene = Scene::new();
    scene
        .world
        .put_listing(scene.ana, listing(42, sale(), None));
    let site = scene.sites.site(scene.ana).unwrap();
    let now = site.updated_at;
    let moved = site.moved_to(address("ana-imoveis"), now).unwrap();
    scene.sites.put(moved);

    let page = "/imoveis/casa-setor-exemplo-im-0042";
    for (site, path, outcome, to, is_indexed) in [
        ("ana-imoveis", "", "found", Some(""), true),
        ("ana-imoveis", "/", "found", Some(""), true),
        ("ana-imoveis", "/sobre", "found", Some("/sobre"), true),
        ("ana-imoveis", "/contato", "found", Some("/contato"), true),
        ("ana-imoveis", page, "found", Some(page), true),
        (
            "ana-imoveis",
            "/imoveis?finalidade%3Dalugar",
            "found",
            Some("/imoveis"),
            true,
        ),
        (
            "ana-imoveis",
            "/imoveis?bairro%3DCentro",
            "found",
            Some("/imoveis"),
            false,
        ),
        (
            "ana-imoveis",
            "/imoveis/outro-nome-im-42",
            "moved",
            Some(page),
            false,
        ),
        ("ana-imoveis", "/imoveis/im-0043", "not_found", None, false),
        ("ana-imoveis", "/imoveis/casa", "not_found", None, false),
        ("ana-imoveis", "/outra", "not_found", None, false),
        ("ana-exemplo", "", "moved", Some(""), false),
        ("ana-exemplo", page, "moved", Some(page), false),
        ("ana-exemplo", "/imoveis/im-0043", "not_found", None, false),
        ("Ana-Imoveis", "/sobre", "moved", Some("/sobre"), false),
        ("ninguem", "/sobre", "not_found", None, false),
        ("%FF", "/sobre", "not_found", None, false),
    ] {
        let uri = format!("/public/sites/{site}/resolution?path={path}");
        let to = to.map(|to| format!("/corretor/ana-imoveis{to}"));
        let expected = json!({ "outcome": outcome, "path": to, "is_indexed": is_indexed });
        assert_eq!(scene.read(&uri).await.data(), expected, "{uri}");
    }
    let old = scene.read("/public/sites/ana-exemplo").await.data();
    assert_eq!(old["address"], "ana-imoveis");
    let home = "/public/sites/ana-imoveis/resolution";
    assert_eq!(scene.read(home).await.data()["outcome"], "found");
}

#[tokio::test]
async fn without_the_switch_of_search_engines_nothing_is_indexed() {
    let map = "/public/sites/ana-exemplo/sitemap";
    let home = "/public/sites/ana-exemplo/resolution?path=/";
    let indexed = Scene::new();
    let both = listing(42, sale(), rent());
    indexed.world.put_listing(indexed.ana, both);
    let entry = json!({
        "slug": "casa-setor-exemplo-im-0042", "changed_at": "2026-12-26T12:00:00Z"
    });
    let data = indexed.read(map).await.data();
    assert_eq!(data["listings"], json!([entry]));
    assert_eq!(data["purposes"].as_array().unwrap().len(), 2);

    let hidden = Scene::with(|switches| switches.is_indexed = false);
    assert_eq!(hidden.read(map).await.status, 404);
    let found = hidden.read(home).await.data();
    assert_eq!(
        (&found["outcome"], &found["is_indexed"]),
        (&json!("found"), &json!(false))
    );
    let mine = hidden.as_ana("GET", "/site", json!({})).await.data();
    assert_eq!(mine["is_indexed"], false);
}

#[tokio::test]
async fn a_request_goes_to_the_form_of_the_account_with_what_the_server_found() {
    let scene = Scene::new();
    let path = "/public/sites/ana-exemplo/leads";
    let property = |code, sale, rent| {
        let listing = listing(code, sale, rent);
        let id = listing.card.property_id;
        scene.world.put_listing(scene.ana, listing);
        id
    };
    let both = property(1, sale(), rent());
    let to_rent = property(2, None, rent());
    scene.world.put_listing(scene.bia, listing(3, sale(), None));
    let received = json!({ "data": { "received": true } });
    for (code, purpose, expected) in [
        (None, None, None),
        (Some("casa"), None, None),
        (
            Some("IM-0001"),
            None,
            Some((1, Some((both, Purpose::Sale)))),
        ),
        (
            Some("im-0001"),
            Some("rent"),
            Some((1, Some((both, Purpose::Rent)))),
        ),
        (
            Some("IM-0002"),
            None,
            Some((2, Some((to_rent, Purpose::Rent)))),
        ),
        (Some("IM-0002"), Some("sale"), Some((2, None))),
        (Some("IM-0003"), None, Some((3, None))),
    ] {
        let body = json!({
            "submission_id": Uuid::now_v7(), "name": "Caio Inventado", "whatsapp": "62900000001",
            "property_code": code, "property_purpose": purpose, "consent": true, "consent_version": 1,
            "page_url": "https://exemplo.com.br/corretor/ana-exemplo?email=caio@example.com#x",
            "property_of_interest": "texto do visitante", "website": "x",
        });
        let answer = scene.send(path, body).await;
        assert_eq!(
            (answer.status.as_u16(), answer.json()),
            (202, received.clone())
        );
        let (account, lead, _) = scene.world.leads.lock().unwrap().pop().unwrap();
        assert_eq!(account, scene.ana);
        assert_eq!(lead.page_url, "https://exemplo.com.br/corretor/ana-exemplo");
        assert_eq!((lead.consent, lead.consent_version), (true, Some(1)));
        assert_eq!(lead.trap.as_deref(), Some("x"));
        let interest = lead.interest.map(|interest| {
            let property = interest.property;
            let property = property.map(|one| (one.property_id, one.purpose));
            (interest.code_number, property)
        });
        assert_eq!(interest, expected, "{code:?} {purpose:?}");
    }

    let bare = json!({ "submission_id": Uuid::now_v7() });
    assert_eq!(scene.send(path, bare).await.status, 202);
    let (_, lead, _) = scene.world.leads.lock().unwrap().pop().unwrap();
    assert!(!lead.consent && lead.name.is_empty() && lead.page_url.is_empty());
}

#[tokio::test]
async fn a_request_has_up_to_16_kb_and_needs_the_form_on() {
    let scene = Scene::new();
    let path = "/public/sites/ana-exemplo/leads";
    let of_size = |size: usize| {
        let body = json!({ "submission_id": Uuid::now_v7(), "message": "" }).to_string();
        let message = "a".repeat(size - body.len());
        body.replace("\"message\":\"\"", &format!("\"message\":\"{message}\""))
    };
    let send =
        async |body: String| super::call(&scene.router, None, "POST", path, Body::from(body)).await;
    let largest = of_size(16 * 1024);
    assert_eq!(largest.len(), 16 * 1024);
    assert_eq!(send(largest).await.status, 202);
    let refused = send(of_size(16 * 1024 + 1)).await.error();
    assert_eq!((refused.0, refused.1.as_str()), (422, "validation_error"));
    assert_eq!(send("{".into()).await.error().0, 422);
    assert_eq!(scene.world.leads.lock().unwrap().len(), 1);

    scene.world.put_form(scene.ana, false);
    let site = scene.read("/public/sites/ana-exemplo").await.data();
    assert_eq!(site["form"], json!(null));
    for body in [of_size(200), "{".into()] {
        assert_eq!(send(body).await.status, 404);
    }
    assert_eq!(scene.world.leads.lock().unwrap().len(), 1);
}

/// Milliseconds change with the machine: what is compared is what each answer asks the database.
#[tokio::test]
async fn a_closed_site_asks_as_much_as_one_that_never_existed() {
    type Close = fn(&Scene);
    let reasons: [(&str, Close); 4] = [
        ("off", |scene| {
            let site = scene.sites.site(scene.ana).unwrap();
            scene.sites.put(Site {
                is_on: false,
                ..site
            });
        }),
        ("suspended", |scene| {
            scene.world.brokers.lock().unwrap().remove(&scene.ana);
        }),
        ("without a CRECI", |scene| {
            let change = |broker: &mut crate::Broker| broker.creci = None;
            scene.world.change_broker(scene.ana, change);
        }),
        ("out of the list", |_| {}),
    ];
    for (reason, close) in reasons {
        let scene = Scene::with(|switches| {
            if reason == "out of the list" {
                switches.accounts = SiteAccounts::default();
            }
        });
        let photo = scene
            .world
            .put_listing(scene.ana, listing(42, sale(), None));
        let portrait = with_portrait(&scene);
        close(&scene);
        let asked = async |method: &str, path: String| {
            let body = json!({ "submission_id": Uuid::now_v7() }).to_string();
            super::call(&scene.router, None, method, &path, Body::from(body)).await;
            let of_others = std::mem::take(&mut *scene.world.queries.lock().unwrap());
            (scene.sites.take_queries(), of_others)
        };
        for (method, path) in [
            ("GET", ""),
            ("GET", "/listings"),
            ("GET", "/listings/IM-0042"),
            ("GET", "/sitemap"),
            ("GET", "/resolution?path=/sobre"),
            ("POST", "/leads"),
        ] {
            let closed = asked(method, format!("/public/sites/ana-exemplo{path}")).await;
            let never = asked(method, format!("/public/sites/ninguem{path}")).await;
            assert_eq!(closed, never, "{reason} {path}");
            assert_eq!(never, (vec!["site"], vec!["broker", "form"]), "{path}");
        }
        for (route, key, width) in [("photos", photo, 320), ("portraits", portrait, 160)] {
            let of = |key: Uuid| format!("/public/site-{route}/{key}/{width}");
            let closed = asked("GET", of(key)).await;
            let never = asked("GET", of(Uuid::new_v4())).await;
            assert_eq!(closed, never, "{reason} {route}");
            assert_eq!((never.0.len(), never.1.len() >= 2), (1, true), "{route}");
        }
    }
}

#[tokio::test]
async fn many_visitors_do_not_stop_the_preview_nor_the_other_way_round() {
    let scene = Scene::new();
    let photo = scene
        .world
        .put_listing(scene.ana, listing(42, sale(), None));
    let portrait = with_portrait(&scene);
    store_portrait(&scene, portrait).await;
    let visitor = [
        format!("/public/site-photos/{photo}/320"),
        format!("/public/site-portraits/{portrait}/160"),
    ];
    let preview = [
        format!("/site/preview/photos/{photo}/320"),
        "/site/preview/portrait/160".to_string(),
    ];
    for (full, of_visitors, of_preview) in [
        (&scene.rooms.visitors, 503, 200),
        (&scene.rooms.panel, 200, 503),
    ] {
        let _inside: Vec<_> = (0..20).map(|_| full.enter().unwrap()).collect();
        for path in &visitor {
            assert_eq!(scene.read(path).await.status, of_visitors, "{path}");
        }
        for path in &preview {
            let answer = scene.as_ana("GET", path, json!({})).await;
            assert_eq!(answer.status, of_preview, "{path}");
        }
    }
}

#[tokio::test]
async fn a_request_never_shows_in_a_log_what_the_person_wrote() {
    let typed = [
        "Ana Inventada",
        "62900001234",
        "ana@example.com",
        "Quero ver",
    ];
    let [name, whatsapp, email, message] = typed.map(String::from);
    let fields = LeadFields {
        name: Some(name.clone()),
        whatsapp: Some(whatsapp.clone()),
        email: Some(email.clone()),
        message: Some(message.clone()),
        ..Default::default()
    };
    let scene = Scene::new();
    let body = json!({
        "submission_id": Uuid::now_v7(), "name": name, "whatsapp": whatsapp, "email": email, "message": message
    });
    let sent = scene.send("/public/sites/ana-exemplo/leads", body).await;
    assert_eq!(sent.status, 202);
    let (_, lead, _) = scene.world.leads.lock().unwrap().pop().unwrap();
    assert_eq!(lead.name, typed[0]);
    for shown in [
        format!("{fields:?}"),
        format!("{lead:?}"),
        format!("{lead:#?}"),
    ] {
        assert!(shown.contains("submission_id"), "{shown}");
        for private in typed {
            assert!(!shown.contains(private), "{shown}");
        }
    }
}
