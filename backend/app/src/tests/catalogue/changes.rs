use super::super::property_authorizations::give;
use super::super::property_owners::{contact, set_owners};
use super::super::*;
use super::scene::{Five, Scene, creci_of};

/// Criterion 51: the rows of criterion 18, each by its real route, and what Bruno reads in the next request.
#[sqlx::test(migrations = false)]
async fn what_happens_to_a_property_counts_in_the_next_request(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    scene.switches.limits.pages_per_day = 1_000;
    let five = scene.five().await;
    let Five {
        ana, bruno, eva, ..
    } = &five;
    let offer = scene.offer(ana, json!({}), None).await;
    let (property_id, offer_id) = (offer.property_id, offer.offer_id);
    let cover = scene.cover(bruno, offer_id).await;
    let router = scene.router();
    let page_of = format!("/api/catalogue/offers/{offer_id}");
    let of_property = format!("/api/properties/{property_id}");
    let page = async || get_as(&router, &bruno.session, &page_of).await.1["data"].clone();
    let sees = async || scene.sees(bruno, offer_id, &cover).await;
    let change = async |change: Value| scene.change(ana, property_id, change).await;
    let set_status = async |status: &str| {
        let version = scene.version(ana, property_id).await;
        let body = json!({ "version": version, "status": status });
        let uri = format!("{of_property}/status");
        let (code, saved) = call(&router, &ana.session, "PUT", &uri, body).await;
        assert_eq!(code, 200, "{status}: {saved}");
    };
    let save = async |readers: Option<Value>| {
        let (code, saved) = scene.save(ana, property_id, readers).await;
        assert_eq!(code, 200, "{saved}");
        saved["data"]["offer_id"].clone()
    };
    assert!(sees().await);

    change(json!({ "sale_price_cents": 60_000_000 })).await;
    assert!(sees().await);
    assert_eq!(page().await["price_cents"], 60_000_000);
    change(json!({ "district": "Setor Marista" })).await;
    assert!(!sees().await, "nobody checked the texts with the new place");
    save(None).await;
    assert!(sees().await);
    assert_eq!(page().await["district"], "Setor Marista");

    set_status("reserved").await;
    assert!(sees().await);
    assert_eq!(page().await["is_reserved"], true);
    assert_eq!(scene.ask(bruno, offer_id).await.0, 409);
    for out in ["off_market", "sold"] {
        set_status(out).await;
        assert!(!sees().await, "{out}");
        set_status("available").await;
        assert!(sees().await, "{out}");
    }

    change(json!({ "sale_price_cents": null })).await;
    assert!(!sees().await, "without a price");
    change(json!({ "sale_price_cents": 60_000_000 })).await;
    assert!(sees().await);
    change(json!({ "purpose": "rent", "accepts_loss": true })).await;
    assert!(!sees().await, "only for rent");
    let for_sale =
        json!({ "purpose": "sale", "sale_price_cents": 60_000_000, "accepts_loss": true });
    change(for_sale).await;
    assert!(sees().await);

    let owner = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
    let owner = contact(&router, &ana.session, owner).await;
    let id = property_id.to_string();
    for owners in [&[owner.as_str()][..], &[], &[owner.as_str()]] {
        let version = scene.version(ana, property_id).await;
        let set = set_owners(&router, &ana.session, &id, (version, owners)).await;
        assert_eq!(set.0, 200, "{}", set.1);
        assert!(sees().await, "{owners:?}");
    }

    let authorizations = format!("{of_property}/authorizations");
    let (_, all) = get_as(&router, &ana.session, &authorizations).await;
    let current = &all["data"][0];
    let uri = format!(
        "{authorizations}/{}/ending",
        current["id"].as_str().unwrap()
    );
    let yesterday = clock::business_date(clock::now()).previous_day().unwrap();
    let body = json!({ "version": current["version"], "last_day": yesterday.to_string() });
    let ended = call(&router, &ana.session, "POST", &uri, body).await;
    assert_eq!(ended.0, 200, "{}", ended.1);
    assert!(!sees().await, "the authorization ended");
    give(&router, &ana.session, &id, &[&owner]).await;
    assert!(!sees().await, "another one, that nobody confirmed");
    save(None).await;
    assert!(sees().await);

    for (reader, is_chosen) in [(eva, false), (bruno, true)] {
        save(Some(json!([creci_of(reader.creci)]))).await;
        assert_eq!(sees().await, is_chosen);
    }

    // Closed, it only comes back as another offer.
    let desk = format!("/api/catalogue/desk/{property_id}");
    let (_, draft) = get_as(&router, &ana.session, &desk).await;
    let uri = format!("{desk}?version={}", draft["data"]["version"]);
    let taken = call(&router, &ana.session, "DELETE", &uri, json!({})).await;
    assert_eq!(taken.0, 200, "{}", taken.1);
    assert!(!sees().await, "taken out");
    let again: Uuid = save(None).await.as_str().unwrap().parse().unwrap();
    assert_ne!(again, offer_id);
    assert_eq!(get_as(&router, &bruno.session, &page_of).await.0, 404);
    let cover = scene.cover(bruno, again).await;
    assert!(scene.sees(bruno, again, &cover).await);

    let (_, draft) = get_as(&router, &ana.session, &desk).await;
    let photo = draft["data"]["photos"][0]["photo_id"].as_str().unwrap();
    let uri = format!("{of_property}/photos/{photo}");
    let erased = call(&router, &ana.session, "DELETE", &uri, json!({})).await;
    assert_eq!(erased.0, 204);
    assert!(!scene.sees(bruno, again, &cover).await, "without a photo");

    // Another property, removed and restored: it does not come back alone.
    let other = scene.offer(ana, json!({}), None).await;
    let cover = scene.cover(bruno, other.offer_id).await;
    let sees = async || scene.sees(bruno, other.offer_id, &cover).await;
    assert!(sees().await);
    let uri = format!("/api/properties/{}", other.property_id);
    let version = scene.version(ana, other.property_id).await;
    let removing = format!("{uri}?version={version}");
    let removed = call(&router, &ana.session, "DELETE", &removing, json!({})).await;
    assert!((200..300).contains(&removed.0), "{}", removed.1);
    assert!(!sees().await, "removed");
    let version = "SELECT version FROM properties.properties WHERE deleted_at IS NOT NULL";
    let version: i64 = sqlx::query_scalar(version).fetch_one(&pool).await.unwrap();
    let (uri, body) = (format!("{uri}/restoration"), json!({ "version": version }));
    let back = call(&router, &ana.session, "POST", &uri, body).await;
    assert!((200..300).contains(&back.0), "{}", back.1);
    assert!(!sees().await, "restored");
    scene.app.close().await;
}
