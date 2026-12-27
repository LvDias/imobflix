//! In an agency a deal links only a property that the person sees, and tells nothing about the others.

use super::agency_property_people::{Team, refused};
use super::customer_ownership::erasure_requests::property_of;
use super::deal_properties::{Call, change, deal, read, spawn};
use super::property_side_requests::{PROPERTY, in_order};
use super::*;

fn card(property: Option<Uuid>) -> Value {
    json!({ "name": "Ana Cliente", "whatsapp": "62900000009", "ownership": "me", "property_id": property })
}

async fn uri_of(router: &Router, session: &str, property: Option<Uuid>) -> String {
    let (status, created) = deal(router, session, card(property)).await;
    assert_eq!(status, 201, "{created}");
    format!("/api/deals/{}", created["data"]["id"].as_str().unwrap())
}

async fn set(pool: &PgPool, property: Uuid, change: &'static str) {
    let changed = sqlx::query(change).bind(property).execute(pool).await;
    assert_eq!(changed.unwrap().rows_affected(), 1);
}

const REMOVE: &str = "UPDATE properties.properties SET deleted_at = now(), \
                      removed_by_member_id = registered_by_member_id WHERE id = $1";
const TO_THE_CAPTOR: &str = "UPDATE properties.properties SET belongs_to = 'captor' WHERE id = $1";

#[sqlx::test(migrations = false)]
async fn a_property_that_the_person_does_not_see_is_refused_as_an_invented_one(pool: PgPool) {
    let team = Team::new(&pool).await;
    let visible = team.property("agency", team.bia_id, &[]).await;
    let hidden = team.property("captor", team.bia_id, &[]).await;
    let for_rent = team.property("captor", team.bia_id, &[]).await;
    let rent =
        "UPDATE properties.properties SET purpose = 'rent', sale_price_cents = NULL WHERE id = $1";
    set(&pool, for_rent, rent).await;
    let removed = team.property("agency", team.bia_id, &[]).await;
    set(&pool, removed, REMOVE).await;
    let emptied = team.property("agency", team.bia_id, &[]).await;
    let empty = "UPDATE properties.properties SET anonymized_at = now(), status = 'off_market', \
                 title_is_manual = false WHERE id = $1";
    set(&pool, emptied, empty).await;
    let foreign = property_of(&pool, Uuid::now_v7(), &[]).await;

    let typed = uri_of(&team.router, &team.of_caio, None).await;
    let patch = |id: Uuid| json!({ "version": 1, "property_id": id });
    let invented = Uuid::now_v7();
    let missing = deal(&team.router, &team.of_caio, card(Some(invented))).await;
    refused(&missing, 422, "property_id");
    for id in [hidden, for_rent, removed, emptied, foreign] {
        let created = deal(&team.router, &team.of_caio, card(Some(id))).await;
        assert_eq!(created, missing);
        let changed = change(&team.router, &team.of_caio, &typed, patch(id)).await;
        assert_eq!(changed, missing);
    }
    // Who sees it is told the reason.
    let told = deal(&team.router, &team.of_bia, card(Some(for_rent))).await;
    refused(&told, 422, "property_id");
    assert_ne!(told, missing);
    for (session, id) in [
        (&team.of_caio, visible),
        (&team.of_bia, hidden),
        (&team.of_ana, hidden),
    ] {
        uri_of(&team.router, session, Some(id)).await;
    }
    // While the properties of an agency are turned off, nobody links one.
    let off = router(app_role_pool(&pool).await);
    let closed = deal(&off, &team.of_ana, card(Some(visible))).await;
    assert_eq!(closed, missing);
}

/// Who manages still reads it, and a deal that already had it keeps the link.
#[sqlx::test(migrations = false)]
async fn a_property_that_waits_to_leave_is_linked_to_no_other_deal(pool: PgPool) {
    let team = Team::new(&pool).await;
    let ana = &team.of_ana;
    let property = team.property("captor", team.bia_id, &[]).await;
    let linked = uri_of(&team.router, ana, Some(property)).await;
    let typed = uri_of(&team.router, ana, None).await;
    let version = team.version(property).await;
    let leaving = "UPDATE properties.properties SET leaving_since = now() WHERE id = $1";
    set(&pool, property, leaving).await;

    let created = deal(&team.router, ana, card(Some(property))).await;
    let patch = json!({ "version": 1, "property_id": property });
    let changed = change(&team.router, ana, &typed, patch).await;
    for answer in [&created, &changed] {
        refused(answer, 422, "property_id");
        assert_eq!(
            answer.1["error"]["message"],
            "Este imóvel vai sair com o corretor e não pode ser ligado a outro negócio."
        );
    }
    // Who does not see it reads the same as of one that never existed.
    let missing = deal(&team.router, &team.of_caio, card(Some(Uuid::now_v7()))).await;
    refused(&missing, 422, "property_id");
    let hidden = deal(&team.router, &team.of_caio, card(Some(property))).await;
    assert_eq!(hidden, missing);
    let seen = read(&team.router, ana, &linked).await;
    assert_eq!(
        seen["data"]["linked_property"]["id"],
        property.to_string(),
        "{seen}"
    );
    assert_eq!(seen["data"]["linked_property"]["is_leaving"], true);

    // The one who read it just before it started to leave.
    let mut conn = pool.acquire().await.unwrap();
    let held = ::properties::hold_property(&mut conn, team.agency, property, version).await;
    assert_eq!(held.unwrap_err().status(), 409);
}

#[sqlx::test(migrations = false)]
async fn a_link_that_is_not_available_says_neither_which_property_nor_why(pool: PgPool) {
    let team = Team::new(&pool).await;
    for (what, by_the_owner) in [(TO_THE_CAPTOR, true), (REMOVE, false)] {
        let property = team.property("agency", team.bia_id, &[]).await;
        let uri = uri_of(&team.router, &team.of_caio, Some(property)).await;
        let seen = read(&team.router, &team.of_caio, &uri).await;
        let link = &seen["data"]["linked_property"];
        assert_eq!(link["id"], property.to_string());
        assert_eq!(link["lacks_owner_in_deal"], Value::Null);
        assert_eq!(seen["data"]["is_link_unavailable"], false);
        let code = link["code"].as_str().unwrap().to_owned();

        set(&pool, property, what).await;
        let seen = read(&team.router, &team.of_caio, &uri).await;
        assert_eq!(seen["data"]["linked_property"], Value::Null);
        assert_eq!(seen["data"]["is_link_unavailable"], true);
        assert_eq!(seen["data"]["property_title"], "Casa Inventada");
        let whole = seen.to_string();
        assert!(!whole.contains(&property.to_string()) && !whole.contains(&code));
        let managed = read(&team.router, &team.of_ana, &uri).await;
        assert_eq!(managed["data"]["is_link_unavailable"], !by_the_owner);

        // The rest of the deal does not ask about the property, and neither does the filter.
        let edited = json!({ "version": 1, "description": "Texto" });
        let edited = change(&team.router, &team.of_caio, &uri, edited).await;
        assert_eq!(edited.0, 200, "{}", edited.1);
        let list = format!("/api/deals?property_id={property}&sort=open_first");
        for (session, total) in [(&team.of_caio, 1), (&team.of_bia, 0)] {
            let listed = read(&team.router, session, &list).await;
            assert_eq!(listed["meta"]["total"], total);
            let counts = json!({ "open": total, "closed": 0 });
            assert_eq!(
                listed["counts"], counts,
                "never of a deal that the person does not see"
            );
        }
        let free = json!({ "version": 2, "property_id": null });
        let free = change(&team.router, &team.of_caio, &uri, free).await;
        assert_eq!(free.0, 200, "{}", free.1);
        let seen = read(&team.router, &team.of_caio, &uri).await;
        assert_eq!(seen["data"]["is_link_unavailable"], false);
    }
}

#[sqlx::test(migrations = false)]
async fn a_link_and_a_change_of_whose_the_property_is_wait_for_each_other(pool: PgPool) {
    let team = Team::new(&pool).await;
    for what in ["captor", "side"] {
        for is_linked_first in [true, false] {
            let property = team.property("agency", team.bia_id, &[]).await;
            let accept = match what {
                "side" => {
                    let request = team.asked(&team.of_bia, property, "captor").await;
                    format!("{request}/accept")
                }
                _ => String::new(),
            };
            let link = || {
                let card = card(Some(property));
                spawn(
                    &team.router,
                    &team.of_caio,
                    "POST",
                    "/api/deals".into(),
                    card,
                )
            };
            let other = || match what {
                "captor" => {
                    let uri = format!("/api/properties/{property}/captor");
                    let body = json!({ "version": 1, "member_id": team.caio_id });
                    spawn(&team.router, &team.of_ana, "PUT", uri, body)
                }
                _ => spawn(
                    &team.router,
                    &team.of_ana,
                    "POST",
                    accept.clone(),
                    Value::Null,
                ),
            };
            let calls: [&dyn Fn() -> Call; 2] = match is_linked_first {
                true => [&link, &other],
                false => [&other, &link],
            };
            let [first, second] = in_order(&pool, PROPERTY, property, calls).await;
            assert!((200..300).contains(&first.0), "{what} {}", first.1);
            match is_linked_first {
                true => assert_eq!(second.0, 200, "{what} {}", second.1),
                false => refused(&second, 409, "conflict"),
            }
        }
    }
}
