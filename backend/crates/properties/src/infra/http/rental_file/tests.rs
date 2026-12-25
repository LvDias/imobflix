use std::collections::BTreeSet;

use axum::Extension;
use axum::body::{Body, to_bytes};
use serde_json::{Value, json};
use shared_kernel::{Channel, Storage, clock};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::{NoContext, Timestamp};

use super::*;
use crate::application::usecases::document::clean_up::CleanUpDocumentsUseCase;
use crate::application::usecases::property::{MANAGE, READ};
use crate::enterprise::entities::RentalFile;
use crate::infra::database::PostgresDocumentRepository;
use crate::infra::http::rental::tests::{ASSISTANT, Scene, WHOLE, in_days};

const PDF: &[u8] = b"%PDF-1.7 inventado";

async fn send(
    scene: &Scene,
    who: &Actor,
    files: &str,
    (kind, name): (&str, Option<&str>),
    bytes: &[u8],
) -> (u16, Value) {
    let uri = format!("{files}?kind={kind}");
    let mut request = Request::builder().method("POST").uri(uri);
    if let Some(name) = name {
        request = request.header("x-file-name", name);
    }
    let request = request.body(Body::from(bytes.to_vec())).unwrap();
    let router = scene.api.router.clone().layer(Extension(who.clone()));
    let response = router.oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

async fn sent(scene: &Scene, files: &str, kind: &str) -> String {
    let named = (kind, Some("contrato%20da%20Lia.pdf"));
    let (status, sent) = send(scene, &scene.owner, files, named, PDF).await;
    assert_eq!(status, 201, "{sent}");
    sent["data"]["id"].as_str().unwrap().into()
}

/// The address of one rental and the one of its files.
async fn rented(scene: &Scene) -> (String, String) {
    let saved = scene.registered(json!({})).await;
    let one = format!("{}/rentals/{}", scene.flat, saved["id"].as_str().unwrap());
    let files = format!("{one}/files");
    (one, files)
}

async fn stored(scene: &Scene) -> BTreeSet<String> {
    let account = scene.owner.workspace_id();
    let listed = scene.api.storage.list(account, RentalFile::FOLDER);
    listed.await.unwrap().into_iter().collect()
}

#[sqlx::test(migrations = false)]
async fn files_are_sent_listed_opened_and_erased_also_after_the_end(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (one, files) = rented(&scene).await;
    let contract = sent(&scene, &files, "contract").await;
    let ending = json!({ "version": 1, "ended_on": in_days(-1) });
    let ended = scene.call("POST", &format!("{one}/ending"), ending).await;
    assert_eq!(ended.0, 200, "{}", ended.1);
    let inspection = sent(&scene, &files, "inspection").await;

    let listed = scene.read(&scene.owner, &files).await;
    let ids = listed["data"].as_array().unwrap().iter();
    let ids: Vec<_> = ids.map(|file| file["id"].as_str().unwrap()).collect();
    assert_eq!(ids, [&inspection, &contract]);
    let shown = &listed["data"][1];
    assert_eq!(
        (&shown["kind"], &shown["file_name"], &shown["content_type"]),
        (
            &json!("contract"),
            &json!("contrato da Lia.pdf"),
            &json!("application/pdf")
        )
    );
    assert_eq!(shown["size_bytes"], PDF.len());
    assert_eq!(shown["sent_by"]["name"], "Pessoa Inventada");
    assert_eq!(
        (&listed["can_send"], &listed["can_remove"]),
        (&json!(true), &json!(true))
    );

    let file = format!("{files}/{contract}");
    let (status, opened) = scene
        .call("POST", &format!("{file}/reveals"), Value::Null)
        .await;
    assert_eq!(status, 200, "{opened}");
    let url = opened["data"]["url"].as_str().unwrap();
    assert!(url.ends_with("expires_in=120"));
    assert_eq!(scene.call("DELETE", &file, Value::Null).await.0, 204);
    assert_eq!(scene.call("DELETE", &file, Value::Null).await.0, 404);
    assert_eq!(stored(&scene).await.len(), 1);

    let audits: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM kernel.outbox WHERE payload->>'entity' = 'property_rental_file' \
         AND payload->>'entity_id' = $1 ORDER BY id",
    )
    .bind(&contract)
    .fetch_all(&pool)
    .await
    .unwrap();
    let actions: Vec<_> = audits.iter().map(|audit| &audit["action"]).collect();
    assert_eq!(actions, ["created", "revealed", "deleted"]);
    assert!(!format!("{audits:?}").contains("Lia"));
}

#[sqlx::test(migrations = false)]
async fn seeing_needs_the_documents_and_changing_needs_the_property_too(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, files) = rented(&scene).await;
    let file = format!("{files}/{}", sent(&scene, &files, "contract").await);
    let open = format!("{file}/reveals");
    let account = scene.owner.workspace_id();
    let of = |permissions: &[&str]| scene.api.person(account, permissions);
    let chat = {
        let permissions = WHOLE.map(String::from).to_vec();
        Actor::new(of(&WHOLE).user_id(), account, permissions, Channel::Mcp)
    };
    let stranger = scene.api.person(Uuid::now_v7(), &WHOLE);
    for (who, sees, changes) in [
        (of(&[READ, "customer:document"]), 200, 403),
        (of(&ASSISTANT), 403, 403),
        (of(&[READ, WRITE, MANAGE]), 403, 403),
        (of(&[]), 403, 403),
        (chat, 403, 403),
        (stranger, 404, 404),
    ] {
        let named = ("contract", Some("a.pdf"));
        let (status, listed) = scene.api.call(&who, "GET", &files, vec![]).await;
        assert_eq!(status, sees);
        if sees == 200 {
            assert_eq!(listed["can_send"], false);
            assert_eq!(listed["can_remove"], false);
        }
        assert_eq!(scene.api.call(&who, "POST", &open, vec![]).await.0, sees);
        assert_eq!(send(&scene, &who, &files, named, PDF).await.0, changes);
        assert_eq!(
            scene.api.call(&who, "DELETE", &file, vec![]).await.0,
            changes
        );
    }
    assert_eq!(stored(&scene).await.len(), 1);

    // The file of a rental is not reached by another rental, nor by another property.
    let id = file.rsplit('/').next().unwrap();
    let another = scene.api.new_property(&scene.owner).await;
    let rental = files.split('/').nth(4).unwrap();
    for crossed in [
        format!("{}/rentals/{}/files/{id}", scene.flat, Uuid::now_v7()),
        format!("{another}/rentals/{rental}/files/{id}"),
    ] {
        assert_eq!(scene.call("DELETE", &crossed, Value::Null).await.0, 404);
        let open = format!("{crossed}/reveals");
        assert_eq!(scene.call("POST", &open, Value::Null).await.0, 404);
    }
    let crossed = format!("{another}/rentals/{rental}/files");
    let named = ("contract", Some("a.pdf"));
    let refused = send(&scene, &scene.owner, &crossed, named, PDF).await;
    assert_eq!(refused.0, 404);
    assert_eq!(stored(&scene).await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_refused_file_leaves_nothing_behind(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, files) = rented(&scene).await;
    let who = &scene.owner;
    for (named, bytes, field) in [
        (("contract", Some("a.pdf")), b"<html>".as_slice(), "file"),
        (("contract", None), PDF, "file_name"),
        (("contract", Some("%20")), PDF, "file_name"),
    ] {
        let (status, refused) = send(&scene, who, &files, named, bytes).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &json!(field)));
    }
    let named = ("contract", Some("a.pdf"));
    let unknown = send(&scene, who, &files, ("other", Some("a.pdf")), PDF).await;
    assert_eq!(unknown.0, 422);
    let mut large = PDF.to_vec();
    large.resize(MAX_FILE_BYTES + 1, 0);
    let (status, refused) = send(&scene, who, &files, named, &large).await;
    assert_eq!((status, &refused["error"]["field"]), (422, &json!("file")));

    scene
        .api
        .run("UPDATE properties.rentals SET anonymized_parties = 1")
        .await;
    let (status, refused) = send(&scene, who, &files, named, PDF).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );
    let listed = scene.read(who, &files).await;
    assert_eq!(
        (&listed["can_send"], &listed["can_remove"]),
        (&json!(false), &json!(true))
    );
    assert!(stored(&scene).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn at_most_fifty_files_also_when_two_arrive_together(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, files) = rented(&scene).await;
    sent(&scene, &files, "contract").await;
    scene
        .api
        .run(
            "INSERT INTO properties.rental_files SELECT gen_random_uuid(), workspace_id, rental_id, \
             kind, file_name, storage_key || n, content_type, size_bytes, sent_by_member_id, \
             created_at FROM properties.rental_files, generate_series(1, 48) n",
        )
        .await;
    let named = ("inspection", Some("a.pdf"));
    let (one, other) = tokio::join!(
        send(&scene, &scene.owner, &files, named, PDF),
        send(&scene, &scene.owner, &files, named, PDF)
    );
    let mut answers = [one.0, other.0];
    answers.sort_unstable();
    assert_eq!(answers, [201, 422]);
    assert_eq!(stored(&scene).await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn the_cleanup_erases_only_old_files_that_no_rental_points_to(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (_, files) = rented(&scene).await;
    let account = scene.owner.workspace_id();
    let key = |hours: i64| {
        let seconds = (clock::now() - time::Duration::hours(hours)).unix_timestamp();
        let id = Uuid::new_v7(Timestamp::from_unix(NoContext, seconds.unsigned_abs(), 0));
        format!("{}/{id}.pdf", RentalFile::FOLDER)
    };
    let (in_use, old, recent) = (key(3), key(2), key(0));
    for key in [&in_use, &old, &recent] {
        let put = scene
            .api
            .storage
            .put(account, key, PDF.to_vec(), "application/pdf");
        put.await.unwrap();
    }
    let sent = sent(&scene, &files, "contract").await;
    let new = stored(&scene).await;
    let new = new.iter().find(|key| key.contains(&sent)).unwrap();
    sqlx::query("UPDATE properties.rental_files SET storage_key = $1")
        .bind(&in_use)
        .execute(&pool)
        .await
        .unwrap();
    let documents = PostgresDocumentRepository::new(pool.clone());
    let clean_up = CleanUpDocumentsUseCase::new(Arc::new(documents), scene.api.storage.clone());
    clean_up.handle().await.unwrap();
    let left = BTreeSet::from([in_use, recent, new.clone()]);
    assert_eq!(stored(&scene).await, left);
}

/// How many rows there are of rentals and of everything that is of a rental.
async fn rows(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM properties.rentals) \
         + (SELECT count(*) FROM properties.rental_parties) \
         + (SELECT count(*) FROM properties.rental_adjustments) \
         + (SELECT count(*) FROM properties.rental_events) \
         + (SELECT count(*) FROM properties.rental_files)",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_rental_registered_by_mistake_leaves_nothing_but_the_audit(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (one, files) = rented(&scene).await;
    sent(&scene, &files, "contract").await;
    let adjustment = json!({ "version": 1, "agreed_rent_cents": 300_000,
        "starts_on": in_days(-5), "from_rent_cents": 250_000, "confirms_early_adjustment": true });
    let uri = format!("{one}/adjustments");
    let adjusted = scene.call("POST", &uri, adjustment).await;
    assert_eq!(adjusted.0, 200, "{}", adjusted.1);
    let listed = format!("{}/rentals", scene.flat);
    let can_remove = async |who: &Actor| {
        let listed = scene.read(who, &listed).await;
        listed["data"][0]["can_remove"].as_bool().unwrap()
    };

    let account = scene.owner.workspace_id();
    let writer = scene
        .api
        .person(account, &[READ, WRITE, "customer:document"]);
    let stranger = scene.api.person(Uuid::now_v7(), &WHOLE);
    assert!(can_remove(&scene.owner).await && !can_remove(&writer).await);
    for (who, version, status) in [
        (&writer, 2, 403),
        (&stranger, 2, 404),
        (&scene.owner, 1, 409),
    ] {
        let uri = format!("{one}?version={version}");
        let refused = scene.api.call(who, "DELETE", &uri, vec![]).await;
        assert_eq!(refused.0, status, "{}", refused.1);
    }
    assert_eq!(stored(&scene).await.len(), 1);

    let uri = format!("{one}?version=2");
    assert_eq!(scene.call("DELETE", &uri, Value::Null).await.0, 204);
    assert_eq!(scene.call("DELETE", &uri, Value::Null).await.0, 404);
    assert_eq!(rows(&pool).await, 0);
    assert!(stored(&scene).await.is_empty());
    let property = scene.read(&scene.owner, &scene.flat).await;
    assert_eq!(property["data"]["status"], "off_market");
    let audit: Value = sqlx::query_scalar(
        "SELECT payload FROM kernel.outbox WHERE payload->>'entity' = 'property_rental' \
         AND payload->>'action' = 'deleted'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let changes = &audit["changes"];
    assert_eq!(changes["removed_tenant_ids"].as_array().unwrap().len(), 1);
    assert_eq!(changes["removed_landlord_ids"].as_array().unwrap().len(), 1);
    assert!(!audit.to_string().contains("Inventado"), "{audit}");

    // The right one is registered in its place. The one that ended does not move the property.
    let (first, _) = rented(&scene).await;
    let ending = json!({ "version": 1, "ended_on": in_days(-1) });
    let ended = scene.call("POST", &format!("{first}/ending"), ending).await;
    assert_eq!(ended.0, 200, "{}", ended.1);
    let (second, _) = rented(&scene).await;
    let uri = format!("{first}?version=2");
    assert_eq!(scene.call("DELETE", &uri, Value::Null).await.0, 204);
    let property = scene.read(&scene.owner, &scene.flat).await;
    assert_eq!(property["data"]["status"], "rented");
    let left = scene.read(&scene.owner, &listed).await;
    assert_eq!(left["data"].as_array().unwrap().len(), 1);
    assert!(second.ends_with(left["data"][0]["id"].as_str().unwrap()));
}

#[sqlx::test(migrations = false)]
async fn a_file_sent_while_the_rental_is_removed_leaves_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (one, files) = rented(&scene).await;
    let named = ("contract", Some("a.pdf"));
    let uri = format!("{one}?version=1");
    let (sent, removed) = tokio::join!(
        send(&scene, &scene.owner, &files, named, PDF),
        scene.call("DELETE", &uri, Value::Null)
    );
    assert!(matches!(sent.0, 201 | 404), "{}", sent.1);
    assert_eq!(removed.0, 204, "{}", removed.1);
    assert_eq!(rows(&pool).await, 0);
    assert!(stored(&scene).await.is_empty());
}
