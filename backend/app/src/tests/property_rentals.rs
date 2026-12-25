use super::property_owners::{contact, property, set_owners, takes_the_role};
use super::*;

/// With the role that the API has in production, and the permissions that each role really has.
#[sqlx::test(migrations = false)]
async fn each_role_reaches_a_rental_as_the_files_of_customers(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (owner, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let session = owner.sign_in(&router).await;
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000008" });
    let rui = contact(&router, &session, person("Rui Inventado")).await;
    let lia = contact(&router, &session, person("Lia Inventada")).await;
    let id = property(&router, &session, json!({ "purpose": "sale_and_rent" })).await;
    let owned = set_owners(&router, &session, &id, (1, &[&rui])).await;
    assert_eq!(owned.0, 200, "{}", owned.1);

    let all = format!("/api/properties/{id}/rentals");
    let terms = json!({ "kind": "residential", "landlord_ids": [rui], "tenant_ids": [lia],
        "starts_on": "2026-01-01", "has_no_end": true, "rent_cents": 250_000, "due_day": 5 });
    let registration = json!({ "property_version": 2, "terms": terms });
    let key = Uuid::now_v7();
    let register = async |session: &str| {
        let uri = format!("{all}?action_id={key}");
        call(&router, session, "POST", &uri, registration.clone()).await
    };
    let saved = register(&session).await;
    assert_eq!(saved.0, 201, "{}", saved.1);

    let situation = format!("{all}/situation");
    let of_lia = format!("/api/properties/rentals-of/{lia}");
    let answers = async |session: &str| {
        let mut statuses = Vec::new();
        for uri in [
            situation.as_str(),
            "/api/properties/rental-notices",
            all.as_str(),
            of_lia.as_str(),
        ] {
            statuses.push(get_as(&router, session, uri).await.0.as_u16());
        }
        statuses.push(register(session).await.0);
        statuses
    };
    let session = bia.sign_in(&router).await;
    assert_eq!(answers(&session).await, [404, 200, 404, 404, 404]);
    takes_the_role(&pool, &bia, &owner, "assistant").await;
    let session = bia.sign_in(&router).await;
    for (role, expected) in [
        ("assistant", [200, 200, 403, 403, 403]),
        ("finance", [403; 5]),
        // The key of somebody else finds nothing.
        ("broker", [200, 200, 200, 200, 404]),
        ("admin", [200, 200, 200, 200, 404]),
    ] {
        takes_the_role(&pool, &bia, &owner, role).await;
        assert_eq!(answers(&session).await, expected, "{role}");
    }
    app.close().await;
}
