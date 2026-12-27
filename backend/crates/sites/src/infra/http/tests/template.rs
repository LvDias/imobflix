use serde_json::{Value, json};
use shared_kernel::AuditEntry;
use uuid::Uuid;

use super::Scene;
use super::look::{SITE, blocks, look, put_listings, put_portrait, whose};
use crate::application::fakes::{listing, owner, sale};
use crate::application::ports::KeyedPhoto;
use crate::application::repositories::traits::{MAX_TEMPLATES, UnreadableTemplate};

const TEMPLATES: &str = "/site/templates";

fn arrangement() -> Value {
    json!({
        "opening": { "size": "small", "picture": { "source": "portrait" } },
        "home": [
            { "block": "about" },
            { "block": "highlights", "size": "list", "up_to": 3 },
            { "block": "contact" },
        ],
        "contact_page": { "picture": null },
    })
}

pub fn draft() -> Value {
    json!({ "accent": "green", "look": arrangement() })
}

pub fn body(name: &str) -> Value {
    json!({ "name": name, "accent": "green", "look": arrangement() })
}

pub fn changed(version: i64, name: &str) -> Value {
    json!({ "version": version, "name": name, "accent": "green", "look": arrangement() })
}

async fn made(scene: &Scene, body: Value) -> Value {
    let answer = scene.as_ana("POST", TEMPLATES, body).await;
    assert_eq!(answer.status, 201);
    answer.data()
}

fn path_of(template: &Value) -> String {
    format!("{TEMPLATES}/{}", template["id"].as_str().unwrap())
}

async fn used(scene: &Scene, version: i64, template: &Value) -> Value {
    let body = json!({ "version": version, "template_id": template["id"] });
    scene.as_ana("PUT", "/site/look", body).await.data()
}

async fn mine(scene: &Scene) -> Value {
    scene.as_ana("GET", "/site", json!({})).await.data()
}

fn picture(key: Uuid) -> Value {
    json!({ "source": "photo", "key": key })
}

#[tokio::test]
async fn the_site_has_a_copy_that_no_change_of_the_template_reaches() {
    let scene = Scene::new();
    put_listings(&scene, 6, 1920);
    let first = mine(&scene).await;
    assert_eq!(first["own_template_state"], json!(null));
    let template = made(&scene, body("  Meu modelo ")).await;
    assert_eq!(
        (&template["name"], &template["version"], &template["accent"]),
        (&json!("Meu modelo"), &json!(1), &json!("green"))
    );
    assert_eq!(
        template["look"]["from"],
        json!({ "ready": null, "template_id": template["id"] })
    );
    let listed = scene.as_ana("GET", TEMPLATES, json!({})).await.data();
    assert_eq!(listed["own"], json!([template]));
    assert_eq!(listed["ready"].as_array().unwrap().len(), 4);
    assert_eq!(mine(&scene).await, first);

    // Seeing the site is in the audit too.
    scene.sites.take_events();
    let copied = used(&scene, 1, &template).await;
    let shown = scene.read(SITE).await.data();
    assert_eq!(copied["look"], template["look"]);
    let state = |mine: &Value| {
        ["look_name", "own_template_state", "accent"].map(|field| mine[field].clone())
    };
    assert_eq!(state(&copied), ["Meu modelo", "current", "green"]);
    assert_eq!(blocks(&shown["look"]), ["about", "highlights", "contact"]);

    // Only another name: the site has nothing to update.
    let path = path_of(&template);
    let renamed = scene.as_ana("PUT", &path, changed(1, "Outro nome")).await;
    assert_eq!(renamed.data()["version"], 2);
    assert_eq!(
        state(&mine(&scene).await),
        ["Outro nome", "current", "green"]
    );
    let mut other = changed(2, "Outro nome");
    other["accent"] = json!("pink");
    other["look"]["home"] = json!([{ "block": "contact" }]);
    scene.as_ana("PUT", &path, other).await.data();
    assert_eq!(
        state(&mine(&scene).await),
        ["Outro nome", "changed", "green"]
    );
    assert_eq!(scene.read(SITE).await.data(), shown);

    // The colour that the site had is not kept: the one of the template comes back.
    let updated = used(&scene, 2, &template).await;
    assert_eq!(state(&updated), ["Outro nome", "current", "pink"]);
    let shown = scene.read(SITE).await.data();
    let gone = format!("{path}?version=3");
    assert_eq!(scene.as_ana("DELETE", &gone, json!({})).await.status, 204);
    let deleted = "Modelo próprio, já apagado da lista";
    assert_eq!(state(&mine(&scene).await), [deleted, "deleted", "pink"]);
    assert_eq!(scene.read(SITE).await.data(), shown);

    let entries = scene.templates.take_events();
    let entries = entries.iter().map(|event| {
        let entry = AuditEntry::from_event(event).unwrap();
        entry.changes().clone()
    });
    let changed = json!({ "changed": true });
    assert_eq!(
        entries.collect::<Vec<_>>(),
        [
            json!({}),
            json!({ "name": changed }),
            json!({ "look": changed, "accent": ["green", "pink"] }),
            json!({}),
        ]
    );
    let of_the_site = scene.sites.take_events();
    let entry = AuditEntry::from_event(&of_the_site[0]).unwrap();
    assert_eq!(entry.changes()["template_id"], template["id"]);
}

#[tokio::test]
async fn what_is_not_a_template_is_refused_and_nothing_is_saved() {
    let scene = Scene::new();
    let shown = scene.world.put_listing(scene.ana, listing(1, sale(), None));
    let of_bia = scene.world.put_listing(scene.bia, listing(2, sale(), None));
    let held = Uuid::new_v4();
    let photo = KeyedPhoto {
        public_key: held,
        code_number: 3,
        shown: None,
    };
    scene
        .world
        .held_photos
        .lock()
        .unwrap()
        .push((scene.ana, photo));
    let template = made(&scene, body("Meu modelo")).await;
    let before = scene.templates.all();
    scene.templates.take_events();

    let with = |change: &dyn Fn(&mut Value)| {
        let mut sent = body("Outro");
        change(&mut sent);
        sent
    };
    let block = |block: Value| {
        with(&move |sent| sent["look"]["home"] = json!([block, { "block": "contact" }]))
    };
    let highlights =
        |up_to: Value| block(json!({ "block": "highlights", "size": "list", "up_to": up_to }));
    let opening = |key: Uuid| with(&move |sent| sent["look"]["opening"]["picture"] = picture(key));
    for (sent, field) in [
        (block(json!({ "block": "video" })), None),
        (block(json!({ "block": "search", "html": "<b>" })), None),
        (block(json!({ "block": "contact" })), Some("look")),
        (highlights(json!(4)), Some("look")),
        (highlights(json!(-3)), None),
        (
            with(&|sent| sent["look"]["home"] = json!([{ "block": "about" }])),
            Some("look"),
        ),
        (
            with(&|sent| sent["look"]["home"] = json!([{ "block": "about", "text": "<b>" }])),
            None,
        ),
        (with(&|sent| sent["look"]["html"] = json!("<b>")), None),
        (with(&|sent| sent["look"]["format"] = json!(2)), None),
        (
            with(&|sent| sent["look"]["from"] = json!({ "ready": "direct" })),
            None,
        ),
        (
            with(&|sent| {
                sent["look"]["opening"]["picture"] = json!({ "source": "portrait", "key": "x" });
            }),
            None,
        ),
        (with(&|sent| sent["accent"] = json!("#ff0000")), None),
        (with(&|sent| sent["name"] = json!("  ")), Some("name")),
        (
            with(&|sent| sent["name"] = json!("a".repeat(61))),
            Some("name"),
        ),
        (
            with(&|sent| sent["name"] = json!("meu MODELO")),
            Some("name"),
        ),
        (
            with(&|sent| sent["look"]["x"] = json!("a".repeat(8193))),
            None,
        ),
        (opening(of_bia), Some("opening_picture")),
        (opening(held), Some("opening_picture")),
        (opening(Uuid::new_v4()), Some("opening_picture")),
        (
            with(&|sent| sent["look"]["contact_page"]["picture"] = picture(held)),
            Some("contact_picture"),
        ),
    ] {
        let answer = scene.as_ana("POST", TEMPLATES, sent.clone()).await;
        let (status, _, said) = answer.error();
        assert_eq!((status, said.as_deref()), (422, field), "{sent}");
    }
    let mut left = changed(1, "Meu modelo");
    left["look"]["opening"]["picture"] = picture(held);
    let refused = scene.as_ana("PUT", &path_of(&template), left).await;
    assert_eq!(refused.message(), "Esta foto saiu do site. Escolha outra.");
    let same = changed(1, "Meu modelo");
    let same = scene.as_ana("PUT", &path_of(&template), same).await;
    assert_eq!(same.data(), template);
    for (method, path, sent) in [
        ("PUT", path_of(&template), changed(2, "Outro")),
        (
            "DELETE",
            format!("{}?version=2", path_of(&template)),
            json!({}),
        ),
    ] {
        let refused = scene.as_ana(method, &path, sent).await;
        assert_eq!(refused.error().1, "conflict", "{method}");
    }
    assert_eq!(scene.templates.all(), before);
    assert!(scene.templates.take_events().is_empty());

    made(&scene, opening(shown)).await;
    for number in 2..MAX_TEMPLATES {
        made(&scene, body(&format!("Modelo {number}"))).await;
    }
    let full = scene.as_ana("POST", TEMPLATES, body("Mais um")).await;
    assert_eq!(full.error().1, "refused");
    assert_eq!(
        full.message(),
        "Você já tem 20 modelos. Apague um para criar outro."
    );
}

#[tokio::test]
async fn another_account_finds_nothing_of_a_template_in_any_route() {
    let scene = Scene::new();
    let template = made(&scene, body("Meu modelo")).await;
    let before = scene.templates.all();
    let bia = owner(scene.bia);
    let id = template["id"].as_str().unwrap();
    let as_bia = async |method: &str, path: &str, sent: Value| {
        scene.signed_in(&bia, method, path, sent).await
    };
    let look = json!({ "version": 1, "template_id": id });
    let path = path_of(&template);
    for (method, path, sent) in [
        ("PUT", path.clone(), changed(1, "Outro")),
        ("DELETE", format!("{path}?version=1"), json!({})),
        ("PUT", "/site/look".into(), look),
        ("GET", format!("/site/preview?template_id={id}"), json!({})),
    ] {
        let refused = as_bia(method, &path, sent.clone()).await;
        assert_eq!(refused.error().0, 404, "{method} {path}");
        let unknown = path.replace(id, &Uuid::nil().to_string());
        let sent = match path.ends_with("/look") {
            true => json!({ "version": 1, "template_id": Uuid::nil() }),
            false => sent,
        };
        let unknown = as_bia(method, &unknown, sent).await;
        assert_eq!(refused.json(), unknown.json(), "{method} {path}");
    }
    let listed = as_bia("GET", TEMPLATES, json!({})).await.data();
    assert_eq!(listed["own"], json!([]));
    // The name is only of each account.
    let of_bia = as_bia("POST", TEMPLATES, body("Meu modelo")).await;
    assert_eq!(of_bia.status, 201);
    assert_eq!(scene.templates.all()[..1], before);
}

#[tokio::test]
async fn one_that_cannot_be_read_can_only_be_deleted_and_by_its_account() {
    let scene = Scene::new();
    let id = Uuid::now_v7();
    let of_later = UnreadableTemplate {
        id,
        version: 3,
        name: "Do futuro".into(),
    };
    scene.templates.put_unreadable(scene.ana, of_later);
    let listed = scene.as_ana("GET", TEMPLATES, json!({})).await.data();
    assert_eq!(listed["own"], json!([]));
    let told = json!([{ "id": id, "version": 3, "name": "Do futuro" }]);
    assert_eq!(listed["unreadable"], told);

    let path = format!("{TEMPLATES}/{id}");
    let bia = owner(scene.bia);
    let of_bia = scene.signed_in(&bia, "GET", TEMPLATES, json!({})).await;
    assert_eq!(of_bia.data()["unreadable"], json!([]));
    let delete = format!("{path}?version=3");
    let refused = scene.signed_in(&bia, "DELETE", &delete, json!({})).await;
    assert_eq!(refused.error().0, 404);
    let changed = scene.as_ana("PUT", &path, changed(3, "Outro")).await;
    assert_eq!(changed.error().0, 404);
    let old = format!("{path}?version=2");
    let old = scene.as_ana("DELETE", &old, json!({})).await;
    assert_eq!(old.error().1, "conflict");
    assert!(scene.templates.take_events().is_empty());

    assert_eq!(scene.as_ana("DELETE", &delete, json!({})).await.status, 204);
    let listed = scene.as_ana("GET", TEMPLATES, json!({})).await.data();
    assert_eq!(listed["unreadable"], json!([]));
    assert_eq!(scene.templates.take_events().len(), 1);
}

#[tokio::test]
async fn a_site_does_not_say_that_one_that_cannot_be_read_was_deleted() {
    let scene = Scene::new();
    let template = made(&scene, body("Meu modelo")).await;
    used(&scene, 1, &template).await;
    let said = async || {
        let mine = mine(&scene).await;
        ["look_name", "own_template_state"].map(|field| mine[field].clone())
    };
    let delete = format!("{}?version=1", path_of(&template));
    assert_eq!(scene.as_ana("DELETE", &delete, json!({})).await.status, 204);
    let deleted = "Modelo próprio, já apagado da lista";
    assert_eq!(said().await, [deleted, "deleted"]);
    let of_later = UnreadableTemplate {
        id: template["id"].as_str().unwrap().parse().unwrap(),
        version: 2,
        name: "Meu modelo".into(),
    };
    scene.templates.put_unreadable(scene.ana, of_later);
    let unreadable = "Modelo próprio, que não deu para ler";
    assert_eq!(said().await, [unreadable, "deleted"]);
}

#[tokio::test]
async fn a_chosen_photo_leaves_the_site_with_its_property() {
    let scene = Scene::new();
    put_listings(&scene, 6, 1920);
    let key = scene.world.listings.lock().unwrap()[4]
        .1
        .card
        .cover
        .public_key;
    let mut sent = body("Com foto");
    sent["look"]["opening"]["picture"] = picture(key);
    sent["look"]["contact_page"]["picture"] = picture(key);
    let template = made(&scene, sent.clone()).await;
    let copied = used(&scene, 1, &template).await;
    assert_eq!(copied["look_notices"], json!([]));
    let pictures = async || {
        let look = look(&scene).await;
        [&look["opening"], &look["contact_page"]].map(|part| whose(&part["picture"]))
    };
    assert_eq!(pictures().await, ["0005", "0005"]);

    scene.world.listings.lock().unwrap().remove(4);
    let photo = KeyedPhoto {
        public_key: key,
        code_number: 5,
        shown: None,
    };
    let held = &scene.world.held_photos;
    held.lock().unwrap().push((scene.ana, photo));
    // The contact goes on to the first highlight, and the opening never does.
    assert_eq!(pictures().await, ["none", "0001"]);
    let notice = |kind: &str, code: Option<&str>| json!({ "kind": kind, "code": code });
    assert_eq!(
        mine(&scene).await["look_notices"],
        json!([
            notice("opening_photo_left", Some("IM-0005")),
            notice("contact_photo_left", Some("IM-0005")),
        ])
    );
    // It may come back, so the template goes on being changed with it. A new one does not begin with it.
    sent["name"] = json!("Outro nome");
    let again = scene.as_ana("POST", TEMPLATES, sent.clone()).await;
    assert_eq!(again.error().2.as_deref(), Some("opening_picture"));
    sent["version"] = json!(1);
    let renamed = scene.as_ana("PUT", &path_of(&template), sent).await;
    assert_eq!(renamed.data()["name"], "Outro nome");

    held.lock().unwrap().clear();
    assert_eq!(
        mine(&scene).await["look_notices"],
        json!([
            notice("opening_photo_left", None),
            notice("contact_photo_left", None),
        ])
    );
}

#[tokio::test]
async fn an_arrangement_is_seen_before_it_is_saved_and_the_preview_saves_nothing() {
    let scene = Scene::new();
    put_listings(&scene, 6, 1920);
    put_portrait(&scene, true);
    let before = scene.sites.site(scene.ana);
    let seen = scene.as_ana("POST", "/site/preview", draft()).await.data();
    assert_eq!(seen["accent"], "green");
    assert_eq!(blocks(&seen["look"]), ["about", "highlights", "contact"]);
    assert!(scene.templates.all().is_empty());
    assert_eq!(scene.sites.site(scene.ana), before);

    let template = made(&scene, body("Meu modelo")).await;
    let id = template["id"].as_str().unwrap();
    let path = format!("/site/preview?template_id={id}");
    let saved = scene.as_ana("GET", &path, json!({})).await.data();
    assert_eq!(saved, seen);
    assert_eq!(scene.sites.site(scene.ana), before);
    let both = format!("{path}&ready=direct");
    let both = scene.as_ana("GET", &both, json!({})).await;
    assert_eq!(both.error().0, 422);
    for broken in [
        json!({ "accent": "green" }),
        json!({ "accent": "green", "look": { "home": [] } }),
    ] {
        let refused = scene.as_ana("POST", "/site/preview", broken).await;
        assert_eq!(refused.error().0, 422);
    }

    // A photo of who knows whom is missing, as one that left: the photo of the broker takes its place.
    let mut stranger = draft();
    stranger["look"]["opening"]["picture"] = picture(Uuid::new_v4());
    let seen = scene.as_ana("POST", "/site/preview", stranger).await.data();
    assert_eq!(whose(&seen["look"]["opening"]["picture"]), "portrait");
}
