use super::sign_up_switch::{api, confirm, sign_up};
use super::*;
use crate::test_support::insert_agency;

const ACCEPT: &str = "/opened-invitation/accept";

async fn owner_of(pool: &PgPool, document: &str) -> (Uuid, Uuid) {
    let ana = insert_user(pool, "ana@example.com", "62900000001").await;
    let workspace = insert_workspace(pool, document).await;
    insert_member(pool, workspace, ana, Role::Owner).await;
    (ana, workspace)
}

/// Every way a page has of accepting: as today, with nothing shown, and answering the rule of an agency.
async fn is_accepted_by_no_door(api: &Api, cookies: &str, id: &Value) {
    let rule = json!({ "accepted": true, "text_version": 1, "hold_days": 90 });
    for body in [
        Value::Null,
        json!({}),
        json!({ "invitation_id": id }),
        json!({ "invitation_id": id, "rule": rule }),
    ] {
        let refused = api
            .send(Method::POST, ACCEPT, cookies, "same-origin", body)
            .await;
        assert_eq!(refused.error(), (404, "not_found", None));
    }
    let accepted = "SELECT count(*) FROM auth.invitations WHERE accepted_at IS NOT NULL";
    assert_eq!(api.count(accepted).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn who_is_invited_to_create_an_account_ends_in_their_own_and_never_in_the_other(
    pool: PgPool,
) {
    // Closed, and opened again: the refusal is of the invitation, not of the sign-up.
    let closed = api(&pool, false).await;
    let open = api(&pool, true).await;
    let (ana, workspace) = owner_of(&pool, CPF_A).await;
    let invited = closed.invite_to_create(ana, "Nova@example.com").await;
    assert_eq!(invited.status, StatusCode::CREATED);
    let id = &invited.body["data"]["id"];
    let (_, opened) = closed.open_last_invitation(None).await;
    assert_eq!(
        opened.body["data"],
        json!({ "id": id, "kind": "own_account", "viewer": "signed_out" })
    );
    let invitation = opened.cookies;

    let other = sign_up(&closed, &invitation, "outra@example.com").await;
    assert_eq!(other.error(), (422, "validation_error", Some("email")));
    let created = sign_up(&closed, &invitation, "nova@example.com").await;
    assert_eq!(created.status, StatusCode::CREATED);
    let done = confirm(&closed, &closed, &created.cookies).await;
    assert_eq!(done.body["data"]["completed"], true);
    let cookies = format!("{invitation}; {}", done.cookies);

    let nova: Uuid = sqlx::query_scalar("SELECT id FROM auth.users WHERE id <> $1")
        .bind(ana)
        .fetch_one(&pool)
        .await
        .unwrap();
    is_accepted_by_no_door(&closed, &cookies, id).await;
    is_accepted_by_no_door(&open, &cookies, id).await;
    let account = closed.create_workspace(nova, CPF_B).await;
    assert_eq!(account.status, StatusCode::CREATED);
    is_accepted_by_no_door(&open, &cookies, id).await;

    let accounts: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT workspace_id, role FROM auth.members WHERE user_id = $1")
            .bind(nova)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(accounts.len(), 1);
    assert_ne!(accounts[0].0, workspace);
    assert_eq!(accounts[0].1, "owner");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_database_refuses_the_acceptance_too(pool: PgPool) {
    let api = api(&pool, false).await;
    let (ana, _) = owner_of(&pool, CPF_A).await;
    api.invite_to_create(ana, "nova@example.com").await;

    let refused = sqlx::query("UPDATE auth.invitations SET accepted_at = now()")
        .execute(&pool)
        .await
        .unwrap_err();

    let error = refused.into_database_error().unwrap();
    assert_eq!(error.constraint(), Some("invitations_accepted_role_check"));
}

#[sqlx::test(migrations = "./migrations")]
async fn it_is_listed_sent_again_and_cancelled_without_a_role(pool: PgPool) {
    let api = api(&pool, false).await;
    let (ana, _) = owner_of(&pool, CPF_A).await;
    let invited = api.invite_to_create(ana, "nova@example.com").await.body;
    let id = invited["data"]["id"].as_str().unwrap();
    let old = api.open_last_invitation(None).await.1.cookies;
    let has_no_role = |shown: &Value| {
        assert_eq!(shown["kind"], "own_account");
        assert!(shown.get("role").is_none(), "{shown}");
    };
    has_no_role(&invited["data"]);
    has_no_role(&api.get("/invitations", ana).await.body["data"][0]);

    let resent = api
        .post(&format!("/invitations/{id}/resend"), ana, Value::Null)
        .await;
    assert_eq!(resent.status, StatusCode::OK);
    has_no_role(&resent.body["data"]);
    let current = api.open_last_invitation(None).await.1;
    has_no_role(&current.body["data"]);
    let replaced = sign_up(&api, &old, "nova@example.com").await;
    assert_eq!(replaced.error(), (403, "sign_up_closed", None));

    sqlx::query("UPDATE auth.invitations SET expires_at = now() - interval '1 minute'")
        .execute(&pool)
        .await
        .unwrap();
    let expired = sign_up(&api, &current.cookies, "nova@example.com").await;
    assert_eq!(expired.error(), (403, "sign_up_closed", None));
    sqlx::query("UPDATE auth.invitations SET expires_at = now() + interval '1 day'")
        .execute(&pool)
        .await
        .unwrap();

    let path = format!("/invitations/{id}");
    let cancelled = api
        .call(Method::DELETE, &path, Some(ana), None, Value::Null)
        .await;
    assert_eq!(cancelled.status, StatusCode::OK);
    has_no_role(&cancelled.body["data"]);
    let refused = sign_up(&api, &current.cookies, "nova@example.com").await;
    assert_eq!(refused.error(), (403, "sign_up_closed", None));
    assert_eq!(api.count("SELECT count(*) FROM auth.users").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_member_still_needs_a_role_and_an_agency_only_invites_members(pool: PgPool) {
    let api = api(&pool, false).await;
    let (ana, _) = owner_of(&pool, CPF_A).await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    let agency = insert_agency(&pool, "11222333000181").await;
    insert_member(&pool, agency, bia, Role::Owner).await;

    // Leaving the role out never turns it into the other kind.
    for body in [
        json!({ "email": "nova@example.com" }),
        json!({ "email": "nova@example.com", "kind": "member" }),
    ] {
        let refused = api.post("/invitations", ana, body).await;
        assert_eq!(refused.error(), (422, "validation_error", Some("role")));
    }
    let refused = api.invite_to_create(bia, "nova@example.com").await;
    assert_eq!(refused.error(), (422, "validation_error", Some("kind")));
    assert_eq!(api.count("SELECT count(*) FROM auth.invitations").await, 0);
    assert!(api.email_gateway.sent().is_empty());
}
