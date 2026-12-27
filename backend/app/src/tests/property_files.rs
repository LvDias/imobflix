use std::sync::Arc;

use super::property_owners::{Act, ActsMeanwhile, contact, property, set_owners, takes_the_role};
use super::uploads::upload;
use super::*;

pub(super) const PDF: &[u8] = b"%PDF-1.7 inventado";

async fn sent(router: &Router, session: &str, property_id: &str) -> String {
    let uri = format!("/api/properties/{property_id}/documents?kind=registry_record");
    let sent = upload(router, session, ("POST", &uri), PDF.to_vec()).await;
    assert_eq!(sent.0, 201);
    let uri = format!("/api/properties/{property_id}/documents");
    let (_, listed) = get_as(router, session, &uri).await;
    listed["data"][0]["id"].as_str().unwrap().into()
}

/// Its answer is the file, and not a text.
async fn previewed(router: &Router, session: &str, uri: &str) -> u16 {
    let request = Request::post(uri)
        .header(header::COOKIE, session)
        .header("sec-fetch-site", "same-origin");
    let request = request.body(Body::empty()).unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    response.status().as_u16()
}

#[sqlx::test(migrations = false)]
async fn each_role_reaches_the_files_of_a_property_as_the_ones_of_customers(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (owner, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let session = owner.sign_in(&router).await;
    let id = property(&router, &session, json!({})).await;
    let file = sent(&router, &session, &id).await;
    let files = format!("/api/properties/{id}/documents");
    let (one, sending) = (format!("{files}/{file}"), format!("{files}?kind=other"));
    let open = format!("{one}/reveals");
    let preview = format!("{one}/previews");

    let other = bia.sign_in(&router).await;
    let crossed = [
        get_as(&router, &other, &files).await.0.as_u16(),
        call(&router, &other, "POST", &open, Value::Null).await.0,
        call(&router, &other, "POST", &preview, Value::Null).await.0,
        call(&router, &other, "DELETE", &one, Value::Null).await.0,
        upload(&router, &other, ("POST", &sending), PDF.to_vec())
            .await
            .0,
    ];
    assert_eq!(crossed, [404; 5]);
    let theirs = property(&router, &other, json!({})).await;
    let through_theirs = format!("/api/properties/{theirs}/documents/{file}");
    let crossed = call(&router, &other, "DELETE", &through_theirs, Value::Null).await;
    assert_eq!(crossed.0, 404);

    let session = bia.sign_in(&router).await;
    for (role, sees, changes) in [
        ("assistant", 403, 403),
        ("finance", 403, 403),
        ("broker", 200, 201),
        ("admin", 200, 201),
    ] {
        takes_the_role(&pool, &bia, &owner, role).await;
        let got = [
            get_as(&router, &session, &files).await.0.as_u16(),
            call(&router, &session, "POST", &open, Value::Null).await.0,
            previewed(&router, &session, &preview).await,
            upload(&router, &session, ("POST", &sending), PDF.to_vec())
                .await
                .0,
        ];
        assert_eq!(got, [sees, sees, sees, changes], "{role}");
        if changes == 403 {
            let removed = call(&router, &session, "DELETE", &one, Value::Null).await;
            assert_eq!(removed.0, 403, "{role}");
        }
    }
    let removed = call(&router, &session, "DELETE", &one, Value::Null).await;
    assert_eq!(removed.0, 204);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn files_of_customers_and_of_properties_count_together_and_previews_apart(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let rui = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
    let rui = contact(&router, &session, rui).await;
    let sending = format!("/api/contact-documents?kind=cpf&contact_id={rui}");
    let saved = upload(&router, &session, ("POST", &sending), PDF.to_vec()).await;
    assert_eq!(saved.0, 201);
    let listing = format!("/api/contact-documents?contact_id={rui}");
    let (_, listed) = get_as(&router, &session, &listing).await;
    let of_customer = listed["data"][0]["id"].as_str().unwrap();
    let id = property(&router, &session, json!({})).await;
    let file = sent(&router, &session, &id).await;

    let previews = [
        format!("/api/contact-documents/{of_customer}/previews"),
        format!("/api/properties/{id}/documents/{file}/previews"),
    ];
    let of_customer = format!("/api/contact-documents/{of_customer}/reveals");
    let of_property = format!("/api/properties/{id}/documents/{file}/reveals");
    for uri in [&of_customer, &of_property].repeat(30) {
        assert_eq!(
            call(&router, &session, "POST", uri, Value::Null).await.0,
            200
        );
    }
    for uri in [&of_customer, &of_property] {
        assert_eq!(
            call(&router, &session, "POST", uri, Value::Null).await.0,
            429
        );
    }
    for uri in previews.iter().cycle().take(300) {
        assert_eq!(previewed(&router, &session, uri).await, 200);
    }
    // The files of a rental share it too: it answers before it looks for the file.
    let id_of_none = Uuid::now_v7();
    let of_rental =
        format!("/api/properties/{id}/rentals/{id_of_none}/files/{id_of_none}/previews");
    for uri in previews.iter().chain([&of_rental]) {
        assert_eq!(previewed(&router, &session, uri).await, 429);
    }
}

#[sqlx::test(migrations = false)]
async fn files_leave_with_the_owner_also_one_on_its_way(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let rui = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
    let rui = contact(&router, &session, rui).await;
    let id = property(&router, &session, json!({})).await;
    let set = set_owners(&router, &session, &id, (1, &[&rui])).await;
    assert_eq!(set.0, 200, "{}", set.1);

    let (auth, mut customers) = assistant_locks::contexts(&app);
    let storage = customers.storage.clone();
    let earlier = "property-documents/0193e0a0-0000-7000-8000-000000000001.pdf";
    let put = storage.put(ana.workspace_id, earlier, PDF.to_vec(), "application/pdf");
    put.await.unwrap();
    sqlx::query(
        "INSERT INTO properties.documents VALUES ('0193e0a0-0000-7000-8000-000000000001', $1, $2::uuid, \
         'other', 'reservada.pdf', $3, 'application/pdf', 8, $1, now())",
    )
    .bind(ana.workspace_id)
    .bind(&id)
    .bind(earlier)
    .execute(&pool)
    .await
    .unwrap();
    let router = {
        let customers = customers.clone();
        showing_the_active_account(http::router(
            app.clone(),
            auth.clone(),
            customers,
            assistant_on(),
            roomy(),
            UploadLimits::default(),
            BodyLimits::default(),
        ))
    };
    customers.storage = Arc::new(ActsMeanwhile {
        storage: storage.clone(),
        router,
        session: session.clone(),
        act: Act::Anonymize(rui),
    });
    let sending = showing_the_active_account(http::router(
        app.clone(),
        auth,
        customers,
        assistant_on(),
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    ));
    let uri = format!("/api/properties/{id}/documents?kind=other");
    let refused = upload(&sending, &session, ("POST", &uri), PDF.to_vec()).await;
    assert_eq!(refused, (409, json!("refused"), false));

    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.documents")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 0);
    let files = storage.list(ana.workspace_id, "property-documents").await;
    assert_eq!(files.unwrap(), Vec::<String>::new());
    app.close().await;
}
