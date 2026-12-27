use super::*;
use crate::application::usecases::invitation::InvitationToken;
use crate::test_support::insert_agency;

const CNPJ: &str = "11222333000181";
const BEFORE_THE_RULE: i64 = 20261223150000;
const ACCEPT: &str = "/opened-invitation/accept";

fn answer(accepted: bool, text_version: i64, hold_days: i64) -> Value {
    json!({ "accepted": accepted, "text_version": text_version, "hold_days": hold_days })
}

struct Agency {
    api: Api,
    id: Uuid,
    owner: Uuid,
}

impl Agency {
    async fn new(pool: &PgPool) -> Self {
        let api = Api::new(pool.clone()).await;
        let id = insert_agency(pool, CNPJ).await;
        let owner = insert_user(pool, "ana@example.com", "62900000001").await;
        insert_member(pool, id, owner, Role::Owner).await;
        Self { api, id, owner }
    }

    async fn invite(&self, email: &str, role: &str) -> String {
        let invited = self.api.invite(self.owner, email, role).await;
        assert_eq!(invited.status, StatusCode::CREATED);
        let (token, _) = self.api.open_last_invitation(None).await;
        format!("__Host-invitation={token}")
    }

    async fn join(&self, user: Uuid, cookie: &str, mut body: Value) -> Reply {
        if let Some(body) = body.as_object_mut() {
            let shown = cookie.split(['=', '.']).nth(1).unwrap();
            body.insert("invitation_id".into(), shown.into());
        }
        self.api
            .call(Method::POST, ACCEPT, Some(user), Some(cookie), body)
            .await
    }

    async fn set_hold_days(&self, user: Uuid, hold_days: Value) -> Reply {
        let body = json!({ "hold_days": hold_days });
        self.api
            .call(Method::PUT, "/agency-rule", Some(user), None, body)
            .await
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn nobody_joins_an_agency_without_accepting_the_rule_in_force(pool: PgPool) {
    let agency = Agency::new(&pool).await;
    let api = &agency.api;
    let nova = insert_user(&pool, "nova@example.com", "62900000002").await;
    let adm = insert_user(&pool, "adm@example.com", "62900000003").await;
    let cookie = agency.invite("nova@example.com", "broker").await;

    let outdated = agency.join(nova, &cookie, Value::Null).await;
    assert_eq!(outdated.error(), (422, "page_outdated", None));
    for (body, field) in [
        (json!({}), "accepted"),
        (json!({ "rule": {} }), "accepted"),
        (json!({ "rule": answer(false, 1, 90) }), "accepted"),
        (json!({ "rule": answer(true, 0, 90) }), "text_version"),
        (json!({ "rule": answer(true, 2, 90) }), "text_version"),
        (json!({ "rule": answer(true, 1, 89) }), "hold_days"),
    ] {
        let refused = agency.join(nova, &cookie, body.clone()).await;
        assert_eq!(
            refused.error(),
            (422, "validation_error", Some(field)),
            "{body}"
        );
    }
    let updated = agency.set_hold_days(agency.owner, json!(30)).await;
    assert_eq!(updated.status, StatusCode::OK);
    let stale = agency
        .join(nova, &cookie, json!({ "rule": answer(true, 1, 90) }))
        .await;
    assert_eq!(stale.error(), (422, "validation_error", Some("hold_days")));
    assert_eq!(api.count("SELECT count(*) FROM auth.members").await, 1);

    let shown = api
        .call(
            Method::GET,
            "/opened-invitation",
            Some(nova),
            Some(&cookie),
            Value::Null,
        )
        .await;
    assert_eq!(
        shown.body["data"]["rule"],
        json!({ "text_version": 1, "hold_days": 30 })
    );
    let body = json!({ "rule": answer(true, 1, 30) });
    let joined = agency.join(nova, &cookie, body.clone()).await;
    assert_eq!(joined.status, StatusCode::OK);
    let cookie = agency.invite("adm@example.com", "admin").await;
    let refused = agency.join(adm, &cookie, json!({})).await;
    assert_eq!(refused.error(), (422, "validation_error", Some("accepted")));
    let joined = agency.join(adm, &cookie, body).await;
    assert_eq!(joined.status, StatusCode::OK);

    let recorded = "SELECT count(*) FROM auth.rule_acceptances a JOIN auth.members m ON m.id = a.member_id \
         WHERE m.workspace_id = a.workspace_id AND a.hold_days = 30 AND a.text_version = 1 \
         AND m.role IN ('admin', 'broker')";
    assert_eq!(api.count(recorded).await, 2);
    let audited = "SELECT count(*) FROM kernel.outbox WHERE payload->>'entity' = 'member' \
         AND payload->'changes'->>'hold_days' = '30' AND payload->'changes'->>'rule_text_version' = '1'";
    assert_eq!(api.count(audited).await, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_agency_without_a_deadline_takes_nobody_in_instead_of_assuming_one(pool: PgPool) {
    let agency = Agency::new(&pool).await;
    let nova = insert_user(&pool, "nova@example.com", "62900000002").await;
    let cookie = agency.invite("nova@example.com", "broker").await;
    sqlx::query("UPDATE auth.workspaces SET hold_days = NULL")
        .execute(&pool)
        .await
        .unwrap();

    let refused = agency
        .join(nova, &cookie, json!({ "rule": answer(true, 1, 90) }))
        .await;

    assert_eq!(refused.error(), (409, "refused", None));
    let set = agency.set_hold_days(agency.owner, json!(180)).await;
    assert_eq!(set.body["data"]["current"]["hold_days"], 180);
    let joined = agency
        .join(nova, &cookie, json!({ "rule": answer(true, 1, 180) }))
        .await;
    assert_eq!(joined.status, StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_individual_account_has_no_rule_and_joins_without_a_body(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let nova = insert_user(&pool, "nova@example.com", "62900000002").await;
    api.create_workspace(ana, CPF_A).await;
    api.invite(ana, "nova@example.com", "broker").await;
    let (token, opened) = api.open_last_invitation(None).await;
    assert!(opened.body["data"].get("rule").is_none());

    let cookie = format!("__Host-invitation={token}");
    let joined = api
        .call(Method::POST, ACCEPT, Some(nova), Some(&cookie), Value::Null)
        .await;

    assert_eq!(joined.status, StatusCode::OK);
    let recorded = "SELECT count(*) FROM auth.rule_acceptances";
    assert_eq!(api.count(recorded).await, 0);
    for user in [ana, nova] {
        let read = api.get("/agency-rule", user).await;
        assert_eq!(read.error(), (403, "forbidden", None));
        let body = json!({ "hold_days": 30 });
        let updated = api
            .call(Method::PUT, "/agency-rule", Some(user), None, body)
            .await;
        assert_eq!(updated.error(), (403, "forbidden", None));
        let accepted = api
            .post("/agency-rule/acceptances", user, answer(true, 1, 90))
            .await;
        assert_eq!(accepted.error(), (403, "forbidden", None));
    }
    let forced = sqlx::query("UPDATE auth.workspaces SET hold_days = 90")
        .execute(&pool)
        .await
        .unwrap_err()
        .into_database_error()
        .unwrap();
    assert_eq!(
        forced.constraint(),
        Some("workspaces_hold_days_only_in_agencies")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_deadline_reaches_a_member_only_after_they_accept_it(pool: PgPool) {
    let agency = Agency::new(&pool).await;
    let api = &agency.api;
    let nova = insert_user(&pool, "nova@example.com", "62900000002").await;
    let adm = insert_user(&pool, "adm@example.com", "62900000003").await;
    insert_member(&pool, agency.id, adm, Role::Admin).await;
    let cookie = agency.invite("nova@example.com", "broker").await;
    agency
        .join(nova, &cookie, json!({ "rule": answer(true, 1, 90) }))
        .await;

    for user in [nova, adm] {
        let refused = agency.set_hold_days(user, json!(1)).await;
        assert_eq!(refused.error(), (403, "forbidden", None));
    }
    for days in [
        json!(0),
        json!(181),
        json!(-1),
        json!(1.5),
        json!("30"),
        Value::Null,
    ] {
        let refused = agency.set_hold_days(agency.owner, days.clone()).await;
        assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY, "{days}");
    }
    assert_eq!(
        agency.set_hold_days(agency.owner, json!(1)).await.status,
        StatusCode::OK
    );

    let rule = api.get("/agency-rule", nova).await.body;
    assert_eq!(rule["data"]["current"]["hold_days"], 1);
    assert_eq!(rule["data"]["accepted"]["hold_days"], 90);
    let path = "/agency-rule/acceptances";
    let stale = api.post(path, nova, answer(true, 1, 90)).await;
    assert_eq!(stale.error(), (422, "validation_error", Some("hold_days")));
    let unticked = api.post(path, nova, answer(false, 1, 1)).await;
    assert_eq!(
        unticked.error(),
        (422, "validation_error", Some("accepted"))
    );
    let by_owner = api.post(path, agency.owner, answer(true, 1, 1)).await;
    assert_eq!(by_owner.error(), (403, "forbidden", None));
    for _ in 0..2 {
        let accepted = api.post(path, nova, answer(true, 1, 1)).await;
        assert_eq!(accepted.body["data"]["accepted"]["hold_days"], 1);
    }
    let audited = "SELECT count(*) FROM kernel.outbox WHERE payload->>'entity' = 'member' \
         AND payload->'changes'->'hold_days' = '[90, 1]' \
         AND payload->'changes'->'rule_text_version' = '[1, 1]'";
    assert_eq!(api.count(audited).await, 1);

    sqlx::query("UPDATE auth.members SET deleted_at = now() WHERE user_id = $1")
        .bind(nova)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE auth.workspaces SET name = 'Nome Novo'")
        .execute(&pool)
        .await
        .unwrap();
    let kept = api.get("/me/rule-acceptances", nova).await.body;
    assert_eq!(kept["meta"]["total"], 2);
    assert_eq!(kept["data"][0]["hold_days"], 1);
    assert_eq!(kept["data"][1]["hold_days"], 90);
    assert_eq!(kept["data"][1]["workspace_name"], "Imobiliária Inventada");
    let second = api
        .get("/me/rule-acceptances?page=2&per_page=1", nova)
        .await
        .body;
    assert_eq!(second["data"], json!([kept["data"][1]]));
    let others = api.get("/me/rule-acceptances", adm).await.body;
    assert_eq!(others["meta"]["total"], 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_deadline_changed_while_someone_joins_is_never_accepted_unseen(pool: PgPool) {
    let agency = Agency::new(&pool).await;
    let nova = insert_user(&pool, "nova@example.com", "62900000002").await;
    let cookie = agency.invite("nova@example.com", "broker").await;
    let mut owner = pool.begin().await.unwrap();
    sqlx::query("UPDATE auth.workspaces SET hold_days = 180 WHERE id = $1")
        .bind(agency.id)
        .execute(&mut *owner)
        .await
        .unwrap();

    let api = agency.api.clone();
    let waiting = cookie.clone();
    let joining = tokio::spawn(async move {
        let shown = waiting.split(['=', '.']).nth(1).unwrap();
        let body = json!({ "invitation_id": shown, "rule": answer(true, 1, 90) });
        api.call(Method::POST, ACCEPT, Some(nova), Some(&waiting), body)
            .await
    });
    wait_for_a_blocked_query(&pool).await;
    owner.commit().await.unwrap();

    let refused = joining.await.unwrap();
    assert_eq!(
        refused.error(),
        (422, "validation_error", Some("hold_days"))
    );
    let count = |sql| agency.api.count(sql);
    assert_eq!(count("SELECT count(*) FROM auth.members").await, 1);
    let joined = agency
        .join(nova, &cookie, json!({ "rule": answer(true, 1, 180) }))
        .await;
    assert_eq!(joined.status, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn the_migration_only_adds_and_keeps_sessions_and_invitations_working(pool: PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    migrator.run_to(BEFORE_THE_RULE, &pool).await.unwrap();
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let nova = insert_user(&pool, "nova@example.com", "62900000002").await;
    let old = insert_user(&pool, "old@example.com", "62900000003").await;
    let own = insert_workspace(&pool, CPF_A).await;
    let closed = insert_workspace(&pool, CPF_B).await;
    insert_member(&pool, own, ana, Role::Owner).await;
    insert_member(&pool, closed, old, Role::Owner).await;
    for sql in [
        "UPDATE auth.members SET deleted_at = now() WHERE role = 'owner' AND workspace_id IN \
         (SELECT id FROM auth.workspaces WHERE holder_document = '11144477735')",
        "UPDATE auth.workspaces SET deleted_at = now() WHERE holder_document = '11144477735'",
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         VALUES (gen_random_uuid(), 'Imobiliária Inventada', 'agency', 'cnpj', '11222333000181', now(), now())",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let api = Api::new(pool.clone()).await;
    let session = api.session_cookie(ana).await;
    let invitation = Uuid::now_v7();
    let secrets = api.context.secrets.as_ref();
    let token = InvitationToken::generate(secrets, invitation).unwrap();
    sqlx::query(
        "INSERT INTO auth.invitations (id, workspace_id, email, email_normalized, role, token_hash, invited_by, \
         expires_at, created_at, updated_at) \
         VALUES ($1, $2, 'nova@example.com', 'nova@example.com', 'assistant', $3, $4, now() + interval '7 days', now(), now())",
    )
    .bind(invitation)
    .bind(own)
    .bind(token.hash(secrets))
    .bind(ana)
    .execute(&pool)
    .await
    .unwrap();
    let rows = async || {
        let mut rows: Vec<String> = Vec::new();
        for sql in [
            "SELECT concat(ctid, xmin, to_jsonb(t) - 'hold_days' - 'suspended_at' - 'access_epoch') FROM auth.workspaces t ORDER BY id",
            "SELECT concat(ctid, xmin, to_jsonb(t)) FROM auth.members t ORDER BY id",
            "SELECT concat(ctid, xmin, to_jsonb(t)) FROM auth.invitations t ORDER BY id",
            "SELECT concat(ctid, xmin, to_jsonb(t)) FROM auth.sessions t ORDER BY id",
            "SELECT concat(ctid, xmin, to_jsonb(t)) FROM auth.users t ORDER BY id",
        ] {
            rows.extend(
                sqlx::query_scalar::<_, String>(sql)
                    .fetch_all(&pool)
                    .await
                    .unwrap(),
            );
        }
        rows
    };
    let before = rows().await;

    migrator.run(&pool).await.unwrap();

    assert_eq!(rows().await, before);
    assert_eq!(
        api.count("SELECT count(*) FROM auth.workspaces WHERE hold_days IS NOT NULL")
            .await,
        0
    );
    let read = api
        .send(
            Method::GET,
            "/members",
            &session,
            "same-origin",
            Value::Null,
        )
        .await;
    assert_eq!(read.status, StatusCode::OK);
    let joined = api
        .call(
            Method::POST,
            ACCEPT,
            Some(nova),
            Some(&format!("__Host-invitation={}", token.as_str())),
            Value::Null,
        )
        .await;
    assert_eq!(joined.status, StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_new_index_alone_lets_a_person_into_an_account_once(pool: PgPool) {
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let agency = insert_agency(&pool, CNPJ).await;
    let own = insert_workspace(&pool, CPF_A).await;
    insert_member(&pool, agency, ana, Role::Broker).await;
    insert_member(&pool, own, ana, Role::Owner).await;

    let again = sqlx::query(
        "INSERT INTO auth.members (id, workspace_id, kind, user_id, role, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, 'agency', $2, 'admin', now(), now())",
    )
    .bind(agency)
    .bind(ana)
    .execute(&pool)
    .await
    .unwrap_err()
    .into_database_error()
    .unwrap();

    assert_eq!(again.constraint(), Some("members_user_workspace_key"));
}
