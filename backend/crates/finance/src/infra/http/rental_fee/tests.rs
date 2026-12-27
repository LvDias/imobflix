use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, OutboxEvent, RENTAL_FEE_CHANGED, RENTAL_FEE_RECORDED, UseCaseError};
use sqlx::PgPool;
use time::macros::date;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::ports::{InMemoryFinanceMembers, InMemoryRentalFees};
use crate::context::FinanceContext;
use crate::enterprise::entities::EarnedFee;
use crate::enterprise::value_objects::{BookKind, EntryGroup, RentalFeeKind};
use crate::infra::events::RentalFeeConsumer;
use crate::test_support::{
    Catalog, actor, grant, insert_book, insert_catalog, member, migrated, owner,
};

/// Bia opens the first company book, Caio the second, and Ana every one.
struct Scene {
    app: Router,
    rentals: Arc<InMemoryRentalFees>,
    consumer: RentalFeeConsumer,
    pool: PgPool,
    ana: Actor,
    bia: Actor,
    caio: Actor,
    company: Catalog,
    branch: Catalog,
    personal: Catalog,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let ana = owner(Uuid::now_v7());
        let workspace_id = ana.workspace_id();
        let [bia, caio] = [(); 2].map(|()| actor(workspace_id, &["finance:access"]));
        let [bia_member, caio_member] = [&bia, &caio].map(|person| member(person.user_id()));
        let mut catalogs = Vec::new();
        for (name, kind, person) in [
            ("Empresa", BookKind::Business, Some(&bia_member)),
            ("Filial Secreta", BookKind::Business, Some(&caio_member)),
            ("Pessoal", BookKind::Personal, None),
        ] {
            let book = insert_book(pool, workspace_id, name, kind).await;
            let catalog = Catalog::for_book(workspace_id, book.id());
            insert_catalog(pool, &catalog.book).await.unwrap();
            if let Some(person) = person {
                grant(pool, &book, person.id).await;
            }
            catalogs.push(catalog);
        }
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(workspace_id, vec![bia_member, caio_member]);
        let context = FinanceContext::new(pool.clone(), members);
        let rentals = Arc::new(InMemoryRentalFees::default());
        Self {
            app: crate::rental_fees_router(&context, rentals.clone()).merge(crate::router(context)),
            consumer: RentalFeeConsumer::new(pool.clone(), rentals.clone()),
            rentals,
            pool: pool.clone(),
            ana,
            bia,
            caio,
            company: catalogs.remove(0),
            branch: catalogs.remove(0),
            personal: catalogs.remove(0),
        }
    }

    fn earned(kind: RentalFeeKind, amount_cents: i64) -> EarnedFee {
        EarnedFee {
            record_id: Uuid::now_v7(),
            kind,
            property_code: "IM-0042".into(),
            month: date!(2026 - 01 - 01),
            happened_on: date!(2026 - 02 - 10),
            amount_cents,
        }
    }

    /// The record of the rentals is worth this from now on, and nobody was told yet.
    fn worth(&self, fee: &EarnedFee, amount_cents: i64) {
        let fee = EarnedFee {
            amount_cents,
            ..fee.clone()
        };
        self.rentals.set(self.ana.workspace_id(), fee);
    }

    fn event(&self, event_type: &str, fee: &EarnedFee, rental_id: Uuid) -> OutboxEvent {
        let payload = json!({ "record_id": fee.record_id, "rental_id": rental_id,
            "property_id": Uuid::now_v7() });
        OutboxEvent::new(self.ana.workspace_id(), event_type, payload)
    }

    async fn deliver(&self, event: &OutboxEvent) {
        self.consumer.handle(event).await.unwrap();
    }

    async fn new_fee(&self, rental_id: Uuid, kind: RentalFeeKind, amount_cents: i64) -> EarnedFee {
        let fee = Self::earned(kind, amount_cents);
        self.worth(&fee, amount_cents);
        self.deliver(&self.event(RENTAL_FEE_RECORDED, &fee, rental_id))
            .await;
        fee
    }

    async fn uri(&self, fee: &EarnedFee) -> String {
        let id: Uuid =
            sqlx::query_scalar("SELECT id FROM finance.rental_fees WHERE record_id = $1")
                .bind(fee.record_id)
                .fetch_one(&self.pool)
                .await
                .unwrap();
        format!("/rental-fees/{id}")
    }

    async fn send(&self, who: &Actor, method: &str, uri: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/finance{uri}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let app = self.app.clone().layer(Extension(who.clone()));
        let response = app.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn list(&self, who: &Actor, view: &str) -> Value {
        let uri = format!("/rental-fees?view={view}");
        let (status, body) = self.send(who, "GET", &uri, json!({})).await;
        assert_eq!(status, 200, "{body}");
        body
    }

    fn confirmation(catalog: &Catalog, amount: i64) -> Value {
        json!({ "book": catalog.book.book_id, "category": catalog.category(EntryGroup::Income),
            "date": "2026-02-10", "amount": amount })
    }

    async fn confirm(&self, who: &Actor, uri: &str, body: Value) -> (u16, Value) {
        self.send(who, "POST", &format!("{uri}/confirmation"), body)
            .await
    }

    async fn answer(&self, who: &Actor, uri: &str, body: Value) -> (u16, Value) {
        self.send(who, "PUT", &format!("{uri}/review"), body).await
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }
}

const ENTRIES: &str =
    "SELECT count(*) FROM finance.entries WHERE origin = 'rental_fee' AND deleted_at IS NULL";

#[sqlx::test(migrations = false)]
async fn events_in_any_order_leave_one_review_and_never_an_entry(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let rental = Uuid::now_v7();
    // The change overtook the event of the record: only a new record starts a review.
    let fee = Scene::earned(RentalFeeKind::Administration, 12_903);
    scene.worth(&fee, 12_903);
    let changed = scene.event(RENTAL_FEE_CHANGED, &fee, rental);
    scene.deliver(&changed).await;
    assert_eq!(scene.list(&scene.bia, "to_review").await["data"], json!([]));
    let recorded = scene.event(RENTAL_FEE_RECORDED, &fee, rental);
    for event in [&recorded, &changed, &recorded, &recorded, &changed] {
        scene.deliver(event).await;
    }
    let listed = scene.list(&scene.bia, "to_review").await;
    assert_eq!(listed["counts"], json!({ "to_review": 1, "issues": 0 }));
    assert_eq!(listed["data"][0]["amount"], 12_903);

    // Removed before anybody saw it, with the news late.
    scene.worth(&fee, 0);
    scene.deliver(&recorded).await;
    assert_eq!(scene.list(&scene.bia, "to_review").await["data"], json!([]));

    // The rental itself does not exist any more.
    let gone = Scene::earned(RentalFeeKind::Administration, 1);
    scene
        .deliver(&scene.event(RENTAL_FEE_RECORDED, &gone, rental))
        .await;
    assert_eq!(
        scene.list(&scene.bia, "to_review").await["counts"],
        json!({ "to_review": 0, "issues": 0 })
    );
    assert_eq!(scene.count(ENTRIES).await, 0);

    let broken = OutboxEvent::new(
        Uuid::now_v7(),
        RENTAL_FEE_RECORDED,
        json!({ "record_id": 1 }),
    );
    let refused = scene.consumer.handle(&broken).await;
    assert!(matches!(refused, Err(UseCaseError::Internal(_))));
}

#[sqlx::test(migrations = false)]
async fn many_deliveries_and_confirmations_at_once_make_one_entry(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let fee = Scene::earned(RentalFeeKind::Administration, 12_903);
    scene.worth(&fee, 12_903);
    let event = scene.event(RENTAL_FEE_RECORDED, &fee, Uuid::now_v7());
    let deliver = || async {
        while let Err(error) = scene.consumer.handle(&event).await {
            assert!(matches!(error, UseCaseError::Conflict(_)), "{error}");
        }
    };
    tokio::join!(deliver(), deliver(), deliver(), deliver());
    assert_eq!(
        scene
            .count("SELECT count(*) FROM finance.rental_fees")
            .await,
        1
    );

    let uri = scene.uri(&fee).await;
    let confirm = |who| scene.confirm(who, &uri, Scene::confirmation(&scene.company, 12_903));
    let answers = tokio::join!(
        confirm(&scene.ana),
        confirm(&scene.bia),
        confirm(&scene.ana),
        confirm(&scene.bia)
    );
    let statuses = [answers.0.0, answers.1.0, answers.2.0, answers.3.0];
    assert!(statuses.contains(&200), "{statuses:?}");
    assert!(
        statuses.iter().all(|status| [200, 409].contains(status)),
        "{statuses:?}"
    );
    assert_eq!(scene.count(ENTRIES).await, 1);
    // The answer that was lost is given again only to who confirmed.
    let again = [confirm(&scene.ana).await.0, confirm(&scene.bia).await.0];
    assert!([[200, 409], [409, 200]].contains(&again), "{again:?}");
    assert_eq!(scene.count(ENTRIES).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_confirmation_needs_what_an_income_of_the_company_needs(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let fee = scene
        .new_fee(Uuid::now_v7(), RentalFeeKind::Administration, 12_903)
        .await;
    let uri = scene.uri(&fee).await;
    let tomorrow =
        shared_kernel::clock::business_date(shared_kernel::clock::now() + time::Duration::days(1));
    let personal = &scene.personal;
    for (field, change) in [
        ("date", json!({ "date": tomorrow.to_string() })),
        ("amount", json!({ "amount": 0 })),
        (
            "category",
            json!({ "category": scene.company.category(EntryGroup::Expense) }),
        ),
        (
            "category",
            json!({ "category": personal.category(EntryGroup::Income) }),
        ),
        ("account", json!({ "account": Uuid::now_v7() })),
        (
            "book",
            json!({ "book": personal.book.book_id, "category": personal.category(EntryGroup::Income) }),
        ),
    ] {
        let mut body = Scene::confirmation(&scene.company, 12_903);
        let fields = body.as_object_mut().unwrap();
        fields.extend(change.as_object().unwrap().clone());
        let (status, refused) = scene.confirm(&scene.ana, &uri, body).await;
        assert_eq!(
            (status, &refused["error"]["field"]),
            (422, &json!(field)),
            "{refused}"
        );
    }
    for (body, message) in [
        (
            json!({ "answer": "already_recorded" }),
            "Preencha este campo.",
        ),
        (
            json!({ "answer": "discarded", "amount": 1 }),
            "O valor não faz parte desta resposta.",
        ),
    ] {
        let (status, refused) = scene.answer(&scene.ana, &uri, body).await;
        assert_eq!(
            (status, &refused["error"]["message"]),
            (422, &json!(message))
        );
    }

    // The month was corrected and the event did not arrive yet: the person still sees the old amount.
    scene.worth(&fee, 10_000);
    let old = Scene::confirmation(&scene.company, 12_903);
    let (status, refused) = scene.confirm(&scene.bia, &uri, old).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("conflict"))
    );
    let old = json!({ "answer": "already_recorded", "amount": 12_903 });
    assert_eq!(scene.answer(&scene.bia, &uri, old).await.0, 409);
    assert_eq!(scene.count(ENTRIES).await, 0);

    let seen = Scene::confirmation(&scene.company, 10_000);
    let (status, confirmed) = scene.confirm(&scene.bia, &uri, seen).await;
    assert_eq!(status, 200, "{confirmed}");
    let entry: (String, String, String, i64, i64) = sqlx::query_as(
        "SELECT description, status, payment_method, amount_cents, count(*) OVER () \
         FROM finance.entries WHERE origin = 'rental_fee'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let text = "Taxa de administração, IM-0042, janeiro de 2026".to_string();
    assert_eq!(entry, (text, "settled".into(), "other".into(), 10_000, 1));
    let audited: Vec<Value> = sqlx::query_scalar(
        "SELECT payload FROM kernel.outbox WHERE payload::text LIKE '%finance.rental_fee%'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audited.len(), 1);
    let told = audited[0].to_string();
    assert!(
        told.contains("confirmed") && !told.contains("IM-0042"),
        "{told}"
    );
}

#[sqlx::test(migrations = false)]
async fn an_income_of_the_same_amount_is_asked_about_as_far_as_the_kind_says(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for (kind, amount, near, far) in [
        (
            RentalFeeKind::Administration,
            1_000,
            "2026-02-20",
            "2026-02-21",
        ),
        (RentalFeeKind::Brokerage, 2_000, "2026-04-11", "2026-04-12"),
    ] {
        for (day, amount, asks) in [(near, amount, true), (far, amount + 1, false)] {
            let entry = json!({ "action_id": Uuid::now_v7(), "date": day, "amount": amount,
                "description": "Pix Inventado", "category": scene.company.category(EntryGroup::Income),
                "payment_method": "pix", "status": "settled", "frequency": "once" });
            let book = scene.company.book.book_id;
            let entries = format!("/books/{book}/entries");
            let made = scene.send(&scene.ana, "POST", &entries, entry).await;
            assert_eq!(made.0, 201, "{}", made.1);
            let fee = scene.new_fee(Uuid::now_v7(), kind, amount).await;
            let uri = scene.uri(&fee).await;
            let mut body = Scene::confirmation(&scene.company, amount);
            let (status, answer) = scene.confirm(&scene.bia, &uri, body.clone()).await;
            assert_eq!(status, if asks { 409 } else { 200 }, "{day} {answer}");
            if asks {
                let similar = &answer["error"]["similar_income"];
                assert_eq!(similar["id"], made.1["data"][0]["id"]);
                let told = answer["error"]["message"].as_str().unwrap();
                assert!(told.contains("desta taxa"), "{told}");
                body["similar_income_id"] = similar["id"].clone();
                assert_eq!(scene.confirm(&scene.bia, &uri, body).await.0, 200);
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_entry_of_a_removed_record_is_asked_about_only_in_its_rental(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let rental = Uuid::now_v7();
    let body = Scene::confirmation(&scene.company, 5_000);
    let removed = scene
        .new_fee(rental, RentalFeeKind::Administration, 5_000)
        .await;
    let uri = scene.uri(&removed).await;
    assert_eq!(scene.confirm(&scene.bia, &uri, body.clone()).await.0, 200);
    let of_other = scene
        .new_fee(Uuid::now_v7(), RentalFeeKind::Administration, 5_000)
        .await;
    // Another record of the same rental, while both are worth what was confirmed.
    let other_month = scene
        .new_fee(rental, RentalFeeKind::Administration, 5_000)
        .await;
    let other_month = scene.uri(&other_month).await;
    assert_eq!(
        scene
            .confirm(&scene.bia, &other_month, body.clone())
            .await
            .0,
        200
    );

    scene.worth(&removed, 0);
    let changed = scene.event(RENTAL_FEE_CHANGED, &removed, rental);
    scene.deliver(&changed).await;
    let resolved = json!({ "answer": "resolved", "amount": 0 });
    assert_eq!(scene.answer(&scene.bia, &uri, resolved).await.0, 200);
    let of_other = scene.uri(&of_other).await;
    assert_eq!(
        scene.confirm(&scene.bia, &of_other, body.clone()).await.0,
        200
    );
    let again = scene
        .new_fee(rental, RentalFeeKind::Administration, 5_000)
        .await;
    let again = scene.uri(&again).await;
    let (status, asked) = scene.confirm(&scene.bia, &again, body.clone()).await;
    let similar = &asked["error"]["similar_income"];
    assert_eq!((status, &similar["count"]), (409, &json!(1)), "{asked}");
    assert_eq!(scene.count(ENTRIES).await, 3);
    let mut other_money = body;
    other_money["similar_income_id"] = similar["id"].clone();
    assert_eq!(scene.confirm(&scene.bia, &again, other_money).await.0, 200);
    assert_eq!(scene.count(ENTRIES).await, 4);
}

/// A receipt removed, its entry left in the book, and recorded again with another amount.
#[sqlx::test(migrations = false)]
async fn the_same_month_is_asked_about_with_another_amount_day_and_book(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let rental = Uuid::now_v7();
    let resolved = json!({ "answer": "resolved", "amount": 0 });
    let mut left: Vec<Uuid> = Vec::new();
    for amount in [12_903, 11_000] {
        let fee = scene
            .new_fee(rental, RentalFeeKind::Administration, amount)
            .await;
        let uri = scene.uri(&fee).await;
        let mut body = Scene::confirmation(&scene.branch, amount);
        body["date"] = json!("2026-01-05");
        // The second one is asked about the first.
        if let Some(entry) = left.last() {
            body["similar_income_id"] = json!(entry);
        }
        let (status, confirmed) = scene.confirm(&scene.caio, &uri, body).await;
        assert_eq!(status, 200, "{confirmed}");
        let entry = sqlx::query_scalar("SELECT id FROM finance.entries ORDER BY id DESC LIMIT 1");
        left.push(entry.fetch_one(&pool).await.unwrap());
        scene.worth(&fee, 0);
        let changed = scene.event(RENTAL_FEE_CHANGED, &fee, rental);
        scene.deliver(&changed).await;
        let answered = scene.answer(&scene.caio, &uri, resolved.clone()).await;
        assert_eq!(answered.0, 200, "{}", answered.1);
    }
    let pix = json!({ "action_id": Uuid::now_v7(), "date": "2026-02-10", "amount": 10_000,
        "description": "Pix Inventado", "category": scene.company.category(EntryGroup::Income),
        "payment_method": "pix", "status": "settled", "frequency": "once" });
    let entries = format!("/books/{}/entries", scene.company.book.book_id);
    let (status, pix) = scene.send(&scene.ana, "POST", &entries, pix).await;
    assert_eq!(status, 201, "{pix}");

    let again = scene
        .new_fee(rental, RentalFeeKind::Administration, 10_000)
        .await;
    let again = scene.uri(&again).await;
    let mut body = Scene::confirmation(&scene.company, 10_000);
    // Bia does not open the book of the old entries, and is told nothing of it.
    let (status, refused) = scene.confirm(&scene.bia, &again, body.clone()).await;
    let told = "Esta taxa não pode ser confirmada agora. Fale com o titular da conta.";
    assert_eq!((status, &refused["error"]["message"]), (409, &json!(told)));
    assert!(refused["error"]["similar_income"].is_null());

    // Ana opens both, and answers one at a time, the income of the same amount at the end.
    let (branch, company) = (scene.branch.book.book_id, scene.company.book.book_id);
    for (id, book) in [
        (json!(left[0]), branch),
        (json!(left[1]), branch),
        (pix["data"][0]["id"].clone(), company),
    ] {
        let (status, asked) = scene.confirm(&scene.ana, &again, body.clone()).await;
        let similar = &asked["error"]["similar_income"];
        assert_eq!(
            (status, &similar["id"], &similar["book_id"]),
            (409, &id, &json!(book)),
            "{asked}"
        );
        assert_eq!(scene.count(ENTRIES).await, 2);
        body["similar_income_id"] = id;
    }

    // The brokerage and another month are other money.
    let brokerage = scene.new_fee(rental, RentalFeeKind::Brokerage, 9_000).await;
    let mut next_month = Scene::earned(RentalFeeKind::Administration, 8_000);
    next_month.month = date!(2026 - 02 - 01);
    scene.worth(&next_month, 8_000);
    let recorded = scene.event(RENTAL_FEE_RECORDED, &next_month, rental);
    scene.deliver(&recorded).await;
    for (fee, amount) in [(&brokerage, 9_000), (&next_month, 8_000)] {
        let uri = scene.uri(fee).await;
        let other = Scene::confirmation(&scene.company, amount);
        assert_eq!(scene.confirm(&scene.bia, &uri, other).await.0, 200);
    }
    assert_eq!(scene.confirm(&scene.ana, &again, body).await.0, 200);
    assert_eq!(scene.count(ENTRIES).await, 5);
}

#[sqlx::test(migrations = false)]
async fn a_fee_is_only_of_who_opens_its_book(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let rental = Uuid::now_v7();
    let fee = scene
        .new_fee(rental, RentalFeeKind::Administration, 12_903)
        .await;
    let uri = scene.uri(&fee).await;
    for who in [&scene.ana, &scene.bia, &scene.caio] {
        assert_eq!(scene.list(who, "to_review").await["counts"]["to_review"], 1);
    }
    let secret = Scene::confirmation(&scene.branch, 12_903);
    assert_eq!(scene.confirm(&scene.bia, &uri, secret.clone()).await.0, 404);
    assert_eq!(scene.confirm(&scene.caio, &uri, secret).await.0, 200);
    scene.worth(&fee, 0);
    let changed = scene.event(RENTAL_FEE_CHANGED, &fee, Uuid::now_v7());
    scene.deliver(&changed).await;
    assert_eq!(
        scene.list(&scene.caio, "issues").await["counts"]["issues"],
        1
    );
    let hidden = scene.list(&scene.bia, "issues").await;
    assert_eq!(
        (&hidden["data"], &hidden["counts"]["issues"]),
        (&json!([]), &json!(0))
    );
    // Another one of that rental waits for it, and only who opens the book is told why.
    let other = scene
        .new_fee(rental, RentalFeeKind::Administration, 7_000)
        .await;
    let other = scene.uri(&other).await;
    for (who, catalog, tells) in [
        (&scene.bia, &scene.company, false),
        (&scene.caio, &scene.branch, true),
    ] {
        let body = Scene::confirmation(catalog, 7_000);
        let (status, refused) = scene.confirm(who, &other, body).await;
        assert_eq!(
            (status, &refused["error"]["code"]),
            (409, &json!("refused"))
        );
        let told = refused["error"]["message"].as_str().unwrap();
        assert_eq!(told.contains("pendência"), tells, "{told}");
    }
    let resolved = json!({ "answer": "resolved", "amount": 0 });
    assert_eq!(
        scene.answer(&scene.bia, &uri, resolved.clone()).await.0,
        404
    );

    let workspace_id = scene.ana.workspace_id();
    let list = "/rental-fees?view=to_review";
    // Without the finance, without a company book, of an agency, and of another account.
    let none = actor(workspace_id, &["customer:read", "customer:write"]);
    let no_book = actor(workspace_id, &["finance:access"]);
    let agency = scene.ana.clone().in_agency(Uuid::now_v7());
    let stranger = owner(Uuid::now_v7());
    for (who, listed, answered) in [
        (&none, 403, 403),
        (&no_book, 403, 403),
        (&agency, 404, 404),
        (&stranger, 200, 404),
    ] {
        let got = scene.send(who, "GET", list, json!({})).await;
        assert_eq!(got.0, listed, "{}", got.1);
        let got = scene.answer(who, &uri, resolved.clone()).await;
        assert_eq!(got.0, answered, "{}", got.1);
    }
    let of_stranger = scene.list(&stranger, "issues").await;
    assert_eq!(of_stranger["data"], json!([]));
    assert_eq!(scene.answer(&scene.caio, &uri, resolved).await.0, 200);
}

#[sqlx::test(migrations = false)]
async fn a_confirmed_one_comes_back_only_without_an_entry_and_enters_once_more(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let fee = scene
        .new_fee(Uuid::now_v7(), RentalFeeKind::Administration, 5_000)
        .await;
    let uri = scene.uri(&fee).await;
    let back = json!({ "answer": "to_review" });
    let by_mistake = json!({ "answer": "already_recorded", "amount": 5_000 });
    assert_eq!(scene.answer(&scene.ana, &uri, by_mistake).await.0, 200);
    let (status, waiting) = scene.answer(&scene.ana, &uri, back.clone()).await;
    assert_eq!(
        (status, &waiting["data"]["status"]),
        (200, &json!("to_review"))
    );

    // The same person, twice: the first confirmation must not be taken for the answer of the second.
    for entries in [1, 0] {
        let body = Scene::confirmation(&scene.company, 5_000);
        for _ in 0..2 {
            let (status, confirmed) = scene.confirm(&scene.ana, &uri, body.clone()).await;
            assert_eq!(
                (status, &confirmed["data"]["entry_on"]),
                (200, &json!("2026-02-10"))
            );
        }
        assert_eq!(scene.count(ENTRIES).await, 1);
        assert_eq!(scene.answer(&scene.ana, &uri, back.clone()).await.0, 409);
        if entries == 1 {
            let entry: Uuid = sqlx::query_scalar("SELECT id FROM finance.entries")
                .fetch_one(&pool)
                .await
                .unwrap();
            let book = scene.company.book.book_id;
            let entry = format!("/books/{book}/entries/{entry}?version=1");
            let removed = scene.send(&scene.ana, "DELETE", &entry, json!({})).await;
            assert_eq!(removed.0, 200, "{}", removed.1);
            assert_eq!(scene.answer(&scene.ana, &uri, back.clone()).await.0, 200);
            assert_eq!(scene.count(ENTRIES).await, 0);
        }
    }

    // An old tab, with another book: what is confirmed is not what this one asks for.
    let elsewhere = Scene::confirmation(&scene.branch, 5_000);
    let (status, refused) = scene.confirm(&scene.ana, &uri, elsewhere).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );
    assert_eq!(scene.count(ENTRIES).await, 1);
}

#[sqlx::test(migrations = false)]
async fn discarding_comes_back_and_a_removed_book_holds_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let rental = Uuid::now_v7();
    let first = scene
        .new_fee(rental, RentalFeeKind::Administration, 5_000)
        .await;
    let uri = scene.uri(&first).await;
    let discarded = json!({ "answer": "discarded" });
    for _ in 0..2 {
        assert_eq!(
            scene.answer(&scene.bia, &uri, discarded.clone()).await.0,
            200
        );
    }
    let confirmation = Scene::confirmation(&scene.company, 5_000);
    let refused = scene.confirm(&scene.bia, &uri, confirmation.clone()).await;
    assert_eq!(
        (refused.0, &refused.1["error"]["code"]),
        (409, &json!("refused"))
    );
    let back = json!({ "answer": "to_review" });
    assert_eq!(scene.answer(&scene.bia, &uri, back.clone()).await.0, 200);
    assert_eq!(scene.confirm(&scene.bia, &uri, confirmation).await.0, 200);
    assert_eq!(scene.answer(&scene.bia, &uri, back).await.0, 409);
    assert_eq!(scene.answer(&scene.bia, &uri, discarded).await.0, 409);

    // Its amount changed, so another one of the same rental waits, and one of another rental does not.
    scene.worth(&first, 4_000);
    let second = scene
        .new_fee(rental, RentalFeeKind::Administration, 6_000)
        .await;
    let second = scene.uri(&second).await;
    let other = scene
        .new_fee(Uuid::now_v7(), RentalFeeKind::Administration, 7_000)
        .await;
    let other = scene.uri(&other).await;
    let of_second = Scene::confirmation(&scene.branch, 6_000);
    assert_eq!(
        scene
            .confirm(&scene.ana, &second, of_second.clone())
            .await
            .0,
        409
    );
    let of_other = Scene::confirmation(&scene.branch, 7_000);
    assert_eq!(scene.confirm(&scene.ana, &other, of_other).await.0, 200);

    // A book goes only without entries, so nothing would be twice.
    let book = format!("/books/{}", scene.company.book.book_id);
    let entry: Uuid = sqlx::query_scalar("SELECT id FROM finance.entries WHERE book_id = $1")
        .bind(scene.company.book.book_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let entry = format!("{book}/entries/{entry}?version=1");
    let emptied = scene.send(&scene.ana, "DELETE", &entry, json!({})).await;
    assert_eq!(emptied.0, 200, "{}", emptied.1);
    let removed = scene.send(&scene.ana, "DELETE", &book, json!({})).await;
    assert!((200..300).contains(&removed.0), "{}", removed.1);
    assert_eq!(scene.confirm(&scene.ana, &second, of_second).await.0, 200);
    assert_eq!(
        scene
            .answer(&scene.ana, &uri, json!({ "answer": "discarded" }))
            .await
            .0,
        404
    );
}
