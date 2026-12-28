use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, clock};
use sqlx::PgPool;
use time::{Date, Duration};
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::ports::{FinanceMember, InMemoryChargeMailer, InMemoryFinanceMembers};
use crate::application::usecases::charge::enter::EnterChargesRequest;
use crate::application::usecases::charge::send_notices::SendChargeNoticesRequest;
use crate::context::FinanceContext;
use crate::enterprise::value_objects::EntryGroup;
use crate::test_support::{
    Catalog, actor, grant, insert_book, insert_transfer, member, migrated, owner,
};

struct Scene {
    app: Router,
    pool: PgPool,
    ana: Actor,
    bia: Actor,
    person: FinanceMember,
    catalog: Catalog,
    charges: String,
}

fn today() -> Date {
    clock::business_date(clock::now())
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let ana = owner(Uuid::now_v7());
        let catalog = Catalog::stored(pool, ana.workspace_id()).await;
        let bia = actor(ana.workspace_id(), &["finance:access"]);
        let person = member(bia.user_id());
        let titular = FinanceMember {
            is_owner: true,
            ..member(ana.user_id())
        };
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(ana.workspace_id(), vec![titular, person.clone()]);
        sqlx::query(
            "INSERT INTO finance.book_access (workspace_id, book_id, member_id) VALUES ($1, $2, $3)",
        )
        .bind(ana.workspace_id())
        .bind(catalog.book.book_id)
        .bind(person.id)
        .execute(pool)
        .await
        .unwrap();
        Self {
            app: crate::router(FinanceContext::new(pool.clone(), members)),
            pool: pool.clone(),
            charges: format!("/finance/books/{}/charges", catalog.book.book_id),
            ana,
            bia,
            person,
            catalog,
        }
    }

    fn body(&self) -> Value {
        let yesterday = today() - Duration::DAY;
        json!({
            "action_id": Uuid::now_v7(),
            "name": "Aluguel da sala",
            "payment_method": "boleto",
            "card": null,
            "amount": 15_000,
            "frequency": "monthly",
            "month": null,
            "due_day": yesterday.day(),
            "notice_day": yesterday.day(),
            "category": self.catalog.category(EntryGroup::Expense),
            "subcategory": self.catalog.subcategory,
            "responsible": self.person.id,
            "notify": true,
            "paid_until": (yesterday - Duration::DAY).to_string(),
            "external_reference": "linha 2",
        })
    }

    async fn send(&self, who: &Actor, method: &str, uri: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let app = self.app.clone().layer(Extension(who.clone()));
        let response = app.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn register(&self) -> Value {
        let sent = self
            .send(&self.bia, "POST", &self.charges, self.body())
            .await;
        assert_eq!(sent.0, 201, "{}", sent.1);
        sent.1["data"].clone()
    }
}

fn with(mut body: Value, changes: Value) -> Value {
    let fields = body.as_object_mut().unwrap();
    fields.extend(changes.as_object().unwrap().clone());
    body
}

#[sqlx::test(migrations = false)]
async fn a_charge_goes_from_the_form_to_the_notices_the_payment_and_the_end(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let yesterday = (today() - Duration::DAY).to_string();
    let charge = scene.register().await;
    assert_eq!(charge["status"], "late");
    assert_eq!(charge["next_due_date"], yesterday);
    assert_eq!(
        (&charge["late_count"], &charge["late_total"]),
        (&json!(1), &json!(15_000))
    );
    assert_eq!(charge["responsible"]["name"], "Pessoa Inventada");
    assert_eq!(charge["external_reference"], "linha 2");

    let (_, listed) = scene
        .send(&scene.bia, "GET", &scene.charges, json!({}))
        .await;
    assert_eq!(listed["data"], json!([charge]));
    assert_eq!(
        listed["totals"],
        json!({
            "late": { "amount": 15_000, "charges": 1 },
            "late_deactivated": { "amount": 0, "charges": 0 },
        })
    );
    let is_me: Vec<_> = listed["responsibles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|person| &person["is_current_user"])
        .collect();
    assert_eq!(is_me, [false, true]);
    let notices = "/finance/charge-notices?per_page=5";
    let (_, noticed) = scene.send(&scene.bia, "GET", notices, json!({})).await;
    assert_eq!(noticed["data"][0]["charge"], charge);
    assert_eq!(noticed["data"][0]["book"]["name"], "Empresa");
    assert_eq!(noticed["meta"]["total"], 1);
    assert_eq!(noticed["books"][0]["count"], 1);

    let uri = format!("{}/{}", scene.charges, charge["id"].as_str().unwrap());
    let payment = json!({ "due_date": yesterday, "date": yesterday, "amount": 14_000 });
    let pay = format!("{uri}/payments");
    let (status, paid) = scene.send(&scene.bia, "POST", &pay, payment.clone()).await;
    assert_eq!(status, 201, "{paid}");
    assert_eq!(paid["data"]["late_count"], 0);
    assert_eq!(paid["data"]["paid_until"], yesterday);
    let (status, repeated) = scene.send(&scene.bia, "POST", &pay, payment).await;
    assert_eq!(
        (status, &repeated["error"]["code"]),
        (409, &json!("refused"))
    );

    let (_, found) = scene.send(&scene.bia, "GET", &uri, json!({})).await;
    assert_eq!(found["data"], paid["data"]);
    let recorded = &found["payments"][0];
    assert_eq!(
        (&recorded["amount"], &recorded["entry_status"]),
        (&json!(14_000), &json!("settled"))
    );
    let entry = uri.replace(
        &format!("charges/{}", charge["id"].as_str().unwrap()),
        &format!("entries/{}", recorded["entry_id"].as_str().unwrap()),
    );
    let (status, entry) = scene.send(&scene.bia, "GET", &entry, json!({})).await;
    assert_eq!(status, 200, "{entry}");
    assert_eq!(entry["data"]["origin"], "charge");
    assert_eq!(entry["data"]["origin_id"], charge["id"]);
    assert_eq!(entry["data"]["is_linked"], true);

    let undo = format!("{pay}/{}", recorded["id"].as_str().unwrap());
    let (status, undone) = scene.send(&scene.bia, "DELETE", &undo, json!({})).await;
    assert_eq!((status, &undone["data"]["late_count"]), (200, &json!(1)));
    let (status, _) = scene.send(&scene.bia, "DELETE", &undo, json!({})).await;
    assert_eq!(status, 404);

    let version = undone["data"]["version"].clone();
    let change = with(scene.body(), json!({ "version": version, "amount": 100 }));
    let (status, changed) = scene.send(&scene.bia, "PUT", &uri, change.clone()).await;
    assert_eq!((status, &changed["data"]["late_total"]), (200, &json!(100)));
    let (status, stale) = scene.send(&scene.bia, "PUT", &uri, change).await;
    assert_eq!((status, &stale["error"]["code"]), (409, &json!("conflict")));

    let body = json!({ "version": changed["data"]["version"], "is_active": false });
    let activation = format!("{uri}/activation");
    let (status, off) = scene.send(&scene.bia, "PUT", &activation, body).await;
    assert_eq!((status, &off["data"]["is_active"]), (200, &json!(false)));
    let (_, noticed) = scene.send(&scene.bia, "GET", notices, json!({})).await;
    assert_eq!(noticed["meta"]["total"], 0);

    let body = json!({ "version": off["data"]["version"] });
    let end = format!("{uri}/end");
    let (status, ended) = scene.send(&scene.bia, "POST", &end, body).await;
    assert_eq!((status, &ended["data"]["status"]), (200, &json!("ended")));
    assert_eq!(ended["data"]["ended_on"], today().to_string());
    assert_eq!(ended["data"]["next_due_date"], Value::Null);

    let events: Vec<String> = sqlx::query_scalar(
        "SELECT payload->>'action' FROM kernel.outbox \
         WHERE payload->>'entity' = 'finance.recurring_charge' ORDER BY occurred_at, id",
    )
    .fetch_all(&scene.pool)
    .await
    .unwrap();
    assert_eq!(
        events,
        [
            "created", "updated", "updated", "updated", "updated", "updated"
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn an_invalid_field_is_named_and_saves_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let foreign = Uuid::now_v7();
    for (changes, field) in [
        (json!({ "name": "" }), "name"),
        (json!({ "amount": 0 }), "amount"),
        (json!({ "amount": 10.5 }), "amount"),
        (json!({ "frequency": "once" }), "frequency"),
        (json!({ "frequency": "yearly" }), "month"),
        (json!({ "frequency": "yearly", "month": 13 }), "month"),
        (json!({ "month": 1 }), "month"),
        (json!({ "due_day": 32 }), "due_day"),
        (json!({ "notice_day": 0 }), "notice_day"),
        (json!({ "payment_method": "credit_card" }), "card"),
        (json!({ "card": scene.catalog.card }), "card"),
        (json!({ "category": foreign }), "category"),
        (
            json!({ "category": scene.catalog.category(EntryGroup::Income) }),
            "category",
        ),
        (json!({ "subcategory": foreign }), "subcategory"),
        (json!({ "responsible": foreign }), "responsible"),
        (json!({ "paid_until": "2026-02-30" }), "paid_until"),
        (
            json!({ "external_reference": "a".repeat(101) }),
            "external_reference",
        ),
    ] {
        let body = with(scene.body(), changes.clone());
        let (status, refused) = scene.send(&scene.ana, "POST", &scene.charges, body).await;
        assert_eq!(status, 422, "{changes}");
        assert_eq!(refused["error"]["field"], field, "{changes}");
    }
    let (_, listed) = scene
        .send(&scene.ana, "GET", &scene.charges, json!({}))
        .await;
    assert_eq!(listed["data"], json!([]));
    let charge = scene.register().await;
    let uri = format!("{}/{}", scene.charges, charge["id"].as_str().unwrap());
    for field in ["card", "month", "subcategory", "paid_until", "version"] {
        let mut body = with(scene.body(), json!({ "version": 1 }));
        body.as_object_mut().unwrap().remove(field);
        let (status, _) = scene.send(&scene.ana, "PUT", &uri, body).await;
        assert_eq!(status, 422, "{field}");
    }
}

#[sqlx::test(migrations = false)]
async fn another_workspace_or_a_member_without_the_book_reaches_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let kind = crate::enterprise::value_objects::BookKind::Personal;
    let own = insert_book(&pool, scene.ana.workspace_id(), "Pessoal", kind).await;
    let charge = scene.register().await;
    let id = charge["id"].as_str().unwrap();
    let yesterday = (today() - Duration::DAY).to_string();
    let payment = json!({ "due_date": yesterday, "date": yesterday, "amount": 1 });
    let pay = format!("{}/{id}/payments", scene.charges);
    let (status, _) = scene.send(&scene.ana, "POST", &pay, payment.clone()).await;
    assert_eq!(status, 201);
    let uri = format!("{}/{id}", scene.charges);
    let (_, before) = scene.send(&scene.ana, "GET", &uri, json!({})).await;
    let payment_id = before["payments"][0]["id"].as_str().unwrap();

    let caio = actor(scene.ana.workspace_id(), &["finance:access"]);
    let titular = FinanceMember {
        is_owner: true,
        ..member(scene.ana.user_id())
    };
    let person = member(caio.user_id());
    grant(&pool, &own, person.id).await;
    let members = Arc::new(InMemoryFinanceMembers::default());
    members.set(scene.ana.workspace_id(), vec![titular, person]);
    let scene = Scene {
        app: crate::router(FinanceContext::new(pool.clone(), members)),
        ..scene
    };
    let through_own = format!("/finance/books/{}/charges", own.id());
    let change = with(scene.body(), json!({ "version": 2 }));
    for who in [&owner(Uuid::now_v7()), &caio] {
        for charges in [&scene.charges, &through_own] {
            let uri = format!("{charges}/{id}");
            for (method, uri, body) in [
                ("GET", uri.clone(), json!({})),
                ("PUT", uri.clone(), change.clone()),
                (
                    "PUT",
                    format!("{uri}/activation"),
                    json!({ "version": 2, "is_active": false }),
                ),
                ("POST", format!("{uri}/end"), json!({ "version": 2 })),
                ("POST", format!("{uri}/payments"), payment.clone()),
                ("DELETE", format!("{uri}/payments/{payment_id}"), json!({})),
            ] {
                let (status, body) = scene.send(who, method, &uri, body).await;
                assert_eq!(status, 404, "{method} {uri} {body}");
            }
        }
        for method in ["GET", "POST"] {
            let sent = scene.send(who, method, &scene.charges, scene.body()).await;
            assert_eq!(sent.0, 404, "{method}");
        }
        let notices = "/finance/charge-notices";
        let (_, noticed) = scene.send(who, "GET", notices, json!({})).await;
        assert_eq!(noticed["meta"]["total"], 0);
    }
    let (_, after) = scene.send(&scene.ana, "GET", &uri, json!({})).await;
    assert_eq!(after["payments"], before["payments"]);
    assert_eq!(after["data"]["version"], before["data"]["version"]);
}

#[sqlx::test(migrations = false)]
async fn a_payment_paired_with_another_book_is_not_undone_and_both_sides_stay(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let charge = scene.register().await;
    let uri = format!("{}/{}", scene.charges, charge["id"].as_str().unwrap());
    let due_date = &charge["next_due_date"];
    let payment = json!({ "due_date": due_date, "date": due_date, "amount": 14_000 });
    let pay = format!("{uri}/payments");
    let (status, _) = scene.send(&scene.bia, "POST", &pay, payment).await;
    assert_eq!(status, 201);
    let (_, before) = scene.send(&scene.bia, "GET", &uri, json!({})).await;
    let recorded = &before["payments"][0];
    let entry_id: Uuid = recorded["entry_id"].as_str().unwrap().parse().unwrap();

    let other = Catalog::stored(&pool, scene.ana.workspace_id()).await;
    let transfer_id = insert_transfer(&pool, scene.ana.workspace_id()).await;
    sqlx::query("UPDATE finance.entries SET transfer_id = $1 WHERE id = $2")
        .bind(transfer_id)
        .bind(entry_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.entries (id, workspace_id, book_id, entry_date, entry_group, category_id, \
         amount_cents, payment_method, frequency, status, description, origin, transfer_id, version) \
         SELECT $1, workspace_id, $2, entry_date, 'income', $3, amount_cents, payment_method, frequency, \
         status, description, 'manual', transfer_id, 1 FROM finance.entries WHERE id = $4",
    )
    .bind(Uuid::now_v7())
    .bind(other.book.book_id)
    .bind(other.category(EntryGroup::Income))
    .bind(entry_id)
    .execute(&pool)
    .await
    .unwrap();

    let undo = format!("{pay}/{}", recorded["id"].as_str().unwrap());
    let (status, refused) = scene.send(&scene.bia, "DELETE", &undo, json!({})).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(message.contains("Desfaça o par primeiro"), "{message}");
    let sides: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.entries WHERE transfer_id = $1 AND deleted_at IS NULL",
    )
    .bind(transfer_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(sides, 2);
    let (_, after) = scene.send(&scene.bia, "GET", &uri, json!({})).await;
    assert_eq!(after, before);
}

async fn charges(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM finance.recurring_charges")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_repeated_action_at_once_creates_one_and_is_per_person_and_book(pool: PgPool) {
    let s = Scene::new(&pool).await;
    let body = s.body();
    let (a, b, c) = tokio::join!(
        s.send(&s.bia, "POST", &s.charges, body.clone()),
        s.send(&s.bia, "POST", &s.charges, body.clone()),
        s.send(&s.bia, "POST", &s.charges, body.clone()),
    );
    assert_eq!((a.0, b.0, c.0), (201, 201, 201), "{} {} {}", a.1, b.1, c.1);
    assert_eq!(a.1, b.1);
    assert_eq!(a.1, c.1);
    assert_eq!(charges(&pool).await, 1);
    let mut changed = body.clone();
    changed["category"] = json!(Uuid::now_v7());
    let again = s.send(&s.bia, "POST", &s.charges, changed).await;
    assert_eq!((again.0, &again.1), (201, &a.1));
    let other = s.send(&s.ana, "POST", &s.charges, body.clone()).await;
    assert_eq!(other.0, 201);
    assert_ne!(other.1["data"]["id"], a.1["data"]["id"]);
    let second = Catalog::stored(&pool, s.ana.workspace_id()).await;
    let elsewhere = format!("/finance/books/{}/charges", second.book.book_id);
    let sent = s.send(&s.ana, "POST", &elsewhere, body).await;
    assert_eq!(sent.0, 404, "{}", sent.1);
    assert_eq!(charges(&pool).await, 2);
}

async fn until_waiting(pool: &PgPool) {
    for _ in 0..400 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock'",
        ).fetch_one(pool).await.unwrap();
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("nobody waited for the lock");
}

#[sqlx::test(migrations = false)]
async fn a_charge_waits_for_a_book_or_a_category_leaving_and_is_refused(pool: PgPool) {
    let s = Scene::new(&pool).await;
    for sql in [
        "UPDATE finance.categories SET deleted_at = now()",
        "UPDATE finance.books SET deleted_at = now()",
    ] {
        let mut removal = pool.begin().await.unwrap();
        sqlx::query(sql).execute(&mut *removal).await.unwrap();
        let work = async {
            until_waiting(&pool).await;
            removal.commit().await.unwrap();
        };
        let (sent, ()) = tokio::join!(s.send(&s.ana, "POST", &s.charges, s.body()), work);
        assert_eq!(sent.0, 409, "{}", sent.1);
        assert_eq!(charges(&pool).await, 0);
        sqlx::query("UPDATE finance.categories SET deleted_at = NULL")
            .execute(&pool)
            .await
            .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn an_edit_waits_for_its_new_category_leaving_and_is_refused(pool: PgPool) {
    let s = Scene::new(&pool).await;
    let charge = s.register().await;
    let uri = format!("{}/{}", s.charges, charge["id"].as_str().unwrap());
    let new: Uuid = sqlx::query_scalar("INSERT INTO finance.categories SELECT (jsonb_populate_record(c, jsonb_build_object('id', gen_random_uuid(), 'name', 'Nova'))).* FROM finance.categories c WHERE id = $1 RETURNING id")
        .bind(s.catalog.category(EntryGroup::Expense)).fetch_one(&pool).await.unwrap();
    let mut removal = pool.begin().await.unwrap();
    sqlx::query("UPDATE finance.categories SET deleted_at = now() WHERE id = $1")
        .bind(new)
        .execute(&mut *removal)
        .await
        .unwrap();
    let work = async {
        until_waiting(&pool).await;
        removal.commit().await.unwrap();
    };
    let body = with(
        s.body(),
        json!({ "category": new, "subcategory": null, "version": charge["version"] }),
    );
    let (sent, ()) = tokio::join!(s.send(&s.ana, "PUT", &uri, body), work);
    assert_eq!(sent.0, 409, "{}", sent.1);
}

#[sqlx::test(migrations = false)]
async fn who_loses_only_the_book_gets_no_notice_and_the_owner_does(pool: PgPool) {
    let s = Scene::new(&pool).await;
    let charge = s.register().await;
    let uri = format!("{}/{}", s.charges, charge["id"].as_str().unwrap());
    let titular = FinanceMember {
        is_owner: true,
        ..member(s.ana.user_id())
    };
    let members = Arc::new(InMemoryFinanceMembers::default());
    members.set(s.ana.workspace_id(), vec![titular, s.person.clone()]);
    let mailer = Arc::new(InMemoryChargeMailer::default());
    let notices = crate::infra::jobs::charge_notices(
        &FinanceContext::new(pool.clone(), members),
        mailer.clone(),
    );
    let noon = clock::next_business_day_start(clock::now()) - Duration::hours(12);
    let run = async |days: i64| {
        let request = SendChargeNoticesRequest {
            workspace_id: s.ana.workspace_id(),
            now: noon + Duration::days(days),
        };
        notices.handle(request).await.unwrap();
        mailer
            .sent()
            .iter()
            .map(|email| email.user_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(run(0).await, [s.bia.user_id()]);
    let removed = sqlx::query("DELETE FROM finance.book_access")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(removed.rows_affected(), 1);
    assert_eq!(run(1).await, [s.bia.user_id(), s.ana.user_id()]);
    let (_, seen) = s.send(&s.ana, "GET", &uri, json!({})).await;
    assert_eq!(seen["data"]["responsible"], Value::Null);
    let (_, noticed) = s
        .send(&s.bia, "GET", "/finance/charge-notices", json!({}))
        .await;
    assert_eq!(noticed["data"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn the_same_payment_sent_three_times_at_once_creates_one_expense(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let charge = scene.register().await;
    let uri = format!("{}/{}", scene.charges, charge["id"].as_str().unwrap());
    let pay = format!("{uri}/payments");
    let due_date = &charge["next_due_date"];
    let payment = json!({
        "due_date": due_date,
        "date": due_date,
        "amount": 14_000,
        "version": charge["version"],
        "action_id": Uuid::now_v7(),
    });
    let send = || scene.send(&scene.bia, "POST", &pay, payment.clone());
    let (one, two, three) = tokio::join!(send(), send(), send());
    for (status, body) in [&one, &two, &three] {
        assert_eq!((*status, &body["data"]), (201, &one.1["data"]), "{body}");
    }
    assert_eq!(one.1["data"]["paid_until"], *due_date);
    assert_eq!(send().await, one);

    let other = with(payment.clone(), json!({ "action_id": Uuid::now_v7() }));
    let (status, refused) = scene.send(&scene.bia, "POST", &pay, other).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("refused"))
    );
    let entries = "SELECT count(*) FROM finance.entries WHERE deleted_at IS NULL";
    let count: i64 = sqlx::query_scalar(entries).fetch_one(&pool).await.unwrap();
    assert_eq!(count, 1);

    let (_, found) = scene.send(&scene.bia, "GET", &uri, json!({})).await;
    let undo = format!("{pay}/{}", found["payments"][0]["id"].as_str().unwrap());
    let (status, _) = scene.send(&scene.bia, "DELETE", &undo, json!({})).await;
    assert_eq!(status, 200);
    let (status, undone) = send().await;
    assert_eq!(
        (status, &undone["error"]["code"]),
        (409, &json!("conflict"))
    );
    let count: i64 = sqlx::query_scalar(entries).fetch_one(&pool).await.unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test(migrations = false)]
async fn two_payments_of_the_same_due_date_at_once_say_that_it_was_paid(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let charge = scene.register().await;
    let pay = format!(
        "{}/{}/payments",
        scene.charges,
        charge["id"].as_str().unwrap()
    );
    let due_date = &charge["next_due_date"];
    let payment = json!({ "due_date": due_date, "date": due_date, "amount": 14_000 });
    let send = || scene.send(&scene.bia, "POST", &pay, payment.clone());
    let (one, two) = tokio::join!(send(), send());
    let (paid, refused) = if one.0 == 201 { (one, two) } else { (two, one) };
    assert_eq!(paid.0, 201, "{}", paid.1);
    assert_eq!(
        (refused.0, &refused.1["error"]["code"]),
        (409, &json!("refused"))
    );
}

#[sqlx::test(migrations = false)]
async fn a_marked_charge_enters_once_and_the_payment_settles_the_same_expense(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let marked = json!({
        "enters_on_due": true, "due_day": today().day(), "notice_day": today().day(), "paid_until": null,
    });
    let marked = with(scene.body(), marked);
    let (status, refused) = scene
        .send(&scene.bia, "POST", &scene.charges, marked.clone())
        .await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("enters_on_due"))
    );
    assert_eq!(charges(&pool).await, 0);
    let unmarked = scene.register().await;
    assert_eq!(unmarked["enters_on_due"], Value::Null);
    assert_eq!(unmarked["waiting"], Value::Null);

    let titular = FinanceMember {
        is_owner: true,
        ..member(scene.ana.user_id())
    };
    let members = Arc::new(InMemoryFinanceMembers::default());
    let workspace_id = scene.ana.workspace_id();
    members.set(workspace_id, vec![titular, scene.person.clone()]);
    let context = FinanceContext::new(pool.clone(), members).with_auto_charges(true);
    scene.app = crate::router(context.clone());
    let (status, charge) = scene.send(&scene.bia, "POST", &scene.charges, marked).await;
    assert_eq!(status, 201, "{charge}");
    assert_eq!(charge["data"]["enters_on_due"], true);

    let run = async || {
        let entering = crate::infra::jobs::charge_entering(&context);
        let request = EnterChargesRequest {
            workspace_id,
            today: today(),
        };
        entering.handle(request).await.unwrap();
    };
    tokio::join!(run(), run());
    let uri = format!(
        "{}/{}",
        scene.charges,
        charge["data"]["id"].as_str().unwrap()
    );
    let (_, found) = scene.send(&scene.bia, "GET", &uri, json!({})).await;
    let due_date = &found["data"]["next_due_date"];
    assert_eq!(*due_date, today().to_string());
    assert_eq!(found["data"]["waiting"], json!([due_date]));
    let recorded = async || -> Vec<(Uuid, String)> {
        sqlx::query_as("SELECT id, status FROM finance.entries WHERE deleted_at IS NULL")
            .fetch_all(&pool)
            .await
            .unwrap()
    };
    let waiting = recorded().await;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].1, "pending");

    let entry = format!(
        "{}/{}",
        scene.charges.replace("charges", "entries"),
        waiting[0].0
    );
    let removal = format!("{entry}?version=1&scope=one");
    let (status, _) = scene.send(&scene.bia, "DELETE", &removal, json!({})).await;
    assert_eq!(status, 409);

    let payment = json!({ "due_date": due_date, "date": due_date, "amount": 14_000 });
    let pay = format!("{uri}/payments");
    let (status, paid) = scene.send(&scene.bia, "POST", &pay, payment).await;
    assert_eq!(status, 201, "{paid}");
    assert_eq!(paid["data"]["waiting"], Value::Null);
    assert_eq!(recorded().await, [(waiting[0].0, "settled".to_string())]);
}
