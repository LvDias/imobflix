use axum::http::header;
use serde_json::{Value, json};
use shared_kernel::{AuditEntry, Storage, UseCaseError};
use uuid::Uuid;

use super::{Scene, every_route, template};
use crate::application::fakes::{actor_with, address, listing, owner, sale};
use crate::application::portraits::ImageRoom;
use crate::application::ports::MissingItem;
use crate::application::repositories::traits::SiteRepository;
use crate::enterprise::entities::Site;

fn look(version: i64, headline: Value, whatsapp: Value) -> Value {
    json!({ "version": version, "headline": headline, "accent": "blue", "whatsapp": whatsapp })
}

/// Of an account that never saved anything.
fn new_account(scene: &Scene) -> Uuid {
    let account = scene.bia;
    scene.sites.forget(account);
    scene.world.forms.lock().unwrap().remove(&account);
    account
}

#[tokio::test]
async fn before_the_first_save_there_is_a_suggestion_and_nothing_is_stored() {
    let scene = Scene::new();
    let bia = owner(new_account(&scene));
    let mine = scene.signed_in(&bia, "GET", "/site", json!({})).await;
    let mine = mine.data();
    assert_eq!(
        (&mine["version"], &mine["state"], &mine["accent"]),
        (&json!(0), &json!("off"), &json!("black"))
    );
    assert_eq!(
        (&mine["address"], &mine["suggested_address"]),
        (&json!(null), &json!("ana-exemplo-2"))
    );
    assert_eq!(
        (
            &mine["address_changes_left"],
            &mine["next_address_change_on"]
        ),
        (&json!(5), &json!(null))
    );
    assert_eq!(mine["listings"]["with_hold"], 1);
    let preview = scene.signed_in(&bia, "GET", "/site/preview", json!({}));
    let preview = preview.await.data();
    assert_eq!(
        (&preview["address"], &preview["name"]),
        (&json!(null), &json!("Ana Exemplo"))
    );
    let form = scene.signed_in(&bia, "GET", "/site/form", json!({}));
    assert_eq!(form.await.data()["version"], 0);
    assert!(scene.sites.take_events().is_empty());
    assert!(scene.sites.site(scene.bia).is_none());

    let free = "/site/address-availability?address=ana-exemplo";
    let own = scene.as_ana("GET", "/site", json!({})).await.data();
    assert_eq!(own["suggested_address"], json!(null));
    let own = scene.as_ana("GET", free, json!({})).await.data();
    let other = scene.signed_in(&bia, "GET", free, json!({})).await.data();
    assert_eq!(
        (&own["is_available"], &other["is_available"]),
        (&json!(true), &json!(false))
    );
}

#[tokio::test]
async fn who_may_not_take_care_of_the_account_changes_and_reads_nothing() {
    let scene = Scene::new();
    let before = scene.sites.site(scene.ana);
    let agent = actor_with(scene.ana, &["property:read", "property:write"]);
    let owner = owner(scene.ana);
    let body = json!({
        "version": 1, "headline": null, "accent": "blue", "whatsapp": null, "address": "outro",
        "is_on": false, "is_used": false, "is_active": false, "consent_text": "x", "policy_url": null,
        "source_hash": "x", "title": null, "description": null, "photos": [], "is_checked": true, "property_ids": [],
    });
    // The ones that refuse a field of another route.
    let body_of = |path: &str| match path {
        "/site/look?version=1" => json!({ "version": 1, "ready": "direct" }),
        "/site/look/undo?version=1" => json!({ "version": 1 }),
        "/site/preview?version=1" => template::draft(),
        "/site/templates?version=1" => template::body("Meu modelo"),
        path if path.starts_with("/site/templates/") => template::changed(1, "Meu modelo"),
        _ => body.clone(),
    };
    let panel = |routes: Vec<(String, String)>| {
        let routes = routes.into_iter();
        routes.filter(|(_, path)| path.starts_with("/site"))
    };
    let with_query = |path: String| match path.as_str() {
        "/site/address-availability" => format!("{path}?address=outro"),
        path => format!("{path}?version=1"),
    };
    let mut visited = 0;
    for (method, path) in panel(every_route()) {
        let path = with_query(path);
        let refused = scene
            .signed_in(&agent, &method, &path, body_of(&path))
            .await;
        assert_eq!(refused.error().1, "forbidden", "{method} {path}");
        visited += 1;
    }
    assert_eq!(visited, 25);
    scene.world.brokers.lock().unwrap().remove(&scene.ana);
    for (method, path) in panel(every_route()) {
        let path = with_query(path);
        let refused = scene
            .signed_in(&owner, &method, &path, body_of(&path))
            .await;
        assert_eq!(refused.error().1, "not_found", "{method} {path}");
    }
    assert_eq!(scene.sites.site(scene.ana), before);
    assert!(scene.sites.take_events().is_empty());
    assert!(scene.templates.all().is_empty());
    assert!(scene.world.desk_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_look_is_saved_with_the_version_and_the_audit_has_no_text() {
    let scene = Scene::new();
    let body = look(1, json!(" Casas <b> "), json!("+351 912 345 678"));
    let saved = scene.as_ana("PUT", "/site", body.clone()).await.data();
    assert_eq!(
        (
            &saved["version"],
            &saved["headline"],
            &saved["accent"],
            &saved["whatsapp"]
        ),
        (
            &json!(2),
            &json!("Casas <b>"),
            &json!("blue"),
            &json!("351912345678")
        )
    );
    let events = scene.sites.take_events();
    let entry = AuditEntry::from_event(&events[0]).unwrap();
    assert_eq!(
        (entry.entity.as_str(), entry.action.as_str()),
        ("site", "updated")
    );
    let expected = json!({
        "headline": { "changed": true }, "whatsapp": { "changed": true }, "accent": ["black", "blue"]
    });
    assert_eq!(entry.changes(), &expected);

    let stale = scene.as_ana("PUT", "/site", body).await;
    assert_eq!(stale.error().1, "conflict");
    let same = look(2, json!("Casas <b>"), json!("+351912345678"));
    let same = scene.as_ana("PUT", "/site", same).await.data();
    assert_eq!(same["version"], 2);
    assert!(scene.sites.take_events().is_empty());

    for (headline, whatsapp, field) in [
        (json!("a".repeat(121)), json!(null), "headline"),
        (json!(null), json!("123"), "whatsapp"),
    ] {
        let refused = scene.as_ana("PUT", "/site", look(2, headline, whatsapp));
        assert_eq!(refused.await.error().2.as_deref(), Some(field));
    }
    let without = json!({ "version": 2, "accent": "blue", "whatsapp": null });
    assert_eq!(scene.as_ana("PUT", "/site", without).await.error().0, 422);
    let teal = json!({ "version": 2, "headline": null, "accent": "teal", "whatsapp": null });
    assert_eq!(scene.as_ana("PUT", "/site", teal).await.error().0, 422);
}

#[tokio::test]
async fn reading_the_site_is_audited_and_its_images_are_not() {
    let scene = Scene::new();
    let photo = scene
        .world
        .put_listing(scene.ana, listing(42, sale(), None));
    let mut parts = Vec::new();
    for path in [
        "/site".to_string(),
        "/site/preview".into(),
        "/site/preview/listings".into(),
        "/site/preview/listings/IM-0042".into(),
        format!("/site/preview/photos/{photo}/320"),
    ] {
        assert_eq!(scene.as_ana("GET", &path, json!({})).await.status, 200);
        for event in scene.sites.take_events() {
            let entry = AuditEntry::from_event(&event).unwrap();
            assert_eq!(entry.action, "consulted");
            parts.push(entry.changes()["part"].as_str().unwrap().to_string());
        }
    }
    assert_eq!(parts, ["my_site", "preview", "preview", "preview"]);
}

#[tokio::test]
async fn an_address_that_is_taken_reserved_or_out_of_the_rule_is_not_given() {
    let scene = Scene::new();
    let body = |address: &str| json!({ "version": 1, "address": address });
    let mut answers = Vec::new();
    for taken in ["bia-exemplo", "blog", "imobflix", "suporte-imobflix"] {
        let refused = scene.as_ana("PUT", "/site/address", body(taken)).await;
        assert_eq!(refused.error().1, "refused");
        answers.push(refused.bytes);
        let path = format!("/site/address-availability?address={taken}");
        let free = scene.as_ana("GET", &path, json!({})).await.data();
        assert_eq!(free, json!({ "is_available": false }));
    }
    assert!(answers.iter().all(|answer| *answer == answers[0]));
    let wrong = scene.as_ana("PUT", "/site/address", body("ana--x")).await;
    assert_eq!(wrong.error().2.as_deref(), Some("address"));
    let wrong = "/site/address-availability?address=a";
    assert_eq!(scene.as_ana("GET", wrong, json!({})).await.error().0, 422);
    let missing = scene.as_ana("GET", "/site/address-availability", json!({}));
    assert_eq!(missing.await.error().0, 422);
    assert!(scene.sites.take_events().is_empty());

    let same = scene.as_ana("PUT", "/site/address", body("ana-exemplo"));
    assert_eq!(same.await.data()["version"], 1);
    let moved = scene.as_ana("PUT", "/site/address", body("ana-imoveis"));
    let moved = moved.await.data();
    assert_eq!(
        (
            &moved["address"],
            &moved["version"],
            &moved["address_changes_left"]
        ),
        (&json!("ana-imoveis"), &json!(2), &json!(4))
    );
    let entry = AuditEntry::from_event(&scene.sites.take_events()[0]).unwrap();
    assert_eq!(entry.changes(), &json!({ "address": { "changed": true } }));
    let stale = scene.as_ana("PUT", "/site/address", body("mais-um")).await;
    assert_eq!(stale.error().1, "conflict");
    let old = "/site/address-availability?address=ana-exemplo";
    let bia = owner(scene.bia);
    let old = scene.signed_in(&bia, "GET", old, json!({})).await.data();
    assert_eq!(old, json!({ "is_available": false }));
}

#[tokio::test]
async fn turning_on_says_everything_that_is_missing() {
    let scene = Scene::new();
    let bia = owner(new_account(&scene));
    let turn = async |version: i64, is_on: bool| {
        let body = json!({ "version": version, "is_on": is_on });
        scene.signed_in(&bia, "PUT", "/site/state", body).await
    };
    scene.world.change_broker(scene.bia, |broker| {
        broker.missing = vec![
            MissingItem::Creci,
            MissingItem::Photo,
            MissingItem::CreciCheck,
        ];
        broker.creci = None;
    });
    let refused = turn(0, true).await;
    assert_eq!(refused.error().1, "refused");
    assert_eq!(
        refused.message(),
        "Falta para ligar o site: endereço do site, texto da autorização do formulário, \
         WhatsApp ou formulário ligado, CRECI no perfil, foto no perfil, \
         conferência do CRECI pela nossa equipe."
    );
    assert!(scene.sites.site(scene.bia).is_none());

    let complete = scene.world.brokers.lock().unwrap()[&scene.ana].clone();
    scene
        .world
        .change_broker(scene.bia, |broker| *broker = complete);
    let body = json!({ "version": 0, "address": "bia-imoveis" });
    let saved = scene.signed_in(&bia, "PUT", "/site/address", body).await;
    assert_eq!(saved.data()["address_changes_left"], 5);
    let body = look(1, json!(null), json!("62900000000"));
    scene.signed_in(&bia, "PUT", "/site", body).await.data();
    assert_eq!(
        turn(2, true).await.message(),
        "Falta para ligar o site: texto da autorização do formulário."
    );
    scene.world.put_form(scene.bia, false);
    let on = turn(2, true).await.data();
    assert_eq!((&on["state"], &on["version"]), (&json!("on"), &json!(3)));
    assert!(on["turned_on_at"].is_string());
    assert_eq!(on["off_reason"], json!(null));
    assert_eq!(turn(3, true).await.data()["version"], 3);
    assert_eq!(turn(2, false).await.error().1, "conflict");

    scene.world.change_broker(scene.bia, |broker| {
        broker.missing = vec![MissingItem::Creci];
    });
    let closed = scene.signed_in(&bia, "GET", "/site", json!({}));
    let closed = closed.await.data();
    assert_eq!(
        (&closed["state"], &closed["missing"]),
        (&json!("closed"), &json!(["creci"]))
    );
    let off = turn(3, false).await.data();
    assert_eq!(
        (&off["state"], &off["turned_on_at"], &off["off_reason"]),
        (&json!("off"), &json!(null), &json!("broker"))
    );
    assert_eq!(off["address"], "bia-imoveis");
}

#[tokio::test]
async fn a_site_that_is_on_keeps_a_way_to_answer() {
    let scene = Scene::new();
    let form = |is_active: bool| {
        json!({
            "version": 1, "is_active": is_active, "consent_text": "Autorizo.", "policy_url": null
        })
    };
    let saved = scene.as_ana("PUT", "/site/form", form(false)).await;
    assert_eq!(saved.data()["is_active"], false);
    let refused = scene.as_ana("PUT", "/site", look(1, json!(null), json!(" ")));
    assert_eq!(refused.await.error().2.as_deref(), Some("whatsapp"));
    scene.as_ana("PUT", "/site/form", form(true)).await.data();
    let saved = scene.as_ana("PUT", "/site", look(1, json!(null), json!(null)));
    assert_eq!(saved.await.data()["whatsapp"], json!(null));
    let refused = scene.as_ana("PUT", "/site/form", form(false)).await;
    assert_eq!(refused.error().2.as_deref(), Some("is_active"));

    let off = json!({ "version": 2, "is_on": false });
    scene.as_ana("PUT", "/site/state", off).await.data();
    scene.as_ana("PUT", "/site/form", form(false)).await.data();
}

#[tokio::test]
async fn a_text_that_waits_for_the_broker_never_reaches_the_public() {
    let scene = Scene::new();
    let form = |text: &str| json!({ "version": 1, "is_active": true, "consent_text": text, "policy_url": null });
    let turn = async |is_on: bool| {
        let version = scene.sites.site(scene.ana).unwrap().version;
        let body = json!({ "version": version, "is_on": is_on });
        scene.as_ana("PUT", "/site/state", body).await
    };
    let suggested = "Autorizo a Ana. Posso pedir a exclusão por [seu contato].";
    let headline = "Casas em [sua cidade]";

    // On: it is not saved.
    let before = scene.sites.site(scene.ana);
    let refused = scene.as_ana("PUT", "/site/form", form(suggested)).await;
    assert_eq!(refused.error().2.as_deref(), Some("consent_text"));
    assert_eq!(refused.message(), "Troque [seu contato] pelo que falta.");
    let look_of = |version, headline: &str| look(version, json!(headline), json!("62900000000"));
    let refused = scene.as_ana("PUT", "/site", look_of(1, headline)).await;
    assert_eq!(refused.error().2.as_deref(), Some("headline"));
    assert_eq!(scene.sites.site(scene.ana), before);
    let kept = scene.as_ana("GET", "/site/form", json!({})).await.data();
    assert_eq!(kept["consent_text"], "Autorizo o contato.");
    let common = form("Autorizo a Ana [CRECI 00000].");
    scene.as_ana("PUT", "/site/form", common).await.data();
    let common = look_of(1, "[Novo] Casas [85 m²]");
    scene.as_ana("PUT", "/site", common).await.data();

    // Off: it is a draft, and holds the turning on.
    turn(false).await.data();
    scene
        .as_ana("PUT", "/site/form", form(suggested))
        .await
        .data();
    let version = scene.sites.site(scene.ana).unwrap().version;
    let draft = look_of(version, headline);
    scene.as_ana("PUT", "/site", draft).await.data();
    scene.world.change_broker(scene.ana, |broker| {
        broker.presentation = Some("Trabalho em [preencher]".into());
        broker.professional_name = Some("[nome]".into());
    });
    let refused = turn(true).await;
    assert_eq!(refused.error().1, "refused");
    assert_eq!(
        refused.message(),
        "Falta para ligar o site: texto da autorização do formulário, que ainda tem [seu contato], \
         frase do site, que ainda tem [sua cidade], nome profissional no perfil, que ainda tem [nome], \
         apresentação no perfil, que ainda tem [preencher]."
    );
    assert!(!scene.sites.site(scene.ana).unwrap().is_on);
    scene.world.change_broker(scene.ana, |broker| {
        broker.presentation = None;
        broker.professional_name = Some("Ana Exemplo".into());
    });
    let finished = form("Autorizo a Ana. Posso pedir a exclusão por ana@example.com.");
    scene.as_ana("PUT", "/site/form", finished).await.data();
    assert!(turn(true).await.message().ends_with("[sua cidade]."));
    let finished = look_of(version + 1, "Casas em Goiânia");
    scene.as_ana("PUT", "/site", finished).await.data();
    assert_eq!(turn(true).await.data()["state"], "on");

    // A property goes to the site in the act of saving it.
    let photo = Uuid::now_v7();
    for (field, value) in [
        ("title", json!("Casa em [seu bairro]")),
        ("description", json!("Fale por [telefone]")),
        (
            "photos",
            json!([{ "photo_id": photo, "caption": "[inserir legenda]" }]),
        ),
    ] {
        let mut listing = json!({
            "version": 0, "source_hash": "x", "title": null, "description": null, "photos": [], "is_checked": true
        });
        listing[field] = value;
        let path = format!("/site/listings/{}", Uuid::now_v7());
        let refused = scene.as_ana("PUT", &path, listing).await;
        assert_eq!(refused.error().2.as_deref(), Some(field));
    }
    assert!(scene.world.desk_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_portrait_is_a_copy_and_the_old_one_leaves() {
    let scene = Scene::new();
    let use_photo = async |version: i64, is_used: bool| {
        let body = json!({ "version": version, "is_used": is_used });
        scene.as_ana("PUT", "/site/portrait", body).await
    };
    let files = async || {
        let files = scene.storage.list(scene.ana, "site-portraits").await;
        files.unwrap().len()
    };
    let first = use_photo(1, true).await.data();
    let image = |width: u32| json!({ "width": width, "height": width, "url": format!("/api/site/preview/portrait/{width}") });
    let expected = json!({ "images": [image(160), image(400)], "is_outdated": false });
    assert_eq!(first["portrait"], expected);
    let key = scene.sites.site(scene.ana).unwrap().portrait.unwrap().key;
    let public = format!("/public/site-portraits/{key}");
    let copy = scene.read(&format!("{public}/160")).await;
    assert_eq!(copy.bytes, b"webp 160");
    assert_eq!(copy.headers[header::CONTENT_TYPE], "image/webp");
    assert_eq!(scene.read(&format!("{public}/480")).await.status, 404);
    let preview = scene.as_ana("GET", "/site/preview/portrait/400", json!({}));
    assert_eq!(preview.await.bytes, b"webp 400");
    let bia = owner(scene.bia);
    let bia = scene.signed_in(&bia, "GET", "/site/preview/portrait/160", json!({}));
    assert_eq!(bia.await.status, 404);

    scene.world.change_broker(scene.ana, |broker| {
        broker.photo_key = Some("photos/second.jpg".into());
    });
    let outdated = scene.as_ana("GET", "/site", json!({})).await.data();
    assert_eq!(outdated["portrait"]["is_outdated"], true);
    assert_eq!(use_photo(1, true).await.error().1, "conflict");
    assert_eq!(files().await, 2);

    *scene.world.profile_photo.lock().unwrap() = Some(vec![9; 100]);
    let second = use_photo(2, true).await.data();
    assert_eq!(second["portrait"]["images"].as_array().unwrap().len(), 1);
    assert_eq!(second["portrait"]["is_outdated"], false);
    assert_eq!(files().await, 1);
    assert_eq!(scene.read(&format!("{public}/160")).await.status, 404);

    let none = use_photo(3, false).await.data();
    assert_eq!((&none["portrait"], files().await), (&json!(null), 0));
    scene
        .world
        .change_broker(scene.ana, |broker| broker.photo_key = None);
    let refused = use_photo(4, true).await;
    assert_eq!(refused.error().2.as_deref(), Some("is_used"));
}

#[tokio::test]
async fn a_large_photo_has_a_copy_for_a_large_opening() {
    let scene = Scene::new();
    *scene.world.profile_photo.lock().unwrap() = Some(vec![9; 2000]);
    let body = json!({ "version": 1, "is_used": true });
    let saved = scene.as_ana("PUT", "/site/portrait", body).await.data();
    let images = saved["portrait"]["images"].as_array().unwrap().iter();
    let widths: Vec<_> = images.map(|image| image["width"].clone()).collect();
    assert_eq!(widths, [160, 480, 960]);
}

#[tokio::test]
async fn a_portrait_that_lost_to_another_request_leaves_no_file() {
    let scene = Scene::new();
    let scene_of = scene.sites.site(scene.ana).unwrap();
    scene.sites.lose_the_next_save(Site {
        version: 2,
        address: Some(address("ana-exemplo")),
        ..scene_of
    });
    let body = json!({ "version": 1, "is_used": true });
    let refused = scene.as_ana("PUT", "/site/portrait", body).await;
    assert_eq!(refused.error().1, "conflict");
    let files = scene.storage.list(scene.ana, "site-portraits").await;
    assert_eq!(files.unwrap(), Vec::<String>::new());
    let stored = scene.sites.find(scene.ana).await.unwrap().unwrap();
    assert_eq!((stored.version, stored.portrait), (2, None));
}

#[tokio::test]
async fn the_properties_of_the_panel_go_to_their_port() {
    let scene = Scene::new();
    let id = Uuid::now_v7();
    let one = format!("/site/listings/{id}");
    let listing = json!({
        "version": 0, "source_hash": "x", "title": null, "description": null, "photos": [], "is_checked": true
    });
    let empty = scene.as_ana("GET", "/site/listings", json!({})).await;
    assert_eq!(empty.json()["meta"]["per_page"], 20);
    let first = "/site/listings?has_hold=true&per_page=5";
    let first = scene.as_ana("GET", first, json!({})).await;
    assert_eq!(first.json()["meta"]["per_page"], 5);
    for (method, path, body, status) in [
        ("GET", one.clone(), json!({}), 404),
        ("PUT", one.clone(), listing, 404),
        ("DELETE", format!("{one}?version=1"), json!({}), 404),
        (
            "PUT",
            "/site/highlights".into(),
            json!({ "property_ids": [id] }),
            204,
        ),
    ] {
        let answer = scene.as_ana(method, &path, body).await;
        assert_eq!(answer.status.as_u16(), status, "{method} {path}");
    }
    let calls = std::mem::take(&mut *scene.world.desk_calls.lock().unwrap());
    let expected = [
        "list chosen",
        "list filtered",
        "draft",
        "save",
        "take_off",
        "highlight",
    ];
    assert_eq!(calls, expected);
    for (method, path) in [
        ("GET", "/site/listings?per_page=101".to_string()),
        ("DELETE", one.clone()),
        ("PUT", one),
    ] {
        let refused = scene.as_ana(method, &path, json!({})).await;
        assert_eq!(refused.status, 422, "{method} {path}");
    }
    assert!(scene.world.desk_calls.lock().unwrap().is_empty());
}

#[test]
fn only_20_images_are_read_at_a_time() {
    let room = ImageRoom::default();
    let mut inside: Vec<_> = (0..20).map(|_| room.enter().unwrap()).collect();
    let Err(refused) = room.enter() else {
        panic!("one more came in");
    };
    assert!(matches!(refused, UseCaseError::Busy { .. }));
    assert_eq!(
        (refused.status().as_u16(), refused.retry_after_seconds()),
        (503, Some(1))
    );
    inside.pop();
    assert!(room.enter().is_ok());
}
