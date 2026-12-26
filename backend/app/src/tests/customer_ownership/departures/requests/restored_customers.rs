use super::on_leaving::{Before, Left};
use super::*;

const WAITS: &str = "Há um pedido para apagar dados deste cliente, feito na imobiliária de onde ele veio, sem resposta. Quem trouxe o cliente responde na página da saída.";
const ASKED: &str = "Houve um pedido para apagar os dados deste cliente na imobiliária de onde ele veio. Não dá para restaurar.";

/// The customer arrives in the individual account of Bia, who removes them there.
async fn arrived_and_removed(asked: &Asked) -> String {
    let bia = &asked.people[1];
    asked.copy().await;
    asked.open_account(bia).await;
    asked.arrive().await;
    let there = text(
        &asked.pool,
        "SELECT string_agg(contact_id::text, ' ') FROM customers.arrivals",
    )
    .await;
    remove(asked).await;
    format!("/api/contacts/{there}")
}

/// As who removes the deal first: a customer with one is not removed.
async fn remove(asked: &Asked) {
    for sql in [
        "UPDATE customers.deals SET deleted_at = now() \
         WHERE workspace_id = (SELECT workspace_id FROM customers.arrivals)",
        "UPDATE customers.contacts SET deleted_at = now() \
         WHERE id = (SELECT contact_id FROM customers.arrivals)",
    ] {
        sqlx::query(sql).execute(&asked.pool).await.unwrap();
    }
}

async fn restore(asked: &Asked, uri: &str) -> (u16, Value) {
    let of_bia = asked.people[1].sign_in(&asked.router).await;
    let uri = format!("{uri}/restoration");
    let (status, answer) = call(&asked.router, &of_bia, "POST", &uri, Value::Null).await;
    (status, answer["error"]["message"].clone())
}

#[sqlx::test(migrations = false)]
async fn an_open_request_of_the_agency_keeps_the_copy_removed_until_it_is_answered(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let correction = json!({ "kind": "correction", "note": "O telefone" });
    let uri = asked.found(CPFS[0]).await;
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, correction).await;
    assert_eq!(status, 204, "{answer}");
    let there = arrived_and_removed(&asked).await;
    assert_eq!(restore(&asked, &there).await.0, 204, "a correction");

    remove(&asked).await;
    sqlx::query("DELETE FROM customers.departure_requests")
        .execute(&asked.pool)
        .await
        .unwrap();
    asked.ask_to_erase(CPFS[0]).await;
    assert_eq!(restore(&asked, &there).await, (409, json!(WAITS)));
    // The agency already lost its copy, and nothing changes here.
    asked.settle(20).await;
    assert_eq!(restore(&asked, &there).await, (409, json!(WAITS)));

    let contest = json!({ "answer": "contested", "reason": "Ainda atendo" });
    let (status, answer) = asked.answer(&asked.people[1], contest).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(restore(&asked, &there).await.0, 204);
}

#[sqlx::test(migrations = false)]
async fn an_open_request_about_one_item_also_waits_for_the_answer(pool: PgPool) {
    let before = Before {
        block: Some("profession"),
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let there = arrived_and_removed(&left.asked).await;
    assert_eq!(restore(&left.asked, &there).await, (409, json!(WAITS)));
    let done = json!({ "answer": "done", "current_password": PASSWORD, "saw_arrival": true });
    let (status, answer) = left.asked.answer(left.bia(), done).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(restore(&left.asked, &there).await.0, 204);
}

/// The customer was held, Bia contested, and the agency never sent the document.
async fn arrived_after_a_request_without_the_document(
    pool: PgPool,
    block: Option<&'static str>,
) -> (Left, String) {
    let before = Before {
        is_held: true,
        block,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let contest = json!({ "answer": "contested", "reason": "Ainda atendo", "saw_document": false });
    let (status, answer) = left.asked.answer(left.bia(), contest).await;
    assert_eq!(status, 200, "{answer}");
    left.agency_settles(11).await;
    assert_eq!(left.status().await, "fallen");
    assert_eq!(left.release().await.0, 204);
    let there = arrived_and_removed(&left.asked).await;
    (left, there)
}

#[sqlx::test(migrations = false)]
async fn one_item_that_ended_without_the_document_lets_the_copy_come_back(pool: PgPool) {
    let block = Some("profession");
    let (left, there) = arrived_after_a_request_without_the_document(pool, block).await;
    assert_eq!(restore(&left.asked, &there).await.0, 204);
}

#[sqlx::test(migrations = false)]
async fn a_request_that_ended_in_the_agency_without_the_document_keeps_the_copy_removed(
    pool: PgPool,
) {
    let (left, there) = arrived_after_a_request_without_the_document(pool, None).await;
    let asked = &left.asked;
    assert_eq!(restore(asked, &there).await, (409, json!(ASKED)));

    // Also when they were merged into another record of the same account.
    let of_bia = left.bia().sign_in(&asked.router).await;
    let other = json!({ "name": "Cliente Inventada", "whatsapp": "62911112222" });
    let other = create(&asked.router, &of_bia, "/api/contacts", other).await;
    for sql in [
        "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
        "UPDATE customers.contacts SET merged_into_id = $1 \
         WHERE id = (SELECT contact_id FROM customers.arrivals)",
    ] {
        let merge = sqlx::query(sql).bind(other);
        merge.execute(&asked.pool).await.unwrap();
    }
    let kept = format!("/api/contacts/{other}");
    assert_eq!(restore(asked, &kept).await, (409, json!(ASKED)));
}

#[sqlx::test(migrations = false)]
async fn a_request_that_the_agency_gave_up_lets_the_copy_come_back(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    let uri = format!("/api/erasure-requests/{}/cancel", left.request);
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, Value::Null).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(left.release().await.0, 204);
    let there = arrived_and_removed(asked).await;
    assert_eq!(restore(asked, &there).await.0, 204);
}
