//! The captor of a property follows the stage of the deals of others, and reads nothing else of them.

use shared_kernel::PageRequest;

use super::agency_property_people::{Team, refused};
use super::deal_properties::{deal, read};
use super::*;

const MINE: &str = "/api/followed-deals";

/// A deal of Bia with Rui, linked to the property that Caio captures.
struct Followed {
    team: Team,
    property: Uuid,
    customer: Uuid,
    deal: Uuid,
}

impl Followed {
    async fn new(pool: &PgPool) -> Self {
        let team = Team::new(pool).await;
        let property = team.property("agency", team.caio_id, &[]).await;
        let customer = team.customer(&team.of_bia, "Rui Secreto Inventado").await;
        let card = json!({ "contact_id": customer, "property_id": property });
        let (status, created) = deal(&team.router, &team.of_bia, card).await;
        assert_eq!(status, 201, "{created}");
        let followed = Self {
            deal: created["data"]["id"].as_str().unwrap().parse().unwrap(),
            team,
            property,
            customer,
        };
        let since =
            "UPDATE customers.deals SET simple_stage_since = '2026-12-01 12:00Z' WHERE id = $1";
        followed.set(since, followed.deal).await;
        followed
    }

    async fn set(&self, change: &'static str, id: Uuid) {
        let changed = sqlx::query(change).bind(id).execute(&self.team.pool).await;
        assert_eq!(changed.unwrap().rows_affected(), 1, "{change}");
    }

    fn uri(&self) -> String {
        format!("/api/properties/{}/followed-deals", self.property)
    }

    async fn seen_by_caio(&self) -> Value {
        let of_property = read(&self.team.router, &self.team.of_caio, &self.uri()).await;
        let mine = read(&self.team.router, &self.team.of_caio, MINE).await;
        let of_property = of_property["data"].as_array().unwrap();
        let mine = mine["data"].as_array().unwrap();
        assert_eq!(of_property.len(), mine.len());
        json!(of_property)
    }
}

#[sqlx::test(migrations = false)]
async fn the_captor_reads_the_stage_the_date_and_the_short_name_and_nothing_else(pool: PgPool) {
    let followed = Followed::new(&pool).await;
    let team = &followed.team;
    // Each answer is compared whole: a new field is decided here before the captor reads it.
    let of_property = read(&team.router, &team.of_caio, &followed.uri()).await;
    let line =
        json!({ "stage": "received", "since": "2026-12-01T12:00:00Z", "customer_name": "Rui I." });
    let meta = json!({ "page": 1, "per_page": 20, "total": 1 });
    assert_eq!(of_property, json!({ "data": [line], "meta": meta }));
    let mine = read(&team.router, &team.of_caio, MINE).await;
    let title = "SELECT title FROM properties.properties WHERE id = $1";
    let title: String = sqlx::query_scalar(title)
        .bind(followed.property)
        .fetch_one(&pool)
        .await
        .unwrap();
    let code = mine["data"][0]["code"].clone();
    assert!(code.as_str().unwrap().starts_with("IM-"));
    let mut line = line;
    line["property_id"] = json!(followed.property);
    line["code"] = code;
    line["title"] = json!(title);
    assert_eq!(mine, json!({ "data": [line] }));
    let hidden = [followed.deal, followed.customer, team.bia_id].map(|id| id.to_string());
    for answer in [of_property.to_string(), mine.to_string()] {
        for hidden in &hidden {
            assert!(!answer.contains(hidden), "{answer}");
        }
        assert!(!answer.contains("Secreto") && !answer.contains("62987654321"));
    }

    // The colleague and who manages the account know that the property exists.
    for session in [&team.of_bia, &team.of_ana] {
        let answer = get_as(&team.router, session, &followed.uri()).await;
        refused(&(answer.0.as_u16(), answer.1), 403, "forbidden");
        let mine = read(&team.router, session, MINE).await;
        assert_eq!(mine["data"], json!([]));
    }
    // Nor who captures it and is an assistant now.
    let role_change = "UPDATE auth.members SET role = $1 WHERE id = $2";
    for (role, status) in [("assistant", 403), ("broker", 200)] {
        let changed = sqlx::query(role_change).bind(role).bind(team.caio_id);
        changed.execute(&pool).await.unwrap();
        let answer = get_as(&team.router, &team.of_caio, &followed.uri()).await;
        assert_eq!(answer.0, status, "{}", answer.1);
    }
    // Nor does another account, which asks by the same property.
    let stranger = Actor::new(Uuid::now_v7(), Uuid::now_v7(), vec![], Channel::Web);
    let stranger = stranger.in_agency(Uuid::now_v7());
    let (ids, page) = ([followed.property], PageRequest::default());
    let now = shared_kernel::clock::now();
    let found = customers::followed_deals(&pool, &stranger, &ids, page, now).await;
    assert_eq!(found.unwrap(), (vec![], 0));
}

#[sqlx::test(migrations = false)]
async fn only_the_live_deals_of_others_are_followed_and_the_ended_ones_for_30_days(pool: PgPool) {
    let followed = Followed::new(&pool).await;
    let (deal, customer) = (followed.deal, followed.customer);
    assert_eq!(followed.seen_by_caio().await.as_array().unwrap().len(), 1);
    let ended = "UPDATE customers.deals d SET stage_id = s.id FROM customers.stages s \
                 WHERE d.id = $1 AND s.workspace_id = d.workspace_id AND s.simple_stage = 'closed'";
    followed.set(ended, deal).await;
    for (change, id, expected) in [
        (
            "UPDATE customers.deals SET simple_stage_since = now() - interval '29 days' WHERE id = $1",
            deal,
            1,
        ),
        (
            "UPDATE customers.deals SET simple_stage_since = now() - interval '31 days' WHERE id = $1",
            deal,
            0,
        ),
        // It ended before the date was kept.
        (
            "UPDATE customers.deals SET simple_stage_since = NULL WHERE id = $1",
            deal,
            0,
        ),
        (
            "UPDATE customers.deals d SET stage_id = s.id FROM customers.stages s \
             WHERE d.id = $1 AND s.workspace_id = d.workspace_id AND s.simple_stage = 'received'",
            deal,
            1,
        ),
        (
            "UPDATE customers.deals SET transferred_at = now() WHERE id = $1",
            deal,
            0,
        ),
        (
            "UPDATE customers.deals SET transferred_at = NULL, deleted_at = now() WHERE id = $1",
            deal,
            0,
        ),
        (
            "UPDATE customers.deals SET deleted_at = NULL WHERE id = $1",
            deal,
            1,
        ),
    ] {
        followed.set(change, id).await;
        let seen = followed.seen_by_caio().await;
        assert_eq!(seen.as_array().unwrap().len(), expected, "{change}");
    }

    // A deal without its buyer says no name, and never the one of another party.
    for (change, id, name) in [
        (
            "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
            customer,
            Value::Null,
        ),
        (
            "UPDATE customers.contacts SET anonymized_at = now() WHERE id = $1",
            customer,
            Value::Null,
        ),
        (
            "UPDATE customers.contacts SET anonymized_at = NULL, deleted_at = NULL, \
             transferred_at = now() WHERE id = $1",
            customer,
            Value::Null,
        ),
        (
            "UPDATE customers.contacts SET transferred_at = NULL WHERE id = $1",
            customer,
            json!("Rui I."),
        ),
        (
            "UPDATE customers.deal_parties SET role = 'seller' WHERE deal_id = $1",
            deal,
            Value::Null,
        ),
    ] {
        followed.set(change, id).await;
        let seen = followed.seen_by_caio().await;
        assert_eq!(seen[0]["customer_name"], name, "{change}");
        assert_eq!(seen[0]["since"], Value::Null);
    }

    // Who attends it reads the deal itself.
    let attends = "INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) \
                   SELECT workspace_id, $2, user_id, 9 FROM auth.members WHERE id = $1";
    let attends = sqlx::query(attends).bind(followed.team.caio_id).bind(deal);
    attends.execute(&pool).await.unwrap();
    assert_eq!(followed.seen_by_caio().await, json!([]));
}

#[sqlx::test(migrations = false)]
async fn nobody_follows_a_deal_of_a_property_that_waits_to_leave_or_left(pool: PgPool) {
    let followed = Followed::new(&pool).await;
    let team = &followed.team;
    for change in [
        "UPDATE properties.properties SET belongs_to = 'captor', leaving_since = now() WHERE id = $1",
        "UPDATE properties.properties SET belongs_to = 'captor', leaving_since = now(), transferred_at = now() \
         WHERE id = $1",
    ] {
        assert_eq!(followed.seen_by_caio().await.as_array().unwrap().len(), 1);
        followed.set(change, followed.property).await;
        let answer = get_as(&team.router, &team.of_caio, &followed.uri()).await;
        refused(&(answer.0.as_u16(), answer.1), 404, "not_found");
        let mine = read(&team.router, &team.of_caio, MINE).await;
        assert_eq!(mine["data"], json!([]), "{change}");
        let back = "UPDATE properties.properties SET belongs_to = 'agency', leaving_since = NULL, \
                    transferred_at = NULL WHERE id = $1";
        followed.set(back, followed.property).await;
    }
}

#[sqlx::test(migrations = false)]
async fn who_attends_the_deal_is_told_that_the_captor_follows_it(pool: PgPool) {
    let followed = Followed::new(&pool).await;
    let team = &followed.team;
    let told = async || {
        let uri = format!("/api/deals/{}", followed.deal);
        let answer = read(&team.router, &team.of_bia, &uri).await;
        let link = answer["data"]["linked_property"].clone();
        // The key comes also when nobody follows it.
        assert!(link.as_object().unwrap().contains_key("captor_follows"));
        let uri = format!("/api/properties/{}/overview", followed.property);
        let overview = read(&team.router, &team.of_bia, &uri).await;
        let captor = overview["data"]["listing"]["following_captor_id"].clone();
        (link["captor_follows"].clone(), captor)
    };
    let caio = json!(team.caio_id);
    assert_eq!(told().await, (json!("Pessoa Inventada"), caio.clone()));

    let attends = "INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) \
                   SELECT workspace_id, $2, user_id, 9 FROM auth.members WHERE id = $1";
    let attends = sqlx::query(attends).bind(team.caio_id).bind(followed.deal);
    attends.execute(&pool).await.unwrap();
    assert_eq!(told().await, (Value::Null, caio));

    // Ana, who manages the account and sees every deal, captures it now, and Caio follows none.
    let owner = "SELECT id FROM auth.members WHERE workspace_id = $1 AND role = 'owner'";
    let owner: Uuid = sqlx::query_scalar(owner)
        .bind(team.agency)
        .fetch_one(&pool)
        .await
        .unwrap();
    let captor = "UPDATE properties.properties SET captor_member_id = $1 WHERE id = $2";
    let captor = sqlx::query(captor).bind(owner).bind(followed.property);
    captor.execute(&pool).await.unwrap();
    assert_eq!(told().await, (Value::Null, Value::Null));
    let of_ana = read(&team.router, &team.of_ana, &followed.uri()).await;
    assert_eq!(of_ana["data"], json!([]));
    let of_caio = get_as(&team.router, &team.of_caio, &followed.uri()).await;
    refused(&(of_caio.0.as_u16(), of_caio.1), 403, "forbidden");
}

#[sqlx::test(migrations = false)]
async fn only_an_agency_reads_the_simple_stage_of_each_one_of_the_board(pool: PgPool) {
    let team = Team::new(&pool).await;
    let stages = read(&team.router, &team.of_bia, "/api/stages").await;
    let stages = stages["data"].as_array().unwrap();
    assert_eq!(stages[0]["simple_stage"], "received");
    assert!(stages.iter().all(|stage| stage["simple_stage"].is_string()));

    let dani = Person::insert(
        &pool,
        "dani@example.com",
        "+5562900000004",
        "52998224725",
        "owner",
    )
    .await;
    let session = dani.sign_in(&team.router).await;
    let stages = read(&team.router, &session, "/api/stages").await;
    for stage in stages["data"].as_array().unwrap() {
        assert_eq!(stage.get("simple_stage"), None);
    }
    // Nobody is a captor there.
    let mine = read(&team.router, &session, MINE).await;
    assert_eq!(mine["data"], json!([]));
}
