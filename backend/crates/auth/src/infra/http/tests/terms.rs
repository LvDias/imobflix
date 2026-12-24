use super::*;
use crate::enterprise::entities::TermsSchedule;

const BEFORE_THE_ACCEPTANCES: i64 = 20261223200000;

#[sqlx::test(migrations = false)]
async fn what_was_accepted_before_the_table_keeps_its_date(pool: PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    migrator
        .run_to(BEFORE_THE_ACCEPTANCES, &pool)
        .await
        .unwrap();
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    insert_user(&pool, "bia@example.com", "62900000002").await;
    sqlx::query(
        "UPDATE auth.users SET terms_version = '0.1', terms_accepted_at = '2026-12-21T12:00:00Z' \
         WHERE id = $1",
    )
    .bind(ana)
    .execute(&pool)
    .await
    .unwrap();

    migrator.run(&pool).await.unwrap();

    let accepted: Vec<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT user_id, version, accepted_at = '2026-12-21T12:00:00Z' FROM auth.terms_acceptances",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(accepted, [(ana, "0.1".to_string(), true)]);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_sign_up_accepts_the_version_in_force_and_is_not_asked_again(pool: PgPool) {
    let mut context = context(pool.clone());
    context.config.terms = TermsSchedule::parse("1.0@2026-01-01").unwrap();
    let api = Api::with(context).await;
    let sign_up = async |version: &str| {
        let body = json!({
            "name": "Pessoa Inventada",
            "email": "nova@example.com",
            "phone": "62900000009",
            "password": "senhalonga1!",
            "terms": true,
            "terms_version": version
        });
        api.call(Method::POST, "/sign-ups", None, None, body).await
    };

    let shown = api
        .call(Method::GET, "/terms", None, None, Value::Null)
        .await;
    assert_eq!(shown.body["data"]["version"], "1.0");
    let old = sign_up("0.1").await;
    assert_eq!(old.error(), (422, "validation_error", Some("terms")));
    assert_eq!(sign_up("1.0").await.status, StatusCode::CREATED);

    let nova: Uuid = sqlx::query_scalar(
        "UPDATE auth.users SET email_verified_at = now(), phone_verified_at = now() RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let listed = api.get("/me/terms-acceptances", nova).await;
    assert_eq!(listed.body["data"][0]["version"], "1.0");
    assert_eq!(listed.body["meta"]["total"], 1);
    let me = api.get("/me", nova).await;
    assert!(me.body["data"].get("pending_terms").is_none());
}
