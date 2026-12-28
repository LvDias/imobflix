use super::customer_ownership::register;
use super::properties::configured;
use super::site_forms::{Visit, create_form, visitor};
use super::*;

const SALE: [&str; 7] = [
    "Novo",
    "Em contato",
    "Visita",
    "Proposta",
    "Documentação",
    "Fechado",
    "Perdido",
];
const RENT: [&str; 8] = [
    "Novo",
    "Em contato",
    "Visita",
    "Proposta",
    "Análise cadastral",
    "Contrato",
    "Alugado",
    "Perdido",
];

fn with_rent(app: &PgPool, rent_funnel_enabled: bool) -> Router {
    let config = AuthConfig {
        rent_funnel_enabled,
        ..auth_config()
    };
    configured(app, config)
}

async fn stages(router: &Router, session: &str) -> Vec<Value> {
    let (status, answer) = get_as(router, session, "/api/stages").await;
    assert_eq!(status, 200, "{answer}");
    answer["data"].as_array().unwrap().clone()
}

fn names(stages: &[Value]) -> Vec<&str> {
    stages
        .iter()
        .map(|stage| stage["name"].as_str().unwrap())
        .collect()
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn off_and_never_used_nothing_of_it_exists(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let off = with_rent(&app, false);
    let session = Person::ana(&pool).await.sign_in(&off).await;

    let (_, me) = get_as(&off, &session, "/api/me").await;
    assert_eq!(me["data"].get("rent_funnel_enabled"), None);
    let list = stages(&off, &session).await;
    assert_eq!(names(&list), SALE);
    assert!(list.iter().all(|stage| stage.get("funnel").is_none()));
    let (status, refused) = get_as(&off, &session, "/api/deals/board?funnel=rent").await;
    assert_eq!(status, 422);
    assert_eq!(refused["error"]["field"], "funnel");
    let stage = json!({ "name": "Vistoria", "funnel": "rent" });
    let (status, refused) = call(&off, &session, "POST", "/api/stages", stage).await;
    assert_eq!(status, 422, "{refused}");
    let rent = "SELECT count(*) FROM customers.stages WHERE funnel = 'rent'";
    assert_eq!(count(&pool, rent).await, 0);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_rental_goes_from_novo_to_alugado_without_a_commission(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let on = with_rent(&app, true);
    let session = Person::ana(&pool).await.sign_in(&on).await;
    let api = async |method: &str, uri: &str, body| call(&on, &session, method, uri, body).await;

    let (_, me) = get_as(&on, &session, "/api/me").await;
    assert_eq!(me["data"]["rent_funnel_enabled"], true);
    let list = stages(&on, &session).await;
    let (sale, rent) = list.split_at(7);
    assert_eq!((names(sale), names(rent)), (SALE.to_vec(), RENT.to_vec()));
    assert!(rent.iter().all(|stage| stage["funnel"] == "rent"));

    let contact = register(&on, &session, "Eva Inventada", None).await;
    let body = json!({ "contact_id": contact, "stage_id": rent[0]["id"], "value_cents": 200_000 });
    let (status, made) = api("POST", "/api/deals", body).await;
    assert_eq!(status, 201, "{made}");
    let uri = format!("/api/deals/{}", made["data"]["id"].as_str().unwrap());
    let (_, sold) = api("POST", "/api/deals", json!({ "contact_id": contact })).await;
    assert_eq!(sold["data"]["stage_id"], sale[0]["id"]);

    let (_, board) = get_as(&on, &session, "/api/deals/board").await;
    assert_eq!(board["data"].as_array().unwrap().len(), 7);
    assert_eq!(board["data"][0]["deals"][0]["id"], sold["data"]["id"]);
    let (_, board) = get_as(&on, &session, "/api/deals/board?funnel=rent").await;
    assert_eq!(board["data"].as_array().unwrap().len(), 8);
    assert_eq!(board["data"][0]["deals"][0]["id"], made["data"]["id"]);
    for (query, total) in [("", 2), ("?funnel=rent", 1), ("?funnel=sale", 1)] {
        let (_, found) = get_as(&on, &session, &format!("/api/deals{query}")).await;
        assert_eq!(found["meta"]["total"], total, "{query}");
    }

    let card = json!({ "id": "a", "source": "open_deals", "measures": ["count"] });
    let (_, numbers) = api("POST", "/api/dashboard-numbers", json!({ "cards": [card] })).await;
    let counted = &numbers["data"][0]["columns"][0]["total"];
    assert_eq!(counted, 1, "only the sale: {numbers}");

    // Each funnel has its own order, and a change in one is no conflict in the other.
    let order: Vec<&Value> = [2, 1, 3, 4, 5]
        .map(|index: usize| &rent[index]["id"])
        .into();
    let (status, moved) = api("PUT", "/api/stages/order", json!({ "stage_ids": order })).await;
    assert_eq!(status, 200, "{moved}");
    assert_eq!(moved["data"].as_array().unwrap().len(), 8);
    let mixed = json!({ "stage_ids": [rent[1]["id"], sale[1]["id"]] });
    assert_eq!(api("PUT", "/api/stages/order", mixed).await.0, 409);
    assert_eq!(names(&stages(&on, &session).await[..7]), SALE);

    let place = |version: i64, stage: &Value| json!({ "version": version, "stage_id": stage["id"], "place": "first" });
    let to = format!("{uri}/place");
    let (status, refused) = api("POST", &to, place(1, &sale[2])).await;
    assert_eq!(status, 422, "{refused}");
    assert_eq!(refused["error"]["field"], "stage_id");
    assert_eq!(api("POST", &to, place(1, &rent[5])).await.0, 200);

    let (_, read) = get_as(&on, &session, &uri).await;
    assert_eq!(read["data"]["funnel"], "rent");
    assert_eq!(
        read["data"]["missing"],
        json!({ "deal": [], "contacts": [] })
    );
    let today = clock::business_date(clock::now()).to_string();
    let close = json!({ "version": 2, "closed_on": today });
    let (status, closed) = api("POST", &format!("{uri}/close"), close).await;
    assert_eq!(status, 200, "{closed}");
    assert_eq!(closed["data"]["stage_id"], rent[6]["id"]);
    let (status, timeline) = get_as(&on, &session, &format!("{uri}/timeline")).await;
    assert_eq!(status, 200, "{timeline}");
    let has_ended = |entry: &Value| entry["change"]["kind"] == "deal_closed";
    assert!(timeline["data"].as_array().unwrap().iter().any(has_ended));
    let reopen = json!({ "version": 3, "stage_id": rent[3]["id"], "reason": "Engano" });
    let (status, reopened) = api("POST", &format!("{uri}/reopen"), reopen).await;
    assert_eq!(status, 200, "{reopened}");
    let told =
        "SELECT count(*) FROM kernel.outbox WHERE event_type IN ('deal.closed', 'deal.reopened')";
    assert_eq!(count(&pool, told).await, 0);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn turned_off_after_some_use_it_closes_only_the_entrance(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let (on, off) = (with_rent(&app, true), with_rent(&app, false));
    let session = Person::ana(&pool).await.sign_in(&on).await;
    let list = stages(&on, &session).await;
    let rent = &list[7..];
    let contact = register(&on, &session, "Eva Inventada", None).await;
    let body = json!({ "contact_id": contact, "stage_id": rent[0]["id"] });
    let (status, made) = call(&on, &session, "POST", "/api/deals", body.clone()).await;
    assert_eq!(status, 201, "{made}");
    let uri = format!("/api/deals/{}", made["data"]["id"].as_str().unwrap());
    let name = json!({ "name": "Vistoria" });
    let stage = format!("/api/stages/{}", rent[2]["id"].as_str().unwrap());
    assert_eq!(call(&on, &session, "PATCH", &stage, name).await.0, 200);

    let (status, refused) = call(&off, &session, "POST", "/api/deals", body).await;
    assert_eq!(status, 422, "{refused}");
    assert_eq!(refused["error"]["field"], "stage_id");
    let (status, board) = get_as(&off, &session, "/api/deals/board?funnel=rent").await;
    assert_eq!(status, 200, "{board}");
    assert_eq!(board["data"][0]["deals"][0]["id"], made["data"]["id"]);
    let place = json!({ "version": 1, "stage_id": rent[2]["id"], "place": "first" });
    let to = format!("{uri}/place");
    assert_eq!(call(&off, &session, "POST", &to, place).await.0, 200);

    // An open rental of the same person does not hold what they ask on the site.
    let form = create_form(&off, &session).await;
    let key = form["key"].as_str().unwrap();
    let sent = Visit::new(key, visitor("62987654321")).send(&off).await;
    assert_eq!(sent.status, 202);
    let in_sale = "SELECT count(*) FROM customers.deals d JOIN customers.stages s ON s.id = d.stage_id \
         WHERE s.funnel = 'sale' AND s.kind = 'new'";
    assert_eq!(count(&pool, in_sale).await, 1);

    let (status, gone) = call(&off, &session, "DELETE", &uri, json!({})).await;
    assert_eq!(status, 200, "{gone}");
    assert_eq!(names(&stages(&off, &session).await), SALE);
    let back = stages(&on, &session).await;
    assert_eq!(back.len(), 15);
    assert_eq!(back[9]["name"], "Vistoria");
    app.close().await;
}
