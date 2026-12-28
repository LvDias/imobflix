use serde_json::{Value, json};
use shared_kernel::{Actor, clock};
use sqlx::PgPool;
use uuid::Uuid;

use super::super::ownership::erase_owner;
use crate::application::usecases::property::{MANAGE, READ, WRITE};
use crate::infra::http::photo::tests::Api;

const TEXT: &str =
    "Lote no Setor Bueno, perto de tudo e pronto para construir. Ana Exemplo, CRECI-GO 12345.";

async fn read(api: &Api, who: &Actor) -> (u16, Value) {
    let uri = format!("{}/ad-texts", api.property);
    api.json(who, "GET", &uri, json!({})).await
}

async fn texts(api: &Api) -> Value {
    let (status, answer) = read(api, &api.ana).await;
    assert_eq!(status, 200, "{answer}");
    answer["data"].clone()
}

async fn hash(api: &Api) -> Value {
    texts(api).await["source_hash"].clone()
}

async fn save(
    api: &Api,
    who: &Actor,
    channel: &str,
    (version, source_hash, text): (i64, &Value, &str),
) -> (u16, Value) {
    let uri = format!("{}/ad-texts/{channel}", api.property);
    let body = json!({ "version": version, "source_hash": source_hash, "text": text });
    api.json(who, "PUT", &uri, body).await
}

async fn remove(api: &Api, who: &Actor, version: i64) -> (u16, Value) {
    let uri = format!("{}/ad-texts/portal?version={version}", api.property);
    api.json(who, "DELETE", &uri, json!({})).await
}

async fn change(api: &Api, changes: Value) {
    let (_, property) = api.json(&api.ana, "GET", &api.property, json!({})).await;
    let mut body = changes;
    body["version"] = property["data"]["version"].clone();
    let (status, answer) = api.json(&api.ana, "PATCH", &api.property, body).await;
    assert_eq!(status, 200, "{answer}");
}

async fn events(pool: &PgPool) -> Vec<Value> {
    let events = "SELECT payload FROM kernel.outbox WHERE payload::text LIKE '%property_ad_text%' \
                  ORDER BY occurred_at";
    sqlx::query_scalar(events).fetch_all(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn each_channel_keeps_its_text_and_says_when_the_property_changed(pool: PgPool) {
    let api = Api::new(&pool).await;
    change(&api, json!({ "sale_price_cents": 65_000_000 })).await;
    let start = texts(&api).await;
    assert_eq!(start["texts"], json!([]));
    let source = &start["source_hash"];
    let priced = format!("Por R$ 650.000,00. {TEXT}");
    for channel in ["whatsapp", "portal"] {
        let (status, saved) = save(&api, &api.ana, channel, (0, source, &priced)).await;
        assert_eq!(status, 200, "{saved}");
    }
    let saved = json!({ "channel": "portal", "text": priced, "version": 1,
        "has_changed_property": false, "warnings": [] });
    let list = texts(&api).await;
    assert_eq!(list["texts"][0], saved);
    assert_eq!(list["texts"][1]["channel"], "whatsapp");

    // What nobody announces does not make a text old.
    change(&api, json!({ "private_notes": "Inventada" })).await;
    assert_eq!(texts(&api).await["texts"][0], saved);
    change(&api, json!({ "sale_price_cents": 70_000_000 })).await;
    let old = &texts(&api).await["texts"][0];
    assert_eq!(old["has_changed_property"], true);
    let warned = old["warnings"].to_string();
    assert!(warned.contains("“R$ 650.000,00”"), "{warned}");

    // The form that was open before the change does not say that it was checked.
    let late = save(&api, &api.ana, "portal", (1, source, TEXT)).await;
    assert_eq!(
        (late.0, &late.1["error"]["code"]),
        (409, &json!("conflict"))
    );
    let source = hash(&api).await;
    let (status, checked) = save(&api, &api.ana, "portal", (1, &source, &priced)).await;
    assert_eq!(status, 200, "{checked}");
    let checked = &checked["data"]["texts"][0];
    assert_eq!(checked["has_changed_property"], false);
    assert_eq!(checked["version"], 2);

    let events = events(&pool).await;
    assert_eq!(events.len(), 3);
    for event in events {
        assert!(!event.to_string().contains("Setor Bueno"), "{event}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_second_of_two_tabs_is_refused_and_a_lost_answer_is_not(pool: PgPool) {
    let api = Api::new(&pool).await;
    let source = hash(&api).await;
    let sent = (0, &source, TEXT);
    assert_eq!(save(&api, &api.ana, "portal", sent).await.0, 200);
    // The same again, by who did not get the answer.
    let (status, again) = save(&api, &api.ana, "portal", sent).await;
    assert_eq!(status, 200, "{again}");
    assert_eq!(again["data"]["texts"][0]["version"], 1);
    assert_eq!(events(&pool).await.len(), 1);

    let other = format!("Outro. {TEXT}");
    let (status, refused) = save(&api, &api.ana, "portal", (0, &source, &other)).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("conflict"))
    );
    assert_eq!(texts(&api).await["texts"][0]["text"], TEXT);
    // Another channel has its own version.
    assert_eq!(
        save(&api, &api.ana, "instagram", (0, &source, &other))
            .await
            .0,
        200
    );
}

#[sqlx::test(migrations = false)]
async fn a_removed_text_is_gone_and_what_an_old_tab_sends_is_refused(pool: PgPool) {
    let api = Api::new(&pool).await;
    let source = hash(&api).await;
    for (version, text) in [(0, TEXT), (1, "Outro inventado")] {
        let saved = save(&api, &api.ana, "portal", (version, &source, text)).await;
        assert_eq!(saved.0, 200, "{}", saved.1);
    }
    let (status, refused) = remove(&api, &api.ana, 1).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("conflict"))
    );
    let (account, whole) = (api.ana.workspace_id(), [READ, WRITE, MANAGE]);
    let reader = api.person(account, &[READ]);
    assert_eq!(remove(&api, &reader, 2).await.0, 403);
    let stranger = api.person(Uuid::now_v7(), &whole);
    assert_eq!(remove(&api, &stranger, 2).await.0, 404);
    assert_eq!(texts(&api).await["texts"].as_array().unwrap().len(), 1);

    // Sent again after a lost answer, it is recorded once.
    for _ in 0..2 {
        let (status, removed) = remove(&api, &api.ana, 2).await;
        assert_eq!(status, 200, "{removed}");
        assert_eq!(
            removed["data"],
            json!({ "source_hash": source, "texts": [] })
        );
    }
    let recorded = events(&pool).await;
    assert_eq!(recorded.len(), 3);
    assert!(recorded[2].to_string().contains("deleted"));
    let left: i64 =
        sqlx::query_scalar("SELECT count(*) FROM properties.ad_texts WHERE body IS NOT NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(left, 0);

    // No tab that read an earlier one may take the new one for it.
    let old = (2, &source, "Da aba antiga");
    assert_eq!(save(&api, &api.ana, "portal", old).await.0, 409);
    let (status, saved) = save(&api, &api.ana, "portal", (0, &source, TEXT)).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["data"]["texts"][0]["version"], 3);
    assert_eq!(save(&api, &api.ana, "portal", old).await.0, 409);
    assert_eq!(remove(&api, &api.ana, 2).await.0, 409);
}

#[sqlx::test(migrations = false)]
async fn a_text_is_refused_by_its_size_and_never_by_a_warning(pool: PgPool) {
    let api = Api::new(&pool).await;
    let source = hash(&api).await;
    for (channel, limit) in [("portal", 3000), ("instagram", 2200), ("whatsapp", 4096)] {
        for (text, expected) in [
            ("ã".repeat(limit), 200),
            ("ã".repeat(limit + 1), 422),
            (" \n ".into(), 422),
        ] {
            let version = i64::from(expected == 422);
            let (status, answer) = save(&api, &api.ana, channel, (version, &source, &text)).await;
            assert_eq!(status, expected, "{channel} {answer}");
            if expected == 422 {
                assert_eq!(answer["error"]["field"], "text");
            }
        }
    }
    let everything = "Só casais. Lucro. Entrega em 2028. R$ 1. Ligue 62 99999-0000.";
    let (status, saved) = save(&api, &api.ana, "portal", (1, &source, everything)).await;
    assert_eq!(status, 200, "{saved}");
    let texts = saved["data"]["texts"].as_array().unwrap();
    let portal = texts
        .iter()
        .find(|text| text["channel"] == "portal")
        .unwrap();
    assert_eq!(portal["warnings"].as_array().unwrap().len(), 6, "{portal}");
    assert_eq!(
        save(&api, &api.ana, "site", (0, &source, TEXT)).await.0,
        404
    );
}

#[sqlx::test(migrations = false)]
async fn another_account_finds_nothing_and_who_only_reads_does_not_write(pool: PgPool) {
    let api = Api::new(&pool).await;
    let source = hash(&api).await;
    let sent = (0, &source, TEXT);
    assert_eq!(save(&api, &api.ana, "portal", sent).await.0, 200);
    let stranger = api.person(Uuid::now_v7(), &[READ, WRITE, MANAGE]);
    assert_eq!(read(&api, &stranger).await.0, 404);
    assert_eq!(save(&api, &stranger, "portal", sent).await.0, 404);
    let account = api.ana.workspace_id();
    let reader = api.person(account, &[READ]);
    assert_eq!(read(&api, &reader).await.0, 200);
    assert_eq!(save(&api, &reader, "whatsapp", sent).await.0, 403);
    let nobody = api.person(account, &[WRITE]);
    assert_eq!(read(&api, &nobody).await.0, 403);
    assert_eq!(texts(&api).await["texts"].as_array().unwrap().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_removed_property_keeps_them_and_an_erased_one_does_not(pool: PgPool) {
    let api = Api::new(&pool).await;
    let source = hash(&api).await;
    assert_eq!(
        save(&api, &api.ana, "portal", (0, &source, TEXT)).await.0,
        200
    );
    let removed = format!("{}?version=1", api.property);
    assert_eq!(
        api.json(&api.ana, "DELETE", &removed, json!({})).await.0,
        204
    );
    assert_eq!(read(&api, &api.ana).await.0, 404);
    assert_eq!(
        save(&api, &api.ana, "portal", (1, &source, TEXT)).await.0,
        404
    );
    let back = format!("{}/restoration", api.property);
    assert_eq!(api.json(&api.ana, "POST", &back, json!({})).await.0, 200);
    assert_eq!(texts(&api).await["texts"][0]["text"], TEXT);

    let (rui, lia) = (Uuid::now_v7(), Uuid::now_v7());
    let account = api.ana.workspace_id();
    for owner in [rui, lia] {
        sqlx::query(
            "INSERT INTO properties.owners (workspace_id, property_id, contact_id, linked_by_member_id, linked_at) \
             SELECT workspace_id, id, $2, registered_by_member_id, now() FROM properties.properties WHERE workspace_id = $1",
        )
        .bind(account)
        .bind(owner)
        .execute(&pool)
        .await
        .unwrap();
    }
    // The other owner is still there, and then nobody is.
    for (owner, left) in [(rui, 1), (lia, 0)] {
        let mut tx = pool.begin().await.unwrap();
        erase_owner(&mut tx, account, owner, clock::now())
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(texts(&api).await["texts"].as_array().unwrap().len(), left);
    }
    let source = hash(&api).await;
    let (status, refused) = save(&api, &api.ana, "portal", (0, &source, TEXT)).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );
}
