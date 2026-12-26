use super::sign_up_switch::{api, sign_up};
use super::*;

const SUSPEND: &str =
    "UPDATE auth.workspaces SET suspended_at = now() WHERE holder_document = '11144477735'";
const LIFT: &str = "UPDATE auth.workspaces SET suspended_at = NULL";
const ACCEPT: &str = "/opened-invitation/accept";

async fn run(pool: &PgPool, sql: &'static str) {
    let changed = sqlx::query(sql).execute(pool).await.unwrap();
    assert!(changed.rows_affected() > 0, "{sql}");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_invitation_of_a_suspended_account_answers_as_a_link_that_does_not_exist(pool: PgPool) {
    let TwoWorkspaces { api, owner_b, .. } = two_workspaces(pool.clone()).await;
    let nova = insert_user(&pool, "nova@example.com", "62900000009").await;
    api.invite(owner_b, "nova@example.com", "broker").await;
    let (token, opened) = api.open_last_invitation(None).await;
    assert_eq!(opened.status, StatusCode::OK);
    let cookie = format!("__Host-invitation={token}");
    let open = async |token: String| {
        let body = json!({ "token": token });
        api.call(Method::POST, "/opened-invitation", Some(nova), None, body)
            .await
    };
    let accept = async || {
        api.call(Method::POST, ACCEPT, Some(nova), Some(&cookie), Value::Null)
            .await
    };
    let unknown = open(format!("{}.{}", Uuid::now_v7(), "x".repeat(43))).await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);

    run(&pool, SUSPEND).await;

    for refused in [open(token.clone()).await, accept().await] {
        assert_eq!(refused.status, StatusCode::NOT_FOUND);
        assert_eq!(refused.body, unknown.body);
    }
    let of_nova = "SELECT count(*) FROM auth.members m JOIN auth.users u ON u.id = m.user_id \
         WHERE u.email = 'nova@example.com'";
    assert_eq!(api.count(of_nova).await, 0);

    run(&pool, LIFT).await;
    assert_eq!(accept().await.status, StatusCode::OK);
    assert_eq!(api.count(of_nova).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_invitation_to_create_an_account_opens_no_closed_sign_up_while_its_account_is_suspended(
    pool: PgPool,
) {
    let api = api(&pool, false).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let workspace = insert_workspace(&pool, CPF_B).await;
    insert_member(&pool, workspace, ana, Role::Owner).await;
    let invited = api.invite_to_create(ana, "nova@example.com").await;
    assert_eq!(invited.status, StatusCode::CREATED);
    let invitation = api.open_last_invitation(None).await.1.cookies;
    let sent = api.email_gateway.sent().len();

    run(&pool, SUSPEND).await;

    let refused = sign_up(&api, &invitation, "nova@example.com").await;
    let without_one = sign_up(&api, "", "nova@example.com").await;
    assert_eq!(refused.error(), (403, "sign_up_closed", None));
    assert_eq!(refused.body, without_one.body);
    assert_eq!(api.email_gateway.sent().len(), sent);
    assert_eq!(api.count("SELECT count(*) FROM auth.users").await, 1);

    run(&pool, LIFT).await;

    let created = sign_up(&api, &invitation, "nova@example.com").await;
    assert_eq!(created.status, StatusCode::CREATED);
}

#[sqlx::test(migrations = "./migrations")]
async fn who_accepts_while_the_account_is_being_suspended_does_not_join(pool: PgPool) {
    let TwoWorkspaces { api, owner_b, .. } = two_workspaces(pool.clone()).await;
    let nova = insert_user(&pool, "nova@example.com", "62900000009").await;
    api.invite(owner_b, "nova@example.com", "broker").await;
    let (token, _) = api.open_last_invitation(None).await;
    let cookies = format!(
        "{}; __Host-invitation={token}",
        api.session_cookie(nova).await
    );
    let before = api.count("SELECT count(*) FROM auth.members").await;
    let mut suspending = pool.begin().await.unwrap();
    sqlx::query(SUSPEND)
        .execute(&mut *suspending)
        .await
        .unwrap();

    let other = api.clone();
    let accepting = tokio::spawn(async move {
        other
            .send(Method::POST, ACCEPT, &cookies, "same-origin", Value::Null)
            .await
    });
    wait_for_a_blocked_query(&pool).await;
    suspending.commit().await.unwrap();

    assert_eq!(accepting.await.unwrap().status, StatusCode::NOT_FOUND);
    assert_eq!(api.count("SELECT count(*) FROM auth.members").await, before);
    let pending = "SELECT count(*) FROM auth.invitations WHERE accepted_at IS NULL";
    assert_eq!(api.count(pending).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_who_owns_the_suspended_account_creates_no_other(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_b,
        broker_b,
        ..
    } = two_workspaces(pool.clone()).await;
    run(&pool, SUSPEND).await;

    let refused = api.create_workspace(owner_b, "39053344705").await;
    assert_eq!(refused.error(), (403, "account_suspended", None));
    assert_eq!(api.count("SELECT count(*) FROM auth.workspaces").await, 2);

    let own = api.create_workspace(broker_b, "39053344705").await;
    assert_eq!(own.status, StatusCode::CREATED);
}
