use std::collections::BTreeSet;
use std::time::Duration;

use axum::Extension;
use axum::body::{Body, to_bytes};
use serde_json::{Value, json};
use shared_kernel::{Storage, clock};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::{NoContext, Timestamp};

use super::*;
use crate::application::usecases::document::clean_up::CleanUpDocumentsUseCase;
use crate::application::usecases::property::{MANAGE, READ};
use crate::enterprise::entities::DevelopmentFile;
use crate::infra::database::PostgresDocumentRepository;
use crate::infra::http::photo::tests::Api;

const PDF: &[u8] = b"%PDF-1.7 inventado";

async fn new_development(api: &Api, who: &Actor) -> String {
    let body = json!({ "action_id": Uuid::now_v7(), "name": Uuid::now_v7().to_string(),
        "developer_name": "Construtora Exemplo", "category": "apartment",
        "state": "GO", "city": "Goiânia", "district": "Setor Bueno" });
    let (status, created) = api.json(who, "POST", "/developments", body).await;
    assert_eq!(status, 201, "{created}");
    format!("/developments/{}", created["data"]["id"].as_str().unwrap())
}

async fn send(
    api: &Api,
    who: &Actor,
    at: &str,
    (kind, name): (&str, Option<&str>),
    bytes: &[u8],
) -> (u16, Value) {
    let uri = format!("{at}/files?kind={kind}");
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

async fn sent(api: &Api, at: &str) -> String {
    let named = ("price_list", Some("tabela%20inventada.pdf"));
    let (status, sent) = send(api, &api.ana, at, named, PDF).await;
    assert_eq!(status, 201, "{sent}");
    sent["data"]["id"].as_str().unwrap().into()
}

async fn list(api: &Api, who: &Actor, at: &str) -> (u16, Value) {
    api.call(who, "GET", &format!("{at}/files"), vec![]).await
}

async fn stored(api: &Api) -> BTreeSet<String> {
    let folder = DevelopmentFile::FOLDER;
    let listed = api.storage.list(api.ana.workspace_id(), folder);
    listed.await.unwrap().into_iter().collect()
}

#[sqlx::test(migrations = false)]
async fn a_file_is_sent_listed_opened_and_erased_with_each_step_in_the_audit(pool: PgPool) {
    let api = Api::new(&pool).await;
    let at = new_development(&api, &api.ana).await;
    let id = sent(&api, &at).await;
    let (_, listed) = list(&api, &api.ana, &at).await;
    let shown = &listed["data"][0];
    assert_eq!(
        (&shown["id"], &shown["kind"], &shown["file_name"]),
        (
            &json!(id),
            &json!("price_list"),
            &json!("tabela inventada.pdf")
        )
    );
    assert_eq!(shown["content_type"], "application/pdf");
    assert_eq!(shown["size_bytes"], PDF.len());
    assert_eq!(stored(&api).await.len(), 1);

    let one = format!("{at}/files/{id}");
    let (open, preview) = (format!("{one}/reveals"), format!("{one}/previews"));
    let (status, opened) = api.call(&api.ana, "POST", &open, vec![]).await;
    assert_eq!(status, 200);
    let url = opened["data"]["url"].as_str().unwrap();
    assert!(url.ends_with("expires_in=120"));
    for (method, uri, expected) in [
        ("POST", &preview, 200),
        ("DELETE", &one, 204),
        ("DELETE", &one, 404),
        ("POST", &open, 404),
        ("POST", &preview, 404),
    ] {
        assert_eq!(api.call(&api.ana, method, uri, vec![]).await.0, expected);
    }
    assert!(stored(&api).await.is_empty());

    let audits: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM kernel.outbox WHERE payload->>'entity' = 'development_file' \
         ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let actions: Vec<_> = audits.iter().map(|audit| &audit["action"]).collect();
    assert_eq!(actions, ["created", "revealed", "previewed", "deleted"]);
    assert!(audits.iter().all(|audit| audit["entity_id"] == *id));
    assert!(!format!("{audits:?}").contains("inventada"));
}

#[sqlx::test(migrations = false)]
async fn who_reads_opens_who_writes_changes_and_another_account_finds_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let at = new_development(&api, &api.ana).await;
    let one = format!("{at}/files/{}", sent(&api, &at).await);
    let (open, preview) = (format!("{one}/reveals"), format!("{one}/previews"));
    let account = api.ana.workspace_id();
    let stranger = api.person(Uuid::now_v7(), &[READ, WRITE, MANAGE]);
    for (who, sees, changes) in [
        (api.person(account, &[READ]), 200, 403),
        (api.person(account, &["customer:document"]), 403, 403),
        (stranger, 404, 404),
    ] {
        let named = ("other", Some("a.pdf"));
        assert_eq!(list(&api, &who, &at).await.0, sees);
        assert_eq!(api.call(&who, "POST", &open, vec![]).await.0, sees);
        assert_eq!(api.call(&who, "POST", &preview, vec![]).await.0, sees);
        assert_eq!(send(&api, &who, &at, named, PDF).await.0, changes);
        assert_eq!(api.call(&who, "DELETE", &one, vec![]).await.0, changes);
    }
    assert_eq!(stored(&api).await.len(), 1);

    let another = new_development(&api, &api.ana).await;
    let crossed = one.replace(&at, &another);
    for (method, uri) in [
        ("DELETE", crossed.clone()),
        ("POST", format!("{crossed}/reveals")),
        ("POST", format!("{crossed}/previews")),
    ] {
        assert_eq!(api.call(&api.ana, method, &uri, vec![]).await.0, 404);
    }
    // A colleague who changes the development also takes out what another one sent.
    let colleague = api.person(account, &[READ, WRITE]);
    assert_eq!(api.call(&colleague, "DELETE", &one, vec![]).await.0, 204);
}

#[sqlx::test(migrations = false)]
async fn a_refused_file_leaves_nothing_and_the_files_leave_and_return_with_the_development(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let at = new_development(&api, &api.ana).await;
    for (named, bytes, field) in [
        (("other", Some("a.pdf")), b"<html>".as_slice(), "file"),
        (("other", None), PDF, "file_name"),
    ] {
        let (status, refused) = send(&api, &api.ana, &at, named, bytes).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &json!(field)));
    }
    let named = ("registry_record", Some("a.pdf"));
    assert_eq!(send(&api, &api.ana, &at, named, PDF).await.0, 422);
    let mut large = PDF.to_vec();
    large.resize(MAX_FILE_BYTES + 1, 0);
    let named = ("other", Some("a.pdf"));
    assert_eq!(send(&api, &api.ana, &at, named, &large).await.0, 422);
    assert!(stored(&api).await.is_empty());

    let id = sent(&api, &at).await;
    let removal = format!("{at}?version=1");
    assert_eq!(api.call(&api.ana, "DELETE", &removal, vec![]).await.0, 204);
    let (status, refused) = send(&api, &api.ana, &at, named, PDF).await;
    assert_eq!(
        (status, &refused["error"]["message"]),
        (
            409,
            &json!("Este empreendimento foi removido e não recebe mais arquivos.")
        )
    );
    let one = format!("{at}/files/{id}");
    let open = format!("{one}/reveals");
    assert_eq!(list(&api, &api.ana, &at).await.0, 404);
    assert_eq!(api.call(&api.ana, "POST", &open, vec![]).await.0, 404);
    assert_eq!(api.call(&api.ana, "DELETE", &one, vec![]).await.0, 404);
    assert_eq!(stored(&api).await.len(), 1);

    let back = format!("{at}/restoration");
    assert_eq!(api.call(&api.ana, "POST", &back, vec![]).await.0, 200);
    assert_eq!(list(&api, &api.ana, &at).await.1["data"][0]["id"], *id);
}

#[sqlx::test(migrations = false)]
async fn at_most_fifty_files_also_when_two_arrive_together(pool: PgPool) {
    let api = Api::new(&pool).await;
    let at = new_development(&api, &api.ana).await;
    sent(&api, &at).await;
    api.run(
        "INSERT INTO properties.development_files SELECT gen_random_uuid(), workspace_id, development_id, \
         kind, file_name, storage_key || n, content_type, size_bytes, sent_by_member_id, created_at \
         FROM properties.development_files, generate_series(1, 48) n",
    )
    .await;
    let named = ("other", Some("a.pdf"));
    let (one, other) = tokio::join!(
        send(&api, &api.ana, &at, named, PDF),
        send(&api, &api.ana, &at, named, PDF)
    );
    let mut answers = [one.0, other.0];
    answers.sort_unstable();
    assert_eq!(answers, [201, 422]);
    assert_eq!(stored(&api).await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn the_cleanup_reaches_an_account_with_a_development_and_no_property(pool: PgPool) {
    let api = Api::new(&pool).await;
    // Another account, because the one of `Api` starts with a property.
    let bia = api.person(Uuid::now_v7(), &[READ, WRITE]);
    let at = new_development(&api, &bia).await;
    let named = ("book", Some("book.pdf"));
    assert_eq!(send(&api, &bia, &at, named, PDF).await.0, 201);
    let folder = DevelopmentFile::FOLDER;
    let account = bia.workspace_id();
    let mut left = api.storage.list(account, folder).await.unwrap();
    let key = |hours: i64| {
        let seconds = (clock::now() - time::Duration::hours(hours)).unix_timestamp();
        let id = Uuid::new_v7(Timestamp::from_unix(NoContext, seconds.unsigned_abs(), 0));
        format!("{folder}/{id}.pdf")
    };
    let (old, recent) = (key(2), key(0));
    for key in [&old, &recent] {
        let put = api
            .storage
            .put(account, key, PDF.to_vec(), "application/pdf");
        put.await.unwrap();
    }
    // One of two hours ago that a row points to, also of a removed development.
    let used = key(2);
    let put = api
        .storage
        .put(account, &used, PDF.to_vec(), "application/pdf");
    put.await.unwrap();
    let row = sqlx::query(
        "INSERT INTO properties.development_files SELECT gen_random_uuid(), workspace_id, development_id, \
         kind, file_name, $1, content_type, size_bytes, sent_by_member_id, created_at \
         FROM properties.development_files",
    );
    row.bind(&used).execute(&pool).await.unwrap();
    let removal =
        "UPDATE properties.developments SET deleted_at = now(), removed_by_member_id = id";
    api.run(removal).await;

    let documents = PostgresDocumentRepository::new(pool.clone());
    let clean_up = CleanUpDocumentsUseCase::new(Arc::new(documents), api.storage.clone());
    clean_up.handle().await.unwrap();
    left.extend([recent, used]);
    left.sort();
    let mut found = api.storage.list(account, folder).await.unwrap();
    found.sort();
    assert_eq!(found, left);
}

enum Fault {
    /// Keeps the file and gives no answer.
    LostAnswer,
    /// Erases nothing.
    KeepsAll,
    /// The development is removed when the file is stored and not recorded yet.
    RemovedMeanwhile(PgPool),
}

struct Faulty(Arc<dyn Storage>, Fault);

fn broken() -> UseCaseError {
    UseCaseError::ExternalService("the storage stopped half way".into())
}

#[async_trait::async_trait]
impl Storage for Faulty {
    async fn put(
        &self,
        workspace_id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError> {
        self.0.put(workspace_id, key, bytes, content_type).await?;
        match &self.1 {
            Fault::LostAnswer => Err(broken()),
            Fault::KeepsAll => Ok(()),
            Fault::RemovedMeanwhile(pool) => {
                sqlx::query(REMOVE_ALL).execute(pool).await?;
                Ok(())
            }
        }
    }
    async fn read(&self, workspace_id: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        self.0.read(workspace_id, key).await
    }
    async fn presigned_get(
        &self,
        workspace_id: Uuid,
        key: &str,
        expires_in: Duration,
    ) -> Result<String, UseCaseError> {
        self.0.presigned_get(workspace_id, key, expires_in).await
    }
    async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError> {
        match self.1 {
            Fault::KeepsAll => Err(broken()),
            _ => self.0.delete(workspace_id, key).await,
        }
    }
    async fn list(&self, workspace_id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        self.0.list(workspace_id, folder).await
    }
}

const REMOVE_ALL: &str =
    "UPDATE properties.developments SET deleted_at = now(), removed_by_member_id = id";

fn break_storage(api: &mut Api, fault: Fault) {
    let context = PropertiesContext {
        storage: Arc::new(Faulty(api.storage.clone(), fault)),
        ..api.context.clone()
    };
    api.router = crate::developments_router(&context);
}

async fn recorded(api: &Api) -> BTreeSet<String> {
    let keys = sqlx::query_scalar("SELECT storage_key FROM properties.development_files");
    let keys: Vec<String> = keys.fetch_all(&api.pool).await.unwrap();
    keys.into_iter().collect()
}

/// What stays in the storage here has no row, so the cleanup takes it.
#[sqlx::test(migrations = false)]
async fn a_storage_that_stops_half_way_never_leaves_a_row_without_its_file(pool: PgPool) {
    let mut api = Api::new(&pool).await;
    let at = new_development(&api, &api.ana).await;
    let named = ("other", Some("a.pdf"));
    break_storage(&mut api, Fault::LostAnswer);
    assert_eq!(send(&api, &api.ana, &at, named, PDF).await.0, 502);
    assert!(recorded(&api).await.is_empty());
    assert_eq!(stored(&api).await.len(), 1);

    break_storage(&mut api, Fault::KeepsAll);
    let one = format!("{at}/files/{}", sent(&api, &at).await);
    assert_eq!(api.call(&api.ana, "DELETE", &one, vec![]).await.0, 204);
    assert_eq!(list(&api, &api.ana, &at).await.1["data"], json!([]));
    assert!(recorded(&api).await.is_empty());
    assert_eq!(stored(&api).await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_file_sent_while_its_development_is_removed_is_whole_or_leaves_nothing(pool: PgPool) {
    let mut api = Api::new(&pool).await;
    let named = ("other", Some("a.pdf"));
    for _ in 0..10 {
        let at = new_development(&api, &api.ana).await;
        let removal = format!("{at}?version=1");
        let (sent, removed) = tokio::join!(
            send(&api, &api.ana, &at, named, PDF),
            api.call(&api.ana, "DELETE", &removal, vec![])
        );
        assert_eq!(removed.0, 204, "{}", removed.1);
        assert!([201, 409].contains(&sent.0), "{}", sent.1);
        assert_eq!(recorded(&api).await, stored(&api).await);
    }

    let at = new_development(&api, &api.ana).await;
    let before = stored(&api).await;
    break_storage(&mut api, Fault::RemovedMeanwhile(pool.clone()));
    assert_eq!(send(&api, &api.ana, &at, named, PDF).await.0, 409);
    assert_eq!(stored(&api).await, before);
    assert_eq!(recorded(&api).await, before);
}
