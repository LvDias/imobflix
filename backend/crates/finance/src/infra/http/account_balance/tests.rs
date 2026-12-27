use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, clock};
use sqlx::PgPool;
use time::{Date, Duration};
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{Account, AccountData, Entry, EntryData};
use crate::enterprise::value_objects::{BookKind, EntryGroup, EntryStatus};
use crate::infra::database::PostgresEntryRepository;
use crate::test_support::{
    Catalog, actor, cents, grant, insert_book, insert_catalog, insert_invoice_payment,
    insert_transfer, member, migrated, owner,
};

struct Scene {
    app: Router,
    pool: PgPool,
    ana: Actor,
    bia: Actor,
    company: Catalog,
    personal: Catalog,
    savings: Uuid,
    today: Date,
}

impl Scene {
    async fn new(pool: PgPool) -> Self {
        migrated(&pool).await;
        let ana = owner(Uuid::now_v7());
        let workspace_id = ana.workspace_id();
        let bia = actor(workspace_id, &["finance:access"]);
        let members = Arc::new(InMemoryFinanceMembers::default());
        let invited = member(bia.user_id());
        members.set(workspace_id, vec![invited.clone()]);
        let book = insert_book(&pool, workspace_id, "Empresa", BookKind::Business).await;
        grant(&pool, &book, invited.id).await;
        let mut company = Catalog::for_book(workspace_id, book.id());
        let data = AccountData {
            name: "Poupança".into(),
            bank: None,
            last_digits: None,
        };
        let savings = Account::new(workspace_id, book.id(), data).unwrap();
        let savings_id = savings.id();
        company.book.accounts.push(savings);
        insert_catalog(&pool, &company.book).await.unwrap();
        let context = FinanceContext::new(pool.clone(), members).with_account_balances(true);
        Self {
            app: crate::router(context),
            personal: Catalog::stored(&pool, workspace_id).await,
            company,
            savings: savings_id,
            pool,
            ana,
            bia,
            today: clock::business_date(clock::now()),
        }
    }

    fn day(&self, days: i64) -> Date {
        self.today + Duration::days(days)
    }

    fn book(&self) -> String {
        format!("/finance/books/{}", self.company.book.book_id)
    }

    fn balance_of(&self, account: Uuid, days: i64) -> String {
        let day = self.day(days);
        format!("{}/accounts/{account}/balances/{day}", self.book())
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

    async fn done(&self, method: &str, uri: &str, body: Value) -> Value {
        let (status, body) = self.send(&self.ana, method, uri, body).await;
        assert!((200..300).contains(&status), "{method} {uri} {body}");
        body["data"].clone()
    }

    async fn type_balance(&self, account: Uuid, days: i64, amount: i64) {
        let body = json!({ "amount": amount, "version": null });
        self.done("PUT", &self.balance_of(account, days), body)
            .await;
    }

    async fn store(&self, catalog: &Catalog, data: EntryData) -> Entry {
        let entry = Entry::new(&catalog.book, data).unwrap();
        let batch = EntryBatch::new(&self.ana).create([entry.clone()]);
        let entries = PostgresEntryRepository::new(self.pool.clone());
        entries.save(&batch).await.unwrap();
        entry
    }

    async fn settled(
        &self,
        group: EntryGroup,
        days: i64,
        amount: i64,
        account_id: Option<Uuid>,
    ) -> Entry {
        let data = EntryData {
            date: self.day(days),
            amount: cents(amount),
            status: EntryStatus::Settled,
            account_id,
            ..self.company.entry(group)
        };
        self.store(&self.company, data).await
    }

    async fn accounts(&self) -> Vec<Value> {
        let uri = format!("{}/account-balances", self.book());
        let listed = self.done("GET", &uri, Value::Null).await;
        listed.as_array().unwrap().clone()
    }

    async fn check(&self, who: &Actor, days: i64, amount: i64) -> Value {
        let (account, day) = (self.company.account, self.day(days));
        let uri = format!(
            "{}/accounts/{account}/balance-check?date={day}&amount={amount}",
            self.book()
        );
        let (status, body) = self.send(who, "GET", &uri, Value::Null).await;
        assert_eq!(status, 200, "{body}");
        body["data"].clone()
    }

    async fn count(&self, query: &'static str) -> i64 {
        sqlx::query_scalar(query)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

fn found(check: &Value) -> Vec<(String, String, bool, bool)> {
    let entries = check["entries"].as_array().unwrap().iter();
    entries
        .map(|entry| {
            (
                entry["entry"]["id"].as_str().unwrap().into(),
                entry["reason"].as_str().unwrap().into(),
                entry["matches_difference"].as_bool().unwrap(),
                entry["is_removed"].as_bool().unwrap(),
            )
        })
        .collect()
}

#[sqlx::test(migrations = false)]
async fn the_balance_starts_at_the_bank_and_counts_only_what_was_settled_after_it(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let account = scene.company.account;
    let names: Vec<_> = scene
        .accounts()
        .await
        .iter()
        .map(|found| (found["account"]["name"].clone(), found["current"].clone()))
        .collect();
    assert_eq!(
        names,
        [
            (json!("Conta"), Value::Null),
            (json!("Poupança"), Value::Null)
        ]
    );

    scene.type_balance(account, -10, -1_000).await;
    scene.type_balance(scene.savings, -3, 0).await;
    for (group, days, amount, account_id) in [
        (EntryGroup::Income, -10, 900_000, Some(account)),
        (EntryGroup::Income, -9, 50_000, Some(account)),
        (EntryGroup::Redemption, -4, 100, Some(account)),
        (EntryGroup::Contribution, -4, 10, Some(account)),
        (EntryGroup::Expense, 0, 7_000, Some(account)),
        (EntryGroup::Investment, -4, 200, Some(account)),
        (EntryGroup::Withdrawal, -4, 20, Some(account)),
        (EntryGroup::Income, 1, 800_000, Some(account)),
        (EntryGroup::Income, -4, 700_000, None),
        (EntryGroup::Income, -4, 600_000, Some(scene.savings)),
    ] {
        scene.settled(group, days, amount, account_id).await;
    }
    for status in [EntryStatus::Pending, EntryStatus::Cancelled] {
        let data = EntryData {
            date: scene.day(-4),
            status,
            account_id: Some(account),
            ..scene.company.entry(EntryGroup::Income)
        };
        scene.store(&scene.company, data).await;
    }
    let card = &scene.company.book.cards[0];
    let paid = insert_invoice_payment(&scene.pool, card, account, scene.day(-2)).await;
    for (days, amount) in [(-40, 3_000), (-5, 400)] {
        let data = EntryData {
            date: scene.day(days),
            amount: cents(amount),
            status: EntryStatus::Settled,
            invoice_payment_id: Some(paid),
            ..scene.company.card_entry()
        };
        scene.store(&scene.company, data).await;
    }
    let bought = EntryData {
        date: scene.day(-1),
        ..scene.company.card_entry()
    };
    scene.store(&scene.company, bought).await;
    let moved = json!({
        "action_id": Uuid::now_v7(), "sender": account, "receiver": scene.savings,
        "date": scene.today.to_string(), "amount": 5_000,
    });
    let moves = format!("{}/account-moves", scene.book());
    scene.done("POST", &moves, moved).await;

    let after = scene.accounts().await;
    assert_eq!(
        after[0]["current"],
        -1_000 + 50_110 - 7_220 - 3_400 - 5_000,
        "{after:?}"
    );
    assert_eq!(after[1]["current"], 5_000);
    assert_eq!(after[0]["changed_before"], 1);

    let check = scene.check(&scene.ana, 0, 33_490).await;
    for (part, expected) in [
        ("expected", 33_490),
        ("difference", 0),
        ("entries_in", 50_110),
        ("entries_out", 7_220),
        ("invoices", 3_400),
        ("moves_in", 0),
        ("moves_out", 5_000),
        ("entries_total", 0),
    ] {
        assert_eq!(check[part], expected, "{part}");
    }
    assert_eq!(check["base"]["amount"], -1_000);
}

#[sqlx::test(migrations = false)]
async fn a_balance_is_typed_changed_and_removed_with_its_version(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let account = scene.company.account;
    let uri = scene.balance_of(account, 0);
    for (amount, version, expected) in [
        (1_000, None, Ok(1)),
        (1_000, None, Ok(1)),
        (2_000, None, Err(422)),
        (2_000, Some(2), Err(409)),
        (-2_000, Some(1), Ok(2)),
        (3_000, Some(1), Err(409)),
        (-2_000, Some(1), Err(409)),
        (-2_000, None, Ok(2)),
    ] {
        let body = json!({ "amount": amount, "version": version });
        let (status, answer) = scene.send(&scene.ana, "PUT", &uri, body).await;
        let version = answer["data"]["version"].as_i64();
        assert_eq!(version.ok_or(status), expected, "{amount} {answer}");
    }
    assert_eq!(
        scene.count("SELECT count(*) FROM kernel.outbox").await,
        2,
        "a repeated or refused balance is not audited"
    );
    assert_eq!(scene.accounts().await[0]["current"], -2_000);

    let body = json!({ "amount": 1, "version": null });
    let tomorrow = scene.balance_of(account, 1);
    let too_much = json!({ "amount": 100_000_000_000_i64, "version": null });
    let another_book = scene.balance_of(scene.personal.account, 0);
    let no_day = format!("{}/accounts/{account}/balances/2026-02-30", scene.book());
    for (uri, body, status) in [
        (&tomorrow, &body, 422),
        (&uri, &too_much, 422),
        (&no_day, &body, 422),
        (&another_book, &body, 404),
    ] {
        let answer = scene.send(&scene.ana, "PUT", uri, body.clone()).await;
        assert_eq!(answer.0, status, "{uri} {}", answer.1);
    }

    let remove = |version| format!("{uri}?version={version}");
    let stale = scene
        .send(&scene.ana, "DELETE", &remove(1), Value::Null)
        .await;
    assert_eq!(stale.0, 409);
    scene.done("DELETE", &remove(2), Value::Null).await;
    assert_eq!(scene.accounts().await[0]["current"], Value::Null);
    let again = scene.done("PUT", &uri, body.clone()).await;
    assert_eq!(again["version"], 3, "a screen opened before still gets 409");

    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(account)
        .execute(&scene.pool)
        .await
        .unwrap();
    let removed = scene.send(&scene.ana, "PUT", &uri, body).await;
    assert_eq!(removed.0, 404);
    assert_eq!(scene.accounts().await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn checking_points_at_what_may_explain_the_difference_and_writes_nothing(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let account = Some(scene.company.account);
    scene
        .settled(EntryGroup::Expense, -30, 1_500, account)
        .await;
    scene
        .type_balance(scene.company.account, -10, 100_000)
        .await;
    let without_account = scene.settled(EntryGroup::Expense, -5, 1_500, None).await;
    let without_account_before = scene.settled(EntryGroup::Expense, -11, 1_500, None).await;
    let repeated = scene.settled(EntryGroup::Income, -4, 1_500, account).await;
    scene.settled(EntryGroup::Expense, -4, 1_500, account).await;
    scene.settled(EntryGroup::Income, -4, 9_999, account).await;
    let elsewhere = Some(scene.savings);
    scene
        .settled(EntryGroup::Expense, -4, 1_500, elsewhere)
        .await;
    let pending = |days, account_id| EntryData {
        date: scene.day(days),
        account_id,
        ..scene.company.entry(EntryGroup::Expense)
    };
    let old = scene.store(&scene.company, pending(-20, account)).await;
    let loose = scene.store(&scene.company, pending(-1, None)).await;
    let late = scene.settled(EntryGroup::Income, -10, 70, account).await;
    let entries = PostgresEntryRepository::new(scene.pool.clone());
    let batch = EntryBatch::new(&scene.ana).remove(late.clone());
    entries.save(&batch).await.unwrap();
    let recorded = scene.settled(EntryGroup::Income, -12, 80, account).await;

    let before = scene.count("SELECT count(*) FROM kernel.outbox").await;
    let check = scene.check(&scene.ana, 0, 108_499).await;
    assert_eq!(check["expected"], 109_999);
    assert_eq!(check["difference"], -1_500);
    let row = |entry: &Entry, reason: &str, matches: bool| {
        (entry.id().to_string(), reason.to_string(), matches, false)
    };
    assert_eq!(
        found(&check),
        [
            row(&repeated, "same_amount", true),
            row(&without_account, "without_account", true),
            row(&loose, "pending", false),
            row(&old, "pending", false),
            row(&recorded, "changed_before", false),
        ],
        "{} was recorded and removed after the balance, and {} is older than it",
        late.id(),
        without_account_before.id()
    );
    assert_eq!(check["entries_total"], 5);
    assert_eq!(
        before,
        scene.count("SELECT count(*) FROM kernel.outbox").await
    );

    let day = scene.day(-10);
    let uri = format!(
        "{}/accounts/{}/balance-check?date={day}&amount=1",
        scene.book(),
        scene.company.account
    );
    let (status, answer) = scene.send(&scene.ana, "GET", &uri, Value::Null).await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("date")));
}

#[sqlx::test(migrations = false)]
async fn an_entry_removed_or_changed_behind_the_balance_is_told_and_does_not_move_it(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let account = Some(scene.company.account);
    let removed = scene.settled(EntryGroup::Income, -20, 500, account).await;
    let changed = scene.settled(EntryGroup::Income, -15, 600, account).await;
    scene.type_balance(scene.company.account, -10, 1_000).await;
    assert_eq!(scene.accounts().await[0]["changed_before"], 0);

    let entries = PostgresEntryRepository::new(scene.pool.clone());
    let data = EntryData {
        amount: cents(650),
        ..changed.data().clone()
    };
    let after = changed.changed(&scene.company.book, 1, data).unwrap();
    let batch = EntryBatch::new(&scene.ana)
        .remove(removed.clone())
        .update(changed.clone(), after);
    entries.save(&batch).await.unwrap();

    let listed = scene.accounts().await;
    assert_eq!(listed[0]["current"], 1_000);
    assert_eq!(listed[0]["changed_before"], 2);
    let check = scene.check(&scene.ana, 0, 1).await;
    let expected = [(&changed, false), (&removed, true)].map(|(entry, is_removed)| {
        let id = entry.id().to_string();
        (id, "changed_before".to_string(), false, is_removed)
    });
    assert_eq!(found(&check), expected);
}

#[sqlx::test(migrations = false)]
async fn only_what_touches_the_money_of_the_account_counts_as_changed_behind_it(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let account = scene.company.account;
    let kept = scene
        .settled(EntryGroup::Income, -15, 600, Some(account))
        .await;
    let waiting = EntryData {
        date: scene.day(-15),
        account_id: Some(account),
        ..scene.company.entry(EntryGroup::Expense)
    };
    let removed = scene.store(&scene.company, waiting.clone()).await;
    let settled = scene.store(&scene.company, waiting).await;
    scene.type_balance(account, -10, 1_000).await;

    let entries = PostgresEntryRepository::new(scene.pool.clone());
    let changed = |entry: &Entry, data: EntryData| {
        let after = entry.changed(&scene.company.book, 1, data).unwrap();
        (entry.clone(), after)
    };
    let noted = EntryData {
        note: Some("Outra nota".into()),
        ..kept.data().clone()
    };
    let (before, after) = changed(&kept, noted);
    let batch = EntryBatch::new(&scene.ana)
        .remove(removed)
        .update(before, after);
    entries.save(&batch).await.unwrap();
    assert_eq!(scene.accounts().await[0]["changed_before"], 0);

    let data = EntryData {
        status: EntryStatus::Settled,
        ..settled.data().clone()
    };
    let (before, after) = changed(&settled, data);
    let batch = EntryBatch::new(&scene.ana).update(before, after);
    entries.save(&batch).await.unwrap();
    assert_eq!(scene.accounts().await[0]["changed_before"], 1);
}

#[sqlx::test(migrations = false)]
async fn a_day_older_than_the_ones_listed_is_refused_on_the_day(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let account = scene.company.account;
    for days in -13..0 {
        scene.type_balance(account, days, 1_000).await;
    }
    let listed = scene.accounts().await;
    assert_eq!(listed[0]["balances"].as_array().unwrap().len(), 12);
    let body = json!({ "amount": 5, "version": null });
    let oldest = scene.balance_of(account, -13);
    let (status, answer) = scene.send(&scene.ana, "PUT", &oldest, body).await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("date")));
}

#[sqlx::test(migrations = false)]
async fn two_first_balances_at_the_same_time_save_one(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let uri = scene.balance_of(scene.company.account, 0);
    let first = |amount: i64| {
        let body = json!({ "amount": amount, "version": null });
        scene.send(&scene.ana, "PUT", &uri, body)
    };
    let answers = tokio::join!(first(1_000), first(2_000));
    let mut statuses = [answers.0.0, answers.1.0];
    statuses.sort_unstable();
    assert_eq!(statuses[0], 200);
    assert!([409, 422].contains(&statuses[1]), "{answers:?}");
    for table in [
        "SELECT count(*) FROM finance.account_balances",
        "SELECT count(*) FROM kernel.outbox",
    ] {
        assert_eq!(scene.count(table).await, 1, "{table}");
    }
}

#[sqlx::test(migrations = false)]
async fn typing_the_same_balance_again_with_its_version_puts_the_notice_out(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let account = scene.company.account;
    scene.type_balance(account, 0, 1_000).await;
    scene
        .settled(EntryGroup::Expense, 0, 300, Some(account))
        .await;
    let audited = "SELECT count(*) FROM kernel.outbox";
    let before = scene.count(audited).await;
    scene.type_balance(account, 0, 1_000).await;
    assert_eq!(scene.accounts().await[0]["changed_before"], 1);
    assert_eq!(scene.count(audited).await, before);

    let uri = scene.balance_of(account, 0);
    let body = json!({ "amount": 1_000, "version": 1 });
    assert_eq!(scene.done("PUT", &uri, body).await["version"], 2);
    let found = scene.accounts().await;
    assert_eq!(
        (&found[0]["current"], &found[0]["changed_before"]),
        (&json!(1_000), &json!(0))
    );
    assert_eq!(scene.count(audited).await, before + 1);
}

#[sqlx::test(migrations = false)]
async fn an_invoice_or_a_movement_behind_the_balance_is_told_too(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (account, savings) = (scene.company.account, scene.savings);
    let uri = format!("{}/account-moves", scene.book());
    let moved = async |days: i64| {
        let body = json!({
            "action_id": Uuid::now_v7(), "sender": account, "receiver": savings,
            "date": scene.day(days).to_string(), "amount": 300,
        });
        let made = scene.done("POST", &uri, body).await;
        format!("{uri}/{}", made["id"].as_str().unwrap())
    };
    let known = moved(-10).await;
    scene.type_balance(account, -10, 1_000).await;
    let told = async || {
        let found = scene.accounts().await;
        (
            found[0]["current"].clone(),
            found[0]["changed_before"].clone(),
        )
    };
    assert_eq!(told().await, (json!(1_000), json!(0)));
    let late = moved(-10).await;
    assert_eq!(told().await, (json!(1_000), json!(1)));
    let card = &scene.company.book.cards[0];
    insert_invoice_payment(&scene.pool, card, account, scene.day(-12)).await;
    assert_eq!(told().await, (json!(1_000), json!(2)));
    scene.done("DELETE", &late, Value::Null).await;
    assert_eq!(told().await, (json!(1_000), json!(1)), "as if never made");
    scene.done("DELETE", &known, Value::Null).await;
    assert_eq!(told().await, (json!(1_000), json!(2)));
    moved(-9).await;
    assert_eq!(told().await, (json!(700), json!(2)));
}

#[sqlx::test(migrations = false)]
async fn a_movement_between_accounts_is_no_entry_and_keeps_the_book(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let uri = format!("{}/account-moves", scene.book());
    let body = |sender: Uuid, receiver: Uuid, days: i64| {
        json!({
            "action_id": Uuid::now_v7(), "sender": sender, "receiver": receiver,
            "date": scene.day(days).to_string(), "amount": 300,
        })
    };
    let (account, savings) = (scene.company.account, scene.savings);
    for (body, field) in [
        (body(account, account, 0), "receiver"),
        (body(account, scene.personal.account, 0), "receiver"),
        (body(scene.personal.account, savings, 0), "sender"),
        (body(account, savings, 1), "date"),
    ] {
        let (status, answer) = scene.send(&scene.ana, "POST", &uri, body).await;
        assert_eq!((status, &answer["error"]["field"]), (422, &json!(field)));
    }

    let new = body(account, savings, -1);
    let made = scene.done("POST", &uri, new.clone()).await;
    assert_eq!(made["sender"]["name"], "Conta");
    assert_eq!(made["receiver"]["name"], "Poupança");
    assert_eq!(scene.done("POST", &uri, new.clone()).await, made);
    let (_, listed) = scene.send(&scene.ana, "GET", &uri, Value::Null).await;
    assert_eq!(listed["data"], json!([made]));
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(
        scene.count("SELECT count(*) FROM finance.entries").await,
        0,
        "criterion 31 of phase 3"
    );
    let book = scene.book();
    let (status, answer) = scene.send(&scene.ana, "DELETE", &book, Value::Null).await;
    assert_eq!(status, 409, "{answer}");

    let one = format!("{uri}/{}", made["id"].as_str().unwrap());
    assert_eq!(scene.done("DELETE", &one, Value::Null).await, made);
    for (method, uri, body) in [("DELETE", &one, Value::Null), ("POST", &uri, new)] {
        let answer = scene.send(&scene.ana, method, uri, body).await;
        assert_eq!(answer.0, 404, "{method}");
    }
    scene.type_balance(account, 0, 5).await;
    let removed = scene.send(&scene.ana, "DELETE", &book, Value::Null).await;
    assert!((200..300).contains(&removed.0), "{}", removed.1);
}

#[sqlx::test(migrations = false)]
async fn a_shared_book_never_tells_about_the_one_that_is_not(pool: PgPool) {
    let scene = Scene::new(pool).await;
    scene.type_balance(scene.company.account, -5, 0).await;
    let transfer_id = Some(insert_transfer(&scene.pool, scene.ana.workspace_id()).await);
    let side = |catalog: &Catalog, group| EntryData {
        date: scene.today,
        description: "Segredo do livro pessoal".into(),
        transfer_id,
        ..catalog.entry(group)
    };
    let sent = side(&scene.company, EntryGroup::Withdrawal);
    scene.store(&scene.company, sent).await;
    let received = side(&scene.personal, EntryGroup::Income);
    scene.store(&scene.personal, received).await;
    for (who, description, is_hidden) in [
        (&scene.ana, "Segredo do livro pessoal", false),
        (&scene.bia, "Transferência com outro livro", true),
    ] {
        let check = scene.check(who, 0, -10_000).await;
        let entry = &check["entries"][0]["entry"];
        assert_eq!(entry["description"], description);
        assert_eq!(entry["has_hidden_side"], is_hidden);
        assert_eq!(entry["transfer_id"].is_null(), is_hidden);
    }

    let personal = format!("/finance/books/{}", scene.personal.book.book_id);
    let stranger = owner(Uuid::now_v7());
    let without_finance = actor(scene.ana.workspace_id(), &["finance:manage"]);
    let account = scene.personal.account;
    let check = format!("accounts/{account}/balance-check?date=2026-01-10&amount=1");
    let day = format!("accounts/{account}/balances/2026-01-10");
    let removal = format!("{day}?version=1");
    let one = format!("account-moves/{}", Uuid::now_v7());
    let moved = json!({
        "action_id": Uuid::now_v7(), "sender": account, "receiver": account,
        "date": "2026-01-10", "amount": 1,
    });
    for (method, path, body) in [
        ("GET", "account-balances", Value::Null),
        ("GET", check.as_str(), Value::Null),
        ("PUT", day.as_str(), json!({ "amount": 1, "version": null })),
        ("DELETE", removal.as_str(), Value::Null),
        ("GET", "account-moves", Value::Null),
        ("POST", "account-moves", moved),
        ("DELETE", one.as_str(), Value::Null),
    ] {
        let uri = format!("{personal}/{path}");
        for (who, expected) in [(&scene.bia, 404), (&stranger, 404), (&without_finance, 403)] {
            let answer = scene.send(who, method, &uri, body.clone()).await;
            assert_eq!(answer.0, expected, "{method} {path}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_totals_of_the_book_do_not_know_the_balances_of_the_accounts(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (year, month) = (scene.today.year(), u8::from(scene.today.month()));
    scene
        .settled(EntryGroup::Income, 0, 700, Some(scene.company.account))
        .await;
    // Resumo, Saldo acumulado with Fluxo de caixa, net worth, and the list.
    let totals = async || {
        let mut read = Vec::new();
        for path in [
            format!("summary?year={year}&month={month}"),
            format!("cash-flow?year={year}"),
            "net-worth".into(),
            "opening-balances".into(),
            format!("entries?year={year}"),
        ] {
            let uri = format!("{}/{path}", scene.book());
            read.push(scene.done("GET", &uri, Value::Null).await);
        }
        read
    };
    let before = totals().await;
    assert_eq!(
        before[1]["year"]["accumulated"]["counted"], 700,
        "{}",
        before[1]
    );
    scene.type_balance(scene.company.account, 0, 999_999).await;
    let moved = json!({
        "action_id": Uuid::now_v7(), "sender": scene.company.account, "receiver": scene.savings,
        "date": scene.today.to_string(), "amount": 300,
    });
    let moves = format!("{}/account-moves", scene.book());
    scene.done("POST", &moves, moved).await;
    assert_eq!(totals().await, before);
}

#[tokio::test]
async fn switched_off_none_of_the_routes_exists() {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://nobody@127.0.0.1:1/none")
        .unwrap();
    let context = FinanceContext::new(pool, Arc::new(InMemoryFinanceMembers::default()));
    let app = crate::router(context).layer(Extension(owner(Uuid::now_v7())));
    let documented = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let mut tried = 0;
    for (path, operations) in documented["paths"].as_object().unwrap() {
        let day = path.replace("{date}", "2026-01-10");
        let uri = ["{book_id}", "{id}"]
            .iter()
            .fold(day, |uri, id| uri.replace(id, &Uuid::now_v7().to_string()));
        for method in operations.as_object().unwrap().keys() {
            let request = Request::builder()
                .method(method.to_uppercase().as_str())
                .uri(&uri)
                .body(Body::empty())
                .unwrap();
            let answer = app.clone().oneshot(request).await.unwrap();
            assert_eq!(answer.status(), 404, "{method} {path}");
            tried += 1;
        }
    }
    assert_eq!(tried, 7);
}
