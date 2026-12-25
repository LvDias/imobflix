use super::property_owners::takes_the_role;
use super::*;

/// Every route of the months, with what it takes.
fn requests() -> Vec<(&'static str, String, Value)> {
    let id = Uuid::now_v7;
    let rental = format!("/api/properties/{}/rentals/{}", id(), id());
    let month = format!("{rental}/months/2027-01");
    let versions = json!({ "rental_version": 1, "month_version": 0 });
    let query = "rental_version=1&month_version=1";
    let amounts = with(
        &versions,
        json!({ "action_id": id(), "rent_cents": 250_000, "condominium_fee_cents": null,
            "property_tax_cents": null, "fee_cents": 25_000 }),
    );
    let control = json!({ "rental_version": 1, "first_month": "2027-01",
        "charged_month": "previous", "condominium_fee": "with_rent", "property_tax": null });
    let mut requests = vec![
        ("GET", format!("{rental}/month-control"), Value::Null),
        ("GET", format!("{rental}/months"), Value::Null),
        ("GET", month.clone(), Value::Null),
        ("GET", format!("{month}/changes"), Value::Null),
        (
            "GET",
            "/api/properties/rental-months?filter=to_transfer".into(),
            Value::Null,
        ),
        (
            "GET",
            "/api/properties/rental-months/summary?due_month=2027-02".into(),
            Value::Null,
        ),
        (
            "GET",
            "/api/properties/rental-month-notices?kind=late".into(),
            Value::Null,
        ),
        ("PUT", format!("{rental}/month-control"), control),
        ("PUT", format!("{month}/amounts"), amounts.clone()),
        ("POST", format!("{month}/contract-amounts"), amounts),
        ("POST", format!("{month}/dismissal"), versions),
        ("DELETE", format!("{month}/dismissal?{query}"), Value::Null),
        (
            "DELETE",
            format!("{month}/records/{}?{query}", id()),
            Value::Null,
        ),
    ];
    for record in [
        json!({ "kind": "receipt", "late_charges_cents": 100 }),
        json!({ "kind": "return" }),
        json!({ "kind": "deduction", "reason": "brokerage", "confirms_advance": true }),
        json!({ "kind": "transfer", "contact_id": id() }),
        json!({ "kind": "fee", "fee_kind": "administration" }),
    ] {
        requests.push(("POST", format!("{month}/records"), recorded(&record)));
    }
    requests
}

fn with(one: &Value, other: Value) -> Value {
    let mut all = one.as_object().unwrap().clone();
    all.extend(other.as_object().unwrap().clone());
    Value::Object(all)
}

fn recorded(record: &Value) -> Value {
    let record = with(record, json!({ "on": "2027-02-10", "amount_cents": 1 }));
    json!({ "action_id": Uuid::now_v7(), "rental_version": 1, "month_version": 0,
        "record": record })
}

#[sqlx::test(migrations = false)]
async fn each_role_reaches_the_months_as_the_files_of_customers(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (owner, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    takes_the_role(&pool, &bia, &owner, "assistant").await;
    let session = bia.sign_in(&router).await;
    for (role, expected) in [
        ("assistant", 403),
        ("finance", 403),
        // Nothing is stored yet.
        ("broker", 404),
        ("admin", 404),
    ] {
        takes_the_role(&pool, &bia, &owner, role).await;
        for (method, uri, body) in requests() {
            let (status, answer) = call(&router, &session, method, &uri, body).await;
            assert_eq!(status, expected, "{role} {method} {uri} {answer}");
        }
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_month_that_is_none_and_a_field_of_another_kind_are_refused(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let rental = format!("/api/properties/{0}/rentals/{0}/months", Uuid::now_v7());
    let uri = format!("{rental}/2027-01/records");
    for record in [
        json!({ "kind": "receipt", "contact_id": Uuid::now_v7() }),
        json!({ "kind": "transfer" }),
        json!({ "kind": "fee", "fee_kind": "administration", "confirms_advance": true }),
        json!({ "kind": "deposit" }),
    ] {
        let (status, answer) = call(&router, &session, "POST", &uri, recorded(&record)).await;
        assert_eq!(status, 422, "{record} {answer}");
    }
    let valid = recorded(&json!({ "kind": "return" }));
    let uri = format!("{rental}/2027-13/records");
    assert_eq!(call(&router, &session, "POST", &uri, valid).await.0, 404);
}
