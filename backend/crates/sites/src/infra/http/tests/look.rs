use serde_json::{Value, json};
use shared_kernel::AuditEntry;
use utoipa::OpenApi;
use uuid::Uuid;

use super::{ApiDoc, Scene};
use crate::application::fakes::{listing, owner, rent, sale};
use crate::application::ports::ImageSize;
use crate::enterprise::entities::{Portrait, PortraitSize, Site};
use crate::enterprise::value_objects::ReadyLook;

pub const SITE: &str = "/public/sites/ana-exemplo";
const OF_THE_SCENES: &str = include_str!("../../../../../../../frontend/e2e/site-templates.json");

pub fn put_listings(scene: &Scene, count: i32, width: u32) {
    scene.world.listings.lock().unwrap().clear();
    for code_number in 1..=count {
        let mut one = listing(code_number, sale(), rent());
        one.card.cover.sizes = [320, width]
            .map(|width| ImageSize { width, height: 240 })
            .to_vec();
        scene.world.put_listing(scene.ana, one);
    }
}

pub fn put_portrait(scene: &Scene, is_there: bool) {
    let portrait = is_there.then(|| Portrait {
        key: Uuid::nil(),
        source: "photos/first.jpg".into(),
        sizes: vec![PortraitSize {
            width: 960,
            height: 960,
        }],
    });
    let site = scene.sites.site(scene.ana).unwrap();
    scene.sites.put(Site { portrait, ..site });
}

pub async fn choose(scene: &Scene, version: i64, ready: ReadyLook) -> Value {
    let body = json!({ "version": version, "ready": ready.as_str() });
    scene.as_ana("PUT", "/site/look", body).await.data()
}

pub async fn look(scene: &Scene) -> Value {
    scene.read(SITE).await.data()["look"].clone()
}

pub fn blocks(look: &Value) -> Vec<&str> {
    let blocks = look["home"].as_array().unwrap().iter();
    blocks
        .map(|block| block["block"].as_str().unwrap())
        .collect()
}

fn size_of_the_highlights(look: &Value) -> &Value {
    let mut blocks = look["home"].as_array().unwrap().iter();
    let highlights = blocks.find(|block| block["block"] == "highlights");
    &highlights.unwrap()["size"]
}

/// Of which property it is, `portrait` or `none`.
pub fn whose(picture: &Value) -> String {
    match (picture, picture["listing"]["slug"].as_str()) {
        (Value::Null, _) => "none".into(),
        (_, None) => "portrait".into(),
        (_, Some(slug)) => slug.rsplit('-').next().unwrap().into(),
    }
}

#[tokio::test]
async fn each_ready_template_arranges_the_same_content_in_its_way() {
    let scene = Scene::new();
    put_listings(&scene, 7, 1920);
    put_portrait(&scene, true);
    let mut contents = Vec::new();
    for (version, ready, size, order, highlights, count, pictures) in [
        (
            1,
            ReadyLook::Showcase,
            "large",
            vec!["search", "highlights", "areas", "contact"],
            "first_large",
            6,
            ["portrait", "0001"],
        ),
        (
            1,
            ReadyLook::Portrait,
            "large",
            vec!["about", "highlights", "areas", "contact"],
            "equal",
            3,
            ["portrait", "portrait"],
        ),
        (
            2,
            ReadyLook::Direct,
            "small",
            vec!["search", "highlights", "contact"],
            "equal",
            6,
            ["none", "none"],
        ),
        (
            3,
            ReadyLook::Districts,
            "small",
            vec!["areas", "search", "highlights", "contact"],
            "list",
            6,
            ["portrait", "0001"],
        ),
    ] {
        let mine = choose(&scene, version, ready).await;
        assert_eq!(mine["look_name"], ready.name());
        assert_eq!(mine["look"]["from"]["ready"], ready.as_str());
        assert_eq!(mine["look_notices"], json!([]));
        let mut site = scene.read(SITE).await.data();
        let look = site.as_object_mut().unwrap().remove("look").unwrap();
        assert_eq!(look["opening"]["size"], size);
        assert_eq!(blocks(&look), order);
        assert_eq!(size_of_the_highlights(&look), highlights);
        let shown = [&look["opening"], &look["contact_page"]].map(|part| whose(&part["picture"]));
        assert_eq!(shown, pictures);
        let shown = site["highlights"]["listings"].as_array_mut().unwrap();
        assert_eq!(shown.len(), count);
        shown.truncate(3);
        contents.push(site);
        let preview = scene.as_ana("GET", "/site/preview", json!({})).await.data();
        assert_eq!(blocks(&preview["look"]), order);
    }
    assert!(contents.iter().all(|content| *content == contents[0]));
}

#[tokio::test]
async fn what_there_is_not_to_show_leaves_no_empty_place() {
    let scene = Scene::new();
    let notices = async || {
        let mine = scene.as_ana("GET", "/site", json!({})).await.data();
        let notices = mine["look_notices"].as_array().unwrap().iter();
        let kinds = notices.map(|notice| notice["kind"].as_str().unwrap().to_string());
        kinds.collect::<Vec<_>>()
    };
    put_portrait(&scene, true);
    for (count, width, size, has_search, said) in [
        (6, 1024, "first_large", true, vec![]),
        (6, 1023, "equal", true, vec!["small_first_photo"]),
        (4, 1920, "first_large", true, vec![]),
        (3, 1920, "first_large", false, vec!["few_listings"]),
        (2, 1920, "equal", false, vec!["few_listings"]),
        (2, 1023, "equal", false, vec!["few_listings"]),
        (1, 1920, "first_large", false, vec!["few_listings"]),
        (0, 1920, "first_large", false, vec!["no_listings"]),
    ] {
        put_listings(&scene, count, width);
        let look = look(&scene).await;
        assert_eq!(size_of_the_highlights(&look), size, "{count} {width}");
        assert_eq!(blocks(&look).contains(&"search"), has_search, "{count}");
        assert_eq!(notices().await, said, "{count} {width}");
    }

    // Without the property the contact has the broker. Without the photo the opening has no picture.
    let pictures = async || {
        let look = look(&scene).await;
        [&look["opening"], &look["contact_page"]].map(|part| whose(&part["picture"]))
    };
    assert_eq!(pictures().await, ["portrait", "portrait"]);
    put_portrait(&scene, false);
    assert_eq!(pictures().await, ["none", "none"]);
    assert_eq!(notices().await, ["no_portrait", "no_listings"]);
    put_listings(&scene, 6, 1920);
    assert_eq!(pictures().await, ["none", "0001"]);
    assert_eq!(notices().await, ["no_portrait"]);

    choose(&scene, 1, ReadyLook::Portrait).await;
    scene.world.change_broker(scene.ana, |broker| {
        broker.presentation = None;
        broker.cities.clear();
        broker.neighborhoods.clear();
    });
    assert_eq!(blocks(&look(&scene).await), ["highlights", "contact"]);
    let said = ["no_portrait", "no_presentation", "no_areas"];
    assert_eq!(notices().await, said);
}

#[tokio::test]
async fn a_property_that_leaves_the_site_takes_its_picture_at_the_next_reading() {
    let scene = Scene::new();
    put_listings(&scene, 6, 1920);
    let picture = async || whose(&look(&scene).await["contact_page"]["picture"]);
    assert_eq!(picture().await, "0001");
    scene.world.listings.lock().unwrap().remove(0);
    assert_eq!(picture().await, "0002");
}

#[tokio::test]
async fn changing_and_undoing_touch_only_the_look_and_its_colour() {
    let scene = Scene::new();
    let undo = async |version: i64| {
        let body = json!({ "version": version });
        scene.as_ana("POST", "/site/look/undo", body).await
    };
    let nowhere = undo(1).await;
    assert_eq!(nowhere.error().1, "refused");
    assert_eq!(nowhere.message(), "Não há um modelo anterior para voltar.");

    let without_the_look = |mut mine: Value| {
        let fields = mine.as_object_mut().unwrap();
        for field in ["version", "accent"] {
            fields.remove(field);
        }
        fields.retain(|name, _| !name.contains("look"));
        mine
    };
    let first = scene.as_ana("GET", "/site", json!({})).await.data();
    assert_eq!(first["has_previous_look"], false);
    scene.sites.take_events();
    let direct = choose(&scene, 1, ReadyLook::Direct).await;
    assert_eq!(direct["has_previous_look"], true);
    let body = json!({
        "version": 2, "headline": null, "accent": "blue", "whatsapp": first["whatsapp"].as_str().map(|digits| format!("+{digits}"))
    });
    let painted = scene.as_ana("PUT", "/site", body).await.data();
    assert_eq!(
        (&painted["look"], &painted["has_previous_look"]),
        (&direct["look"], &json!(true))
    );
    let back = undo(3).await.data();
    assert_eq!(
        (&back["look"], &back["accent"]),
        (&first["look"], &json!("black"))
    );
    let again = undo(4).await.data();
    assert_eq!(
        (&again["look"], &again["accent"]),
        (&direct["look"], &json!("blue"))
    );
    for mine in [direct, painted, back, again] {
        assert_eq!(without_the_look(mine), without_the_look(first.clone()));
    }

    let events = scene.sites.take_events();
    let changes = events.iter().map(|event| {
        let entry = AuditEntry::from_event(event).unwrap();
        entry.changes().clone()
    });
    assert_eq!(
        changes.collect::<Vec<_>>(),
        [
            json!({ "look": ["showcase", "direct"], "look_step": "used" }),
            json!({ "accent": ["black", "blue"] }),
            json!({ "look": ["direct", "showcase"], "look_step": "undone", "accent": ["blue", "black"] }),
            json!({ "look": ["showcase", "direct"], "look_step": "undone", "accent": ["black", "blue"] }),
        ]
    );
}

#[tokio::test]
async fn the_same_template_again_saves_nothing_and_an_old_page_is_refused() {
    let scene = Scene::new();
    let same = choose(&scene, 1, ReadyLook::Showcase).await;
    assert_eq!(
        (&same["version"], &same["has_previous_look"]),
        (&json!(1), &json!(false))
    );
    choose(&scene, 1, ReadyLook::Direct).await;
    choose(&scene, 2, ReadyLook::Direct).await;
    let site = scene.sites.site(scene.ana).unwrap();
    assert_eq!(site.version, 2);
    for (method, path, body) in [
        (
            "PUT",
            "/site/look",
            json!({ "version": 1, "ready": "districts" }),
        ),
        ("POST", "/site/look/undo", json!({ "version": 1 })),
    ] {
        let refused = scene.as_ana(method, path, body).await;
        assert_eq!(refused.error().1, "conflict", "{path}");
    }
    for body in [
        json!({ "version": 2, "ready": "outro" }),
        json!({ "version": 2 }),
        json!({ "version": 2, "ready": "districts", "look": { "home": [] } }),
        json!({ "version": 2, "ready": "districts", "html": "<b>" }),
        json!({ "version": 2, "ready": "districts", "template_id": Uuid::nil() }),
        json!({ "version": 2, "template_id": "outro" }),
    ] {
        let refused = scene.as_ana("PUT", "/site/look", body.clone()).await;
        assert_eq!(refused.error().0, 422, "{body}");
    }
    let undo = "/site/look/undo";
    for body in [json!({}), json!({ "version": 2, "ready": "districts" })] {
        let refused = scene.as_ana("POST", undo, body.clone()).await;
        assert_eq!(refused.error().0, 422, "{body}");
    }
    let doc = serde_json::to_value(ApiDoc::openapi()).unwrap();
    assert!(doc["paths"][undo]["post"]["responses"]["422"].is_object());
    assert_eq!(scene.sites.site(scene.ana), Some(site));
}

#[tokio::test]
async fn the_templates_are_the_four_and_the_first_is_of_a_new_site() {
    let scene = Scene::new();
    let path = "/site/templates";
    let templates = scene.as_ana("GET", path, json!({})).await.data();
    let ready = templates["ready"].as_array().unwrap();
    let names: Vec<_> = ready.iter().map(|one| one["name"].clone()).collect();
    assert_eq!(
        names,
        ["Vitrine", "Apresentação", "Busca primeiro", "Bairros"]
    );
    scene.sites.forget(scene.bia);
    let bia = owner(scene.bia);
    let mine = scene.signed_in(&bia, "GET", "/site", json!({})).await;
    let mine = mine.data();
    assert_eq!(
        (&mine["version"], &mine["look"]),
        (&json!(0), &ready[0]["look"])
    );
}

#[tokio::test]
async fn the_scenes_have_the_templates_of_the_server() {
    let scene = Scene::new();
    let templates = scene.as_ana("GET", "/site/templates", json!({})).await;
    let of_the_scenes: Value = serde_json::from_str(OF_THE_SCENES).unwrap();
    assert_eq!(templates.data()["ready"], of_the_scenes);
}

#[tokio::test]
async fn a_template_is_seen_with_the_own_content_before_it_is_chosen() {
    let scene = Scene::new();
    put_listings(&scene, 7, 1920);
    put_portrait(&scene, true);
    let before = scene.sites.site(scene.ana).unwrap();

    for ready in ReadyLook::ALL {
        let path = format!("/site/preview?ready={}", ready.as_str());
        let seen = scene.as_ana("GET", &path, json!({})).await.data();
        scene.sites.put(crate::enterprise::entities::Site {
            look: ready.look(),
            ..before.clone()
        });
        assert_eq!(
            seen,
            scene.as_ana("GET", "/site/preview", json!({})).await.data()
        );
        scene.sites.put(before.clone());
    }
    assert_eq!(scene.sites.site(scene.ana).unwrap().version, before.version);
    assert_eq!(blocks(&look(&scene).await)[0], "search");

    let refused = scene
        .as_ana("GET", "/site/preview?ready=other", json!({}))
        .await;
    assert_eq!(refused.status, 422);
}
