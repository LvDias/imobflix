use super::deal_properties::{buyer, close, deal, read, spawn, wait_for};
use super::property_owners::{contact, property, set_owners, shown_to_go};
use super::*;

struct Sale {
    flat: String,
    owner: String,
    deal: String,
}

async fn sale(router: &Router, session: &str, buyer: &str, whatsapp: &str) -> Sale {
    let owner = json!({ "name": "Rui Inventado", "whatsapp": whatsapp });
    let owner = contact(router, session, owner).await;
    let flat = property(router, session, json!({})).await;
    let set = set_owners(router, session, &flat, (1, &[&owner])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let card = json!({ "contact_id": buyer, "property_id": flat });
    let (status, created) = deal(router, session, card).await;
    assert_eq!(status, 201, "{created}");
    let deal = format!("/api/deals/{}", created["data"]["id"].as_str().unwrap());
    Sale { flat, owner, deal }
}

async fn anonymize(router: &Router, session: &str, contact_id: &str) -> (u16, Value) {
    let uri = format!("/api/contacts/{contact_id}/anonymize");
    let body = shown_to_go(router, session, contact_id, "Rui Inventado").await;
    call(router, session, "POST", &uri, body).await
}

fn today() -> String {
    shared_kernel::clock::business_date(shared_kernel::clock::now()).to_string()
}

#[sqlx::test(migrations = false)]
async fn who_owned_the_property_of_a_closed_deal_is_kept_for_five_years(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let buyer = contact(&router, &session, buyer()).await;
    let Sale { flat, owner, deal } = sale(&router, &session, &buyer, "62900000008").await;
    let api = async |method: &str, uri: &str, body: Value| {
        let (status, answer) = call(&router, &session, method, uri, body).await;
        assert!([200, 204].contains(&status), "{method} {uri}: {answer}");
        answer
    };
    let refused = async |contact_id: &str, closed_on: &str| {
        let (status, answer) = anonymize(&router, &session, contact_id).await;
        assert_eq!(status, 409, "{answer}");
        assert_eq!(answer["error"]["code"], "retention_period");
        assert_eq!(answer["error"]["closed_on"], *closed_on);
        assert_eq!(answer["error"]["as_owner"], true);
    };
    let linked = async || read(&router, &session, &deal).await["data"]["linked_property"].clone();

    assert_eq!(linked().await["lacks_owner_in_deal"], true);
    let parties = json!([
        { "contact_id": buyer, "role": "buyer" }, { "contact_id": owner, "role": "seller" },
    ]);
    api("PATCH", &deal, json!({ "version": 1, "parties": parties })).await;
    assert_eq!(linked().await["lacks_owner_in_deal"], false);
    let parties = json!([{ "contact_id": buyer, "role": "buyer" }]);
    api("PATCH", &deal, json!({ "version": 2, "parties": parties })).await;

    let (method, uri, body) = close(&deal, 3);
    api(method, &uri, body).await;
    refused(&owner, "2026-12-20").await;
    let (status, answer) = {
        let uri = format!("/api/contacts/{buyer}/anonymize");
        let body = json!({ "name": "Cliente Inventado" });
        call(&router, &session, "POST", &uri, body).await
    };
    assert_eq!((status, &answer["error"]["as_owner"]), (409, &json!(false)));
    // They sold it, and the next owner has nothing to do with this deal.
    let next = json!({ "name": "Rui Inventado", "whatsapp": "62900000007" });
    let next = contact(&router, &session, next).await;
    let set = set_owners(&router, &session, &flat, (2, &[&next])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    refused(&owner, "2026-12-20").await;
    assert_eq!(anonymize(&router, &session, &next).await.0, 204);

    let stages = read(&router, &session, "/api/stages").await;
    let reopen = json!({ "version": 4, "stage_id": stages["data"][0]["id"], "reason": "Desistiu" });
    api("POST", &format!("{deal}/reopen"), reopen).await;
    refused(&owner, &today()).await;
    let (method, uri, body) = close(&deal, 5);
    api(method, &uri, body).await;
    refused(&owner, &today()).await;

    let kept = json!({ "name": "Rui Inventado", "whatsapp": "62900000006" });
    let kept = contact(&router, &session, kept).await;
    let merge = json!({ "version": 1, "other_id": owner, "other_version": 1 });
    api("POST", &format!("/api/contacts/{kept}/merge"), merge).await;
    refused(&kept, &today()).await;
    let exports = format!("/api/contacts/{kept}/exports");
    let export = api("POST", &exports, Value::Null).await;
    assert_eq!(
        export["data"]["closings_as_owner"],
        json!([{ "closed_on": today() }]),
        "{export}"
    );
    let exports = format!("/api/contacts/{buyer}/exports");
    let export = api("POST", &exports, Value::Null).await;
    assert_eq!(export["data"].get("closings_as_owner"), None);

    sqlx::query("UPDATE customers.closing_owners SET recorded_at = '2020-01-02T12:00Z'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(anonymize(&router, &session, &kept).await.0, 204);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn with_properties_turned_off_the_owners_of_a_linked_property_are_still_recorded(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let on = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&on).await;
    let buyer = contact(&on, &session, buyer()).await;
    let Sale { owner, deal, .. } = sale(&on, &session, &buyer, "62900000008").await;

    let off = super::properties::turned_off(&app);
    let (method, uri, body) = close(&deal, 1);
    let closed = call(&off, &session, method, &uri, body).await;
    assert_eq!(closed.0, 200, "{}", closed.1);
    let recorded: Vec<Uuid> = sqlx::query_scalar("SELECT contact_id FROM customers.closing_owners")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(recorded, [Uuid::parse_str(&owner).unwrap()]);
    let (status, answer) = anonymize(&off, &session, &owner).await;
    assert_eq!((status, &answer["error"]["as_owner"]), (409, &json!(true)));
    app.close().await;
}

/// What happens to the owner while the deal is being closed.
#[derive(Clone, Copy, Debug)]
enum Change {
    Anonymized,
    Sold,
    Merged,
}

#[sqlx::test(migrations = false)]
async fn a_closing_and_a_change_of_the_owner_wait_for_each_other(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let buyer = contact(&router, &session, buyer()).await;
    for (round, (what, closing_is_first)) in [Change::Anonymized, Change::Sold, Change::Merged]
        .into_iter()
        .flat_map(|what| [(what, false), (what, true)])
        .enumerate()
    {
        let case = format!("{what:?}, closing first: {closing_is_first}");
        let whatsapp = format!("6290000001{round}");
        let sale = sale(&router, &session, &buyer, &whatsapp).await;
        let twin = json!({ "name": "Rui Inventado", "whatsapp": whatsapp });
        let twin = contact(&router, &session, twin).await;
        let shown = shown_to_go(&router, &session, &sale.owner, "Rui Inventado").await;
        let closing = || {
            let (method, uri, body) = close(&sale.deal, 1);
            spawn(&router, &session, method, uri, body)
        };
        let changing = || match what {
            Change::Anonymized => {
                let uri = format!("/api/contacts/{}/anonymize", sale.owner);
                spawn(&router, &session, "POST", uri, shown.clone())
            }
            Change::Sold => {
                let uri = format!("/api/properties/{}/owners", sale.flat);
                let body = json!({ "version": 2, "contact_ids": [] });
                spawn(&router, &session, "PUT", uri, body)
            }
            Change::Merged => {
                let uri = format!("/api/contacts/{twin}/merge");
                let body = json!({ "version": 1, "other_id": sale.owner, "other_version": 1 });
                spawn(&router, &session, "POST", uri, body)
            }
        };
        // Every write ends in the outbox: the first one stops there, with all of its locks.
        let mut outbox = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE kernel.outbox IN EXCLUSIVE MODE")
            .execute(&mut *outbox)
            .await
            .unwrap();
        let first = if closing_is_first {
            closing()
        } else {
            changing()
        };
        wait_for(&pool, "%INSERT INTO kernel.outbox%", 1).await;
        let second = if closing_is_first {
            changing()
        } else {
            closing()
        };
        wait_for(&pool, "%", 2).await;
        outbox.commit().await.unwrap();
        let (first, second) = (first.await.unwrap(), second.await.unwrap());

        let recorded = async || -> Vec<Uuid> {
            sqlx::query_scalar(
                "SELECT o.contact_id FROM customers.closing_owners o \
                 JOIN customers.deals d ON d.closing_id = o.closing_id WHERE d.id = $1::uuid",
            )
            .bind(sale.deal.trim_start_matches("/api/deals/"))
            .fetch_all(&pool)
            .await
            .unwrap()
        };
        assert!([200, 204].contains(&first.0), "{case} {first:?}");
        if closing_is_first {
            let expected = match what {
                Change::Anonymized => 409,
                Change::Sold | Change::Merged => 200,
            };
            assert_eq!(second.0, expected, "{case} {second:?}");
            // What was recorded follows the owner to the customer that stays.
            let owner = match what {
                Change::Merged => &twin,
                _ => &sale.owner,
            };
            assert_eq!(
                recorded().await,
                [Uuid::parse_str(owner).unwrap()],
                "{case}"
            );
            if matches!(what, Change::Merged) {
                let (status, answer) = anonymize(&router, &session, &twin).await;
                let as_owner = &answer["error"]["as_owner"];
                assert_eq!((status, as_owner), (409, &json!(true)), "{case} {answer}");
            }
        } else {
            let code = &second.1["error"]["code"];
            assert_eq!((second.0, code), (409, &json!("conflict")), "{case}");
            let (method, uri, body) = close(&sale.deal, 1);
            let again = call(&router, &session, method, &uri, body).await;
            assert_eq!(again.0, 200, "{case} {}", again.1);
            let owners = match what {
                Change::Merged => vec![Uuid::parse_str(&twin).unwrap()],
                _ => vec![],
            };
            assert_eq!(recorded().await, owners, "{case}");
        }
    }
    app.close().await;
}
