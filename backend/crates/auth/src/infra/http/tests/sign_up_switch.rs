use super::*;
use crate::test_support::insert_agency;

pub(super) async fn api(pool: &PgPool, is_open: bool) -> Api {
    let mut context = context(pool.clone());
    context.config.sign_up_open = is_open;
    Api::with(context).await
}

pub(super) async fn sign_up(api: &Api, cookies: &str, email: &str) -> Reply {
    let body = json!({
        "name": "Pessoa Inventada",
        "email": email,
        "phone": "62900000009",
        "password": "senhalonga1!",
        "terms": true,
        "terms_version": "0.1"
    });
    api.send(Method::POST, "/sign-ups", cookies, "same-origin", body)
        .await
}

pub(super) async fn confirm(api: &Api, sent_by: &Api, cookies: &str) -> Reply {
    let email_code = code_in(&sent_by.email_gateway.sent().pop().unwrap().text);
    let phone_code = sent_by.whatsapp_gateway.sent().pop().unwrap().1;
    let confirm = async |channel: &str, code: String| {
        let path = format!("/sign-ups/current/{channel}/confirm");
        let body = json!({ "code": code });
        api.send(Method::POST, &path, cookies, "same-origin", body)
            .await
    };
    assert_eq!(confirm("email", email_code).await.status, StatusCode::OK);
    confirm("phone", phone_code).await
}

#[sqlx::test(migrations = "./migrations")]
async fn closed_sign_up_takes_only_whoever_was_invited(pool: PgPool) {
    let api = api(&pool, false).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let workspace = insert_workspace(&pool, CPF_A).await;
    insert_member(&pool, workspace, ana, Role::Owner).await;
    let availability = api
        .call(Method::GET, "/sign-ups", None, None, Value::Null)
        .await;
    assert_eq!(availability.status, StatusCode::OK);
    assert_eq!(availability.body, json!({ "data": { "open": false } }));

    let mut refusals = Vec::new();
    for cookies in ["", "__Host-invitation=abc"] {
        for email in ["ana@example.com", "nova@example.com", "invalido"] {
            let refused = sign_up(&api, cookies, email).await;
            assert_eq!(refused.error(), (403, "sign_up_closed", None));
            assert!(refused.cookies.is_empty());
            refusals.push(refused.body);
        }
    }
    assert!(refusals.iter().all(|body| *body == refusals[0]));
    assert_eq!(api.count("SELECT count(*) FROM auth.users").await, 1);
    assert!(api.email_gateway.sent().is_empty());

    let invited = api.invite(ana, "Nova@Example.com", "broker").await;
    let invitation = api.open_last_invitation(None).await.1.cookies;
    for email in ["ana@example.com", "outra@example.com"] {
        let refused = sign_up(&api, &invitation, email).await;
        assert_eq!(refused.error(), (422, "validation_error", Some("email")));
    }
    let created = sign_up(&api, &invitation, "nova@example.com").await;
    assert_eq!(created.status, StatusCode::CREATED);
    let done = confirm(&api, &api, &created.cookies).await;
    assert_eq!(done.body["data"]["completed"], true);
    let cookies = format!("{invitation}; {}", done.cookies);
    let path = "/opened-invitation/accept";
    let joined = api
        .send(Method::POST, path, &cookies, "same-origin", json!({}))
        .await;
    assert_eq!(joined.status, StatusCode::OK);

    let used = sign_up(&api, &invitation, "nova@example.com").await;
    assert_eq!(used.error().1, "sign_up_closed");
    assert_eq!(invited.status, StatusCode::CREATED);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_cancelled_invitation_does_not_open_a_closed_sign_up(pool: PgPool) {
    let api = api(&pool, false).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let workspace = insert_workspace(&pool, CPF_A).await;
    insert_member(&pool, workspace, ana, Role::Owner).await;
    let invited = api.invite(ana, "nova@example.com", "broker").await;
    let invitation = api.open_last_invitation(None).await.1.cookies;
    let id = invited.body["data"]["id"].as_str().unwrap();
    let path = format!("/invitations/{id}");
    let cancelled = api
        .call(Method::DELETE, &path, Some(ana), None, Value::Null)
        .await;
    assert_eq!(cancelled.status, StatusCode::OK);

    let refused = sign_up(&api, &invitation, "nova@example.com").await;

    assert_eq!(refused.error(), (403, "sign_up_closed", None));
}

#[sqlx::test(migrations = "./migrations")]
async fn whoever_already_started_or_has_a_login_goes_on_after_it_closes(pool: PgPool) {
    let open = api(&pool, true).await;
    let availability = open
        .call(Method::GET, "/sign-ups", None, None, Value::Null)
        .await;
    assert_eq!(availability.body, json!({ "data": { "open": true } }));
    let created = sign_up(&open, "", "nova@example.com").await;
    assert_eq!(created.status, StatusCode::CREATED);

    let closed = api(&pool, false).await;
    let done = confirm(&closed, &open, &created.cookies).await;
    assert_eq!(done.body["data"]["completed"], true);

    let body = json!({ "email": "nova@example.com", "password": "senhalonga1!" });
    let signed_in = closed
        .send(Method::POST, "/sign-in", "", "same-origin", body)
        .await;
    assert_eq!(signed_in.body["data"]["status"], "signed_in");
    let nova = sqlx::query_scalar("SELECT id FROM auth.users")
        .fetch_one(&pool)
        .await
        .unwrap();
    let workspace = closed.create_workspace(nova, CPF_A).await;
    assert_eq!(workspace.status, StatusCode::CREATED);
}

#[sqlx::test(migrations = "./migrations")]
async fn whoever_left_an_agency_creates_an_individual_account_with_the_sign_up_closed(
    pool: PgPool,
) {
    let api = api(&pool, false).await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    let agency = insert_agency(&pool, "11222333000181").await;
    let member = insert_member(&pool, agency, bia, Role::Broker).await;
    sqlx::query("UPDATE auth.members SET deleted_at = now() WHERE id = $1")
        .bind(member)
        .execute(&pool)
        .await
        .unwrap();

    let body = json!({ "email": "bia@example.com", "password": "senhalonga1!" });
    let signed_in = api
        .send(Method::POST, "/sign-in", "", "same-origin", body)
        .await;
    assert_eq!(signed_in.body["data"]["status"], "signed_in");
    let body = json!({
        "kind": "individual",
        "name": "Bia Imóveis",
        "document_type": "cpf",
        "document": CPF_A
    });
    let created = api
        .send(
            Method::POST,
            "/workspaces",
            &signed_in.cookies,
            "same-origin",
            body,
        )
        .await;

    assert_eq!(created.status, StatusCode::CREATED);
}
