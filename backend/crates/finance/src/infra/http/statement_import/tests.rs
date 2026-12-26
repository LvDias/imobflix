use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::entry_batch::EntryBatch;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::traits::EntryRepository;
use crate::context::FinanceContext;
use crate::enterprise::entities::{Entry, EntryData, MAX_BYTES};
use crate::enterprise::value_objects::{EntryGroup, EntryOrigin, EntryStatus};
use crate::infra::database::PostgresEntryRepository;
use crate::test_support::{Catalog, cents, insert_invoice_payment, migrated, owner};

const OFX: &str = "OFXHEADER:100\n<OFX><STMTTRN><DTPOSTED>20261222<TRNAMT>1500.00<FITID>A1\
<MEMO>Pix recebido</STMTTRN><STMTTRN><DTPOSTED>20261222<TRNAMT>-1.234<FITID>A2<MEMO>Taxa\
</STMTTRN></OFX>";
const CSV: &str = "Data;Descrição;Valor\n22/12/2026;Pix recebido;1.500,00\n";

struct Scene {
    app: Router,
    ana: Actor,
    company: Catalog,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let ana = owner(Uuid::now_v7());
        let members = Arc::new(InMemoryFinanceMembers::default());
        Self {
            app: crate::router(FinanceContext::new(pool.clone(), members)),
            company: Catalog::stored(pool, ana.workspace_id()).await,
            ana,
        }
    }

    async fn send(&self, method: &str, uri: &str, kind: &str, body: Body) -> (u16, Value) {
        let book_id = self.company.book.book_id;
        let request = Request::builder()
            .method(method)
            .uri(format!("/finance/books/{book_id}{uri}"))
            .header("content-type", kind)
            .body(body)
            .unwrap();
        let app = self.app.clone().layer(Extension(self.ana.clone()));
        let response = app.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn upload(&self, query: &str, bytes: impl Into<Body>) -> (u16, Value) {
        let uri = format!("/statement-imports?account={}{query}", self.company.account);
        let kind = "application/octet-stream";
        self.send("POST", &uri, kind, bytes.into()).await
    }

    async fn confirm(&self, id: &Value, body: Value) -> (u16, Value) {
        let uri = format!("/statement-imports/{}/confirmation", id.as_str().unwrap());
        let body = Body::from(body.to_string());
        self.send("POST", &uri, "application/json", body).await
    }
}

#[sqlx::test(migrations = false)]
async fn an_ofx_file_is_previewed_read_again_and_confirmed(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (status, sent) = scene.upload("", OFX).await;
    assert_eq!(status, 201, "{sent}");
    let import = &sent["data"]["import"];
    assert_eq!(sent["data"]["columns"], Value::Null);
    assert_eq!(import["format"], "ofx");
    assert_eq!(import["account"]["name"], "Conta");
    assert_eq!(
        import["lines"],
        json!([
            {
                "number": 1, "date": "2026-12-22", "description": "Pix recebido",
                "amount": 150_000, "direction": "in", "situation": "new",
                "reason": null, "similar": null
            },
            {
                "number": 2, "date": "2026-12-22", "description": "Taxa",
                "amount": null, "direction": null, "situation": "error",
                "reason": "Valor com duas leituras: -1.234", "similar": null
            },
        ])
    );
    let id = &import["id"];
    let uri = format!("/statement-imports/{}", id.as_str().unwrap());
    let (status, read) = scene.send("GET", &uri, "", Body::empty()).await;
    assert_eq!((status, &read["data"]), (200, import));

    let category = scene.company.category(EntryGroup::Income);
    let line = json!({ "number": 1, "situation": "new", "category": null });
    let (status, refused) = scene.confirm(id, json!({ "lines": [line] })).await;
    assert_eq!(status, 422);
    assert_eq!(refused["error"]["field"], "lines[0].category");
    let line = json!({ "number": 1, "situation": "new", "category": category });
    let done = json!({ "data": { "entries": 1, "settled_entries": 0, "newest_on": "2026-12-22", "other_amounts": [] } });
    for _ in 0..2 {
        let answer = scene.confirm(id, json!({ "lines": [line] })).await;
        assert_eq!(answer, (200, done.clone()));
    }
    let (status, _) = scene.send("GET", &uri, "", Body::empty()).await;
    assert_eq!(status, 404);

    let (_, again) = scene.upload("", OFX).await;
    let import = &again["data"]["import"];
    assert_eq!(import["lines"][0]["situation"], "already_imported");

    let columns = "&date_column=0&description_column=1&amount_column=2&has_header=true";
    let (status, csv) = scene.upload(columns, CSV).await;
    assert_eq!(status, 201);
    let line = &csv["data"]["import"]["lines"][0];
    assert_eq!(line["situation"], "similar");
    assert_eq!(line["similar"]["description"], "Pix recebido");
    assert_eq!(line["similar"]["amount"], 150_000);
    assert_eq!(line["similar"]["kind"], "other");
    assert_eq!(line["similar"]["status"], "settled");
    assert_eq!(line["similar"]["can_settle"], false);

    sqlx::query("UPDATE finance.entries SET status = 'pending'")
        .execute(&pool)
        .await
        .unwrap();
    let (_, csv) = scene.upload(columns, CSV).await;
    let line = &csv["data"]["import"]["lines"][0];
    assert_eq!(line["situation"], "similar");
    assert_eq!(line["similar"]["kind"], "other");
    assert_eq!(line["similar"]["status"], "pending");
    assert_eq!(line["similar"]["can_settle"], true);
    // It came from a statement too, and still counts as settled.
    let id = &csv["data"]["import"]["id"];
    let line =
        json!({ "number": 1, "situation": "similar", "settles_entry_id": line["similar"]["id"] });
    let done = json!({ "data": { "entries": 0, "settled_entries": 1, "newest_on": "2026-12-22", "other_amounts": [] } });
    for _ in 0..2 {
        let answer = scene.confirm(id, json!({ "lines": [line] })).await;
        assert_eq!(answer, (200, done.clone()));
    }

    sqlx::query(
        "UPDATE finance.entries SET entry_date = '2026-12-01', status = 'pending', \
         origin = 'commission', origin_id = gen_random_uuid()",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (_, csv) = scene.upload(columns, CSV).await;
    let line = &csv["data"]["import"]["lines"][0];
    assert_eq!(line["situation"], "similar");
    assert_eq!(line["similar"]["date"], "2026-12-01");
    assert_eq!(line["similar"]["kind"], "awaited_commission");
    assert_eq!(line["similar"]["status"], "pending");
    assert_eq!(line["similar"]["can_settle"], true);
    let id = &csv["data"]["import"]["id"];
    let line =
        json!({ "number": 1, "situation": "similar", "settles_entry_id": line["similar"]["id"] });
    let done = json!({ "data": { "entries": 0, "settled_entries": 1, "newest_on": "2026-12-22", "other_amounts": [] } });
    for _ in 0..2 {
        let answer = scene.confirm(id, json!({ "lines": [line] })).await;
        assert_eq!(answer, (200, done.clone()));
    }
}

#[sqlx::test(migrations = false)]
async fn a_line_settles_the_installment_chosen_in_the_list_with_another_amount(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let entries = [
        (160_000, EntryStatus::Pending),
        (170_000, EntryStatus::Settled),
    ]
    .map(|(amount, status)| {
        let data = EntryData {
            amount: cents(amount),
            status,
            origin: EntryOrigin::Commission(Uuid::now_v7()),
            ..scene.company.entry(EntryGroup::Income)
        };
        Entry::new(&scene.company.book, data).unwrap()
    });
    let entry_id = entries[0].id();
    let batch = EntryBatch::new(&scene.ana).create(entries);
    PostgresEntryRepository::new(pool.clone())
        .save(&batch)
        .await
        .unwrap();

    let uri = format!("/entries?awaited_in={}", scene.company.account);
    let (status, listed) = scene.send("GET", &uri, "", Body::empty()).await;
    assert_eq!(status, 200, "{listed}");
    assert_eq!(listed["meta"]["total"], 1);
    let installment = &listed["data"][0];
    assert_eq!(installment["id"], json!(entry_id));

    let (_, sent) = scene.upload("", OFX).await;
    let id = &sent["data"]["import"]["id"];
    let line = |expected: Value| {
        let seen = json!({ "entry_id": entry_id, "expected_amount": expected });
        json!({ "lines": [{ "number": 1, "situation": "new", "settles_with_other_amount": seen }] })
    };
    let (status, refused) = scene.confirm(id, line(json!(159_999))).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("commission_changed"))
    );
    let done = json!({ "data": {
        "entries": 0, "settled_entries": 1, "newest_on": "2026-12-22",
        "other_amounts": [{
            "entry_id": entry_id, "description": installment["description"],
            "expected_amount": 160_000, "amount": 150_000,
        }],
    } });
    for _ in 0..2 {
        let answer = scene.confirm(id, line(installment["amount"].clone())).await;
        assert_eq!(answer, (200, done.clone()));
    }
    let (_, listed) = scene.send("GET", &uri, "", Body::empty()).await;
    assert_eq!(listed["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn the_payment_of_an_invoice_is_shown_with_the_name_of_the_card(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let card = &scene.company.book.cards[0];
    let paid_on = time::macros::date!(2026 - 12 - 21);
    let payment = insert_invoice_payment(&pool, card, scene.company.account, paid_on).await;
    let purchases = [100_000, 50_000].map(|amount| {
        let data = EntryData {
            amount: cents(amount),
            status: EntryStatus::Settled,
            invoice_payment_id: Some(payment),
            ..scene.company.card_entry()
        };
        Entry::new(&scene.company.book, data).unwrap()
    });
    let batch = EntryBatch::new(&scene.ana).create(purchases);
    PostgresEntryRepository::new(pool.clone())
        .save(&batch)
        .await
        .unwrap();

    let file = "OFXHEADER:100\n<OFX><STMTTRN><DTPOSTED>20261222<TRNAMT>-1500.00\
                <FITID>F1<MEMO>Pagamento de fatura</STMTTRN></OFX>";
    let (status, sent) = scene.upload("", file).await;
    assert_eq!(status, 201, "{sent}");
    let line = &sent["data"]["import"]["lines"][0];
    assert_eq!(line["situation"], "similar");
    assert_eq!(
        line["similar"],
        json!({
            "id": payment, "date": "2026-12-21", "description": "Cartão",
            "amount": 150_000, "kind": "invoice", "status": "settled", "can_settle": false,
        })
    );
    let id = &sent["data"]["import"]["id"];
    let category = scene.company.category(EntryGroup::Expense);
    let line = json!({ "number": 1, "situation": "similar", "category": category });
    let (status, done) = scene.confirm(id, json!({ "lines": [line] })).await;
    assert_eq!(status, 200, "{done}");
}

#[sqlx::test(migrations = false)]
async fn a_csv_file_without_columns_answers_what_it_has_and_keeps_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (status, sent) = scene.upload("", CSV).await;
    assert_eq!(status, 200, "{sent}");
    assert_eq!(sent["data"]["import"], Value::Null);
    let columns = &sent["data"]["columns"];
    assert_eq!(
        columns["rows"][1],
        json!([
            { "text": "22/12/2026", "date": "2026-12-22", "amount": null },
            { "text": "Pix recebido", "date": null, "amount": null },
            { "text": "1.500,00", "date": null, "amount": 150_000 },
        ])
    );
    assert_eq!(
        columns["suggestion"],
        json!({
            "has_header": true, "date_column": 0, "description_column": 1,
            "amount_column": 2, "credit_column": null, "debit_column": null
        })
    );
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.statement_imports")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 0);
    for (query, field) in [
        ("&date_column=0", "amount_column"),
        ("&amount_column=2&description_column=1", "date_column"),
        ("&amount_column=2&date_column=0", "description_column"),
        ("&credit_column=2&date_column=0", "debit_column"),
        ("&amount_column=2&debit_column=1", "amount_column"),
        (
            "&amount_column=9&date_column=0&description_column=1",
            "amount_column",
        ),
    ] {
        let (status, refused) = scene.upload(query, CSV).await;
        assert_eq!(status, 422, "{query}");
        assert_eq!(refused["error"]["field"], field, "{query}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_file_that_cannot_be_read_is_an_error_on_the_file(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let external = "<?xml version=\"1.0\"?><!DOCTYPE OFX [<!ENTITY a SYSTEM \"file:///etc/passwd\">]>\
                    <OFX><STMTTRN><MEMO>&a;</MEMO></STMTTRN></OFX>";
    for (bytes, message) in [
        (
            vec![b'a'; MAX_BYTES + 1],
            "O arquivo passa de 5 MB. Baixe um período menor.",
        ),
        (
            vec![],
            "Este arquivo não tem lançamentos. Baixe o extrato de novo, com um período em que houve movimento.",
        ),
        (
            b"<OFX></OFX>".to_vec(),
            "Este arquivo não tem lançamentos. Baixe o extrato de novo, com um período em que houve movimento.",
        ),
        (
            b"%PDF-1.7".to_vec(),
            "Este arquivo não é um extrato OFX ou CSV. PDF e print não servem: no site ou no aplicativo do banco, procure exportar o extrato em OFX.",
        ),
        (
            external.into(),
            "Não conseguimos ler este arquivo. Baixe de novo no banco ou tente o outro formato.",
        ),
    ] {
        let (status, refused) = scene.upload("", bytes).await;
        assert_eq!(status, 422);
        assert_eq!(refused["error"]["field"], "file");
        assert_eq!(refused["error"]["message"], message);
    }
}
