use std::collections::BTreeSet;

use axum::Extension;
use axum::body::{Body, to_bytes};
use serde_json::Value;
use shared_kernel::{Channel, Storage, clock};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::{NoContext, Timestamp};

use super::*;
use crate::application::usecases::document::clean_up::CleanUpDocumentsUseCase;
use crate::application::usecases::property::{MANAGE, READ};
use crate::enterprise::entities::Document;
use crate::infra::http::photo::tests::Api;

const DOCUMENTS: &str = "customer:document";
const PDF: &[u8] = b"%PDF-1.7 inventado";

async fn send(
    api: &Api,
    who: &Actor,
    (kind, name): (&str, Option<&str>),
    bytes: &[u8],
) -> (u16, Value) {
    let uri = format!("{}/documents?kind={kind}", api.property);
    let mut request = Request::builder().method("POST").uri(uri);
    if let Some(name) = name {
        request = request.header("x-file-name", name);
    }
    let request = request.body(Body::from(bytes.to_vec())).unwrap();
    let router = api.router.clone().layer(Extension(who.clone()));
    let response = router.oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

async fn sent(api: &Api, who: &Actor) -> String {
    let named = ("registry_record", Some("matr%C3%ADcula%20inventada.pdf"));
    let (status, sent) = send(api, who, named, PDF).await;
    assert_eq!(status, 201, "{sent}");
    sent["data"]["id"].as_str().unwrap().into()
}

async fn list(api: &Api, who: &Actor) -> (u16, Value) {
    let uri = format!("{}/documents", api.property);
    api.call(who, "GET", &uri, vec![]).await
}

async fn files(api: &Api) -> BTreeSet<String> {
    let listed = api.storage.list(api.ana.workspace_id(), Document::FOLDER);
    listed.await.unwrap().into_iter().collect()
}

fn owner(api: &Api) -> Actor {
    api.person(api.ana.workspace_id(), &[READ, WRITE, MANAGE, DOCUMENTS])
}

async fn audits(api: &Api) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT payload FROM kernel.outbox WHERE payload->>'entity' = 'property_document' \
         ORDER BY id",
    )
    .fetch_all(&api.pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_file_is_sent_listed_opened_and_erased_with_each_step_in_the_audit(pool: PgPool) {
    let api = Api::new(&pool).await;
    let owner = owner(&api);
    let id = sent(&api, &owner).await;
    let (_, listed) = list(&api, &owner).await;
    let shown = &listed["data"][0];
    assert_eq!(shown["id"], *id);
    assert_eq!(shown["file_name"], "matrícula inventada.pdf");
    assert_eq!(
        (&shown["kind"], &shown["content_type"]),
        (&"registry_record".into(), &"application/pdf".into())
    );
    assert_eq!(shown["size_bytes"], PDF.len());
    assert_eq!(files(&api).await.len(), 1);

    let uri = format!("{}/documents/{id}", api.property);
    let (status, opened) = api
        .call(&owner, "POST", &format!("{uri}/reveals"), vec![])
        .await;
    assert_eq!(status, 200);
    assert!(
        opened["data"]["url"]
            .as_str()
            .unwrap()
            .ends_with("expires_in=120")
    );
    let preview = format!("{uri}/previews");
    assert_eq!(api.call(&owner, "POST", &preview, vec![]).await.0, 200);
    assert_eq!(api.call(&owner, "DELETE", &uri, vec![]).await.0, 204);
    assert_eq!(api.call(&owner, "DELETE", &uri, vec![]).await.0, 404);
    assert_eq!(api.call(&owner, "POST", &preview, vec![]).await.0, 404);
    assert!(files(&api).await.is_empty());

    let audits = audits(&api).await;
    let actions: Vec<_> = audits.iter().map(|audit| &audit["action"]).collect();
    assert_eq!(actions, ["created", "revealed", "previewed", "deleted"]);
    assert!(audits.iter().all(|audit| audit["entity_id"] == *id));
    assert!(!format!("{audits:?}").contains("inventada"));
}

#[sqlx::test(migrations = false)]
async fn seeing_needs_the_documents_and_changing_needs_the_property_too(pool: PgPool) {
    let api = Api::new(&pool).await;
    let account = api.ana.workspace_id();
    let id = sent(&api, &owner(&api)).await;
    let one = format!("{}/documents/{id}", api.property);
    let open = format!("{one}/reveals");
    let preview = format!("{one}/previews");
    let of = |permissions| api.person(account, permissions);
    let whole = [READ, WRITE, MANAGE, DOCUMENTS];
    let chat = {
        let web = of(&whole);
        let permissions = whole.map(String::from).to_vec();
        Actor::new(web.user_id(), account, permissions, Channel::Mcp)
    };
    let stranger = api.person(Uuid::now_v7(), &whole);
    for (who, sees, changes) in [
        (of(&[READ, DOCUMENTS]), 200, 403),
        (of(&[READ, WRITE, MANAGE]), 403, 403),
        (of(&[WRITE, DOCUMENTS]), 403, 403),
        (of(&[]), 403, 403),
        (chat, 403, 403),
        (stranger, 404, 404),
    ] {
        let named = ("other", Some("a.pdf"));
        assert_eq!(list(&api, &who).await.0, sees);
        assert_eq!(api.call(&who, "POST", &open, vec![]).await.0, sees);
        assert_eq!(api.call(&who, "POST", &preview, vec![]).await.0, sees);
        assert_eq!(send(&api, &who, named, PDF).await.0, changes);
        assert_eq!(api.call(&who, "DELETE", &one, vec![]).await.0, changes);
    }
    assert_eq!(files(&api).await.len(), 1);
    let owner = owner(&api);
    let another = api.new_property(&owner).await;
    let crossed = format!("{another}/documents/{id}");
    assert_eq!(api.call(&owner, "DELETE", &crossed, vec![]).await.0, 404);
}

#[sqlx::test(migrations = false)]
async fn a_refused_file_leaves_nothing_behind(pool: PgPool) {
    let api = Api::new(&pool).await;
    let owner = owner(&api);
    for (named, bytes, field) in [
        (("other", Some("a.pdf")), b"<html>".as_slice(), "file"),
        (("other", None), PDF, "file_name"),
        (("other", Some("%20")), PDF, "file_name"),
    ] {
        let (status, refused) = send(&api, &owner, named, bytes).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &field.into()));
    }
    let unknown = send(&api, &owner, ("photo", Some("a.pdf")), PDF).await;
    assert_eq!(unknown.0, 422);
    let mut large = PDF.to_vec();
    large.resize(MAX_FILE_BYTES + 1, 0);
    let (status, refused) = send(&api, &owner, ("other", Some("a.pdf")), &large).await;
    let message = &refused["error"]["message"];
    assert_eq!(
        (status, message),
        (
            422,
            &"O arquivo passa de 20 MB. Envie uma versão menor.".into()
        )
    );

    api.set_removed(true).await;
    let removed = send(&api, &owner, ("other", Some("a.pdf")), PDF).await;
    assert_eq!(removed.0, 409);
    assert_eq!(list(&api, &owner).await.0, 404);
    api.set_removed(false).await;
    assert!(files(&api).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn at_most_fifty_files_also_when_two_arrive_together(pool: PgPool) {
    let api = Api::new(&pool).await;
    let owner = owner(&api);
    sent(&api, &owner).await;
    api.run(
        "INSERT INTO properties.documents SELECT gen_random_uuid(), workspace_id, property_id, kind, \
         file_name, storage_key || n, content_type, size_bytes, sent_by_member_id, created_at \
         FROM properties.documents, generate_series(1, 48) n",
    )
    .await;
    let named = ("other", Some("a.pdf"));
    let (one, other) = tokio::join!(
        send(&api, &owner, named, PDF),
        send(&api, &owner, named, PDF)
    );
    let mut answers = [one.0, other.0];
    answers.sort_unstable();
    assert_eq!(answers, [201, 422]);
    assert_eq!(files(&api).await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn the_cleanup_erases_only_old_files_that_nothing_points_to(pool: PgPool) {
    let api = Api::new(&pool).await;
    sent(&api, &owner(&api)).await;
    let in_use = files(&api).await;
    let account = api.ana.workspace_id();
    let key = |hours: i64| {
        let seconds = (clock::now() - time::Duration::hours(hours)).unix_timestamp();
        let id = Uuid::new_v7(Timestamp::from_unix(NoContext, seconds.unsigned_abs(), 0));
        format!("{}/{id}.pdf", Document::FOLDER)
    };
    let (old, recent) = (key(2), key(0));
    for key in [&old, &recent] {
        let stored = api
            .storage
            .put(account, key, PDF.to_vec(), "application/pdf");
        stored.await.unwrap();
    }
    api.run("UPDATE properties.documents SET created_at = now() - interval '1 day'")
        .await;
    let documents = PostgresDocumentRepository::new(pool.clone());
    let clean_up = CleanUpDocumentsUseCase::new(Arc::new(documents), api.storage.clone());
    clean_up.handle().await.unwrap();

    let mut left = in_use;
    left.insert(recent);
    assert_eq!(files(&api).await, left);
}
