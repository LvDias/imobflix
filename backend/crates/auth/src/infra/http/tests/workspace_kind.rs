use sqlx::PgConnection;

use super::*;
use crate::test_support::insert_agency;

const CNPJ: &str = "11222333000181";
const CPF_C: &str = "39053344705";
const BEFORE_THE_KIND: i64 = 20261222120000;

async fn own(
    conn: &mut PgConnection,
    workspace: Uuid,
    user: Uuid,
    kind: &str,
) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO auth.members (id, workspace_id, kind, user_id, role, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'owner', now(), now())",
    )
    .bind(Uuid::now_v7())
    .bind(workspace)
    .bind(kind)
    .bind(user)
    .execute(conn)
    .await
    .map(|_| ())
    .map_err(|error| {
        let error = error.into_database_error().unwrap();
        error.constraint().unwrap().to_string()
    })
}

async fn rows(pool: &PgPool) -> Vec<String> {
    let mut rows = Vec::new();
    for sql in [
        "SELECT concat(ctid, xmin, to_jsonb(w) - 'kind' - 'hold_days' - 'suspended_at' - 'access_epoch') FROM auth.workspaces w ORDER BY id",
        "SELECT concat(ctid, xmin, to_jsonb(m) - 'kind') FROM auth.members m ORDER BY id",
    ] {
        rows.extend(
            sqlx::query_scalar::<_, String>(sql)
                .fetch_all(pool)
                .await
                .unwrap(),
        );
    }
    rows
}

#[sqlx::test(migrations = false)]
async fn the_migration_makes_old_accounts_individual_without_touching_a_row(pool: PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    migrator.run_to(BEFORE_THE_KIND, &pool).await.unwrap();
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    let caio = insert_user(&pool, "caio@example.com", "62900000003").await;
    for sql in [
        "INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at) \
         SELECT gen_random_uuid(), 'Conta ' || document, 'cpf', document, now(), now() \
         FROM unnest(ARRAY['52998224725', '11144477735']) document",
        "INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at, deleted_at) \
         VALUES (gen_random_uuid(), 'Conta encerrada', 'cnpj', '11222333000181', now(), now(), now())",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    for (user, document, role, ended) in [
        (ana, CPF_A, "owner", false),
        (bia, CPF_B, "owner", false),
        (caio, CPF_A, "broker", false),
        (caio, CPF_B, "admin", true),
        (caio, CNPJ, "owner", true),
    ] {
        sqlx::query(
            "INSERT INTO auth.members (id, workspace_id, user_id, role, created_at, updated_at, deleted_at) \
             SELECT gen_random_uuid(), id, $1, $3, now(), now(), CASE WHEN $4 THEN now() END \
             FROM auth.workspaces WHERE holder_document = $2",
        )
        .bind(user)
        .bind(document)
        .bind(role)
        .bind(ended)
        .execute(&pool)
        .await
        .unwrap();
    }
    let before = rows(&pool).await;
    assert_eq!(before.len(), 8);

    migrator.run(&pool).await.unwrap();

    assert_eq!(rows(&pool).await, before);
    for sql in [
        "SELECT count(*) FROM auth.workspaces WHERE kind = 'individual'",
        "SELECT count(*) - 2 FROM auth.members WHERE kind = 'individual'",
    ] {
        let individual: i64 = sqlx::query_scalar(sql).fetch_one(&pool).await.unwrap();
        assert_eq!(individual, 3, "{sql}");
    }

    let api = Api::new(pool.clone()).await;
    let nova = insert_user(&pool, "nova@example.com", "62900000004").await;
    let repeated = api.create_workspace(nova, CPF_A).await;
    assert_eq!(
        repeated.error(),
        (422, "validation_error", Some("document"))
    );
    let second = insert_workspace(&pool, CPF_C).await;
    let mut conn = pool.acquire().await.unwrap();
    assert_eq!(
        own(&mut conn, second, ana, "individual").await.unwrap_err(),
        "members_individual_owner_key"
    );
    own(&mut conn, second, caio, "individual").await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn the_database_lets_only_one_of_two_simultaneous_individual_accounts_in(pool: PgPool) {
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    let first = insert_workspace(&pool, CPF_A).await;
    let second = insert_workspace(&pool, CPF_B).await;
    let agency = insert_agency(&pool, CNPJ).await;
    let mut winner = pool.begin().await.unwrap();
    own(&mut winner, first, ana, "individual").await.unwrap();

    let other = pool.clone();
    let losing = tokio::spawn(async move {
        let mut conn = other.acquire().await.unwrap();
        own(&mut conn, second, ana, "individual").await
    });
    wait_for_a_blocked_query(&pool).await;
    winner.commit().await.unwrap();

    assert_eq!(
        losing.await.unwrap().unwrap_err(),
        "members_individual_owner_key"
    );
    let mut conn = pool.acquire().await.unwrap();
    assert_eq!(
        own(&mut conn, agency, bia, "individual").await.unwrap_err(),
        "members_workspace_kind_fkey"
    );
    own(&mut conn, agency, ana, "agency").await.unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn simultaneous_creations_with_other_documents_leave_one_account(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    api.create_workspace(bia, CPF_B).await;

    let documents = [
        ("cpf", CPF_A),
        ("cnpj", CNPJ),
        ("cpf", CPF_C),
        ("cnpj", "12ABC34501DE35"),
    ];
    let replies = all(documents.map(|(document_type, document)| {
        let api = api.clone();
        let body =
            json!({ "name": "Ana Imóveis", "document_type": document_type, "document": document });
        async move { api.post("/workspaces", ana, body).await }
    }))
    .await;

    let created = replies.iter().filter(|r| r.status == StatusCode::CREATED);
    assert_eq!(created.count(), 1);
    for reply in replies.iter().filter(|r| r.status != StatusCode::CREATED) {
        assert_eq!(reply.error(), (409, "conflict", None));
    }
    let taken = api.create_workspace(ana, CPF_B).await;
    let free = api.create_workspace(ana, "11122233396").await;
    assert_eq!(taken.error(), (409, "conflict", None));
    assert_eq!(taken.body, free.body);
    assert_eq!(api.count("SELECT count(*) FROM auth.workspaces").await, 2);
    let without_owner = "SELECT count(*) FROM auth.workspaces w WHERE NOT EXISTS \
         (SELECT 1 FROM auth.members m WHERE m.workspace_id = w.id AND m.role = 'owner')";
    assert_eq!(api.count(without_owner).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_agency_is_not_created_while_turned_off(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let body = |kind: Value| json!({ "kind": kind, "name": "Conta Inventada", "document_type": "cnpj", "document": CNPJ });

    let me = api.get("/me", ana).await.body;
    assert_eq!(me["data"]["agency_creation_enabled"], false);
    let refused = api.post("/workspaces", ana, body(json!("agency"))).await;
    let unknown = api.post("/workspaces", ana, body(json!("team"))).await;

    assert_eq!(refused.error(), (403, "agency_unavailable", None));
    assert_eq!(unknown.error(), (422, "validation_error", Some("kind")));
    assert_eq!(api.count("SELECT count(*) FROM auth.workspaces").await, 0);
    assert_eq!(api.count("SELECT count(*) FROM kernel.outbox").await, 0);
    let individual = api.post("/workspaces", ana, body(Value::Null)).await;
    assert_eq!(individual.status, StatusCode::CREATED);
    let me = api.get("/me", ana).await.body;
    assert_eq!(me["data"]["workspaces"][0]["kind"], "individual");
}

#[sqlx::test(migrations = "./migrations")]
async fn accounts_with_the_same_name_differ_by_kind_and_role(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let own = insert_workspace(&pool, CPF_A).await;
    let agency = insert_agency(&pool, CNPJ).await;
    sqlx::query("UPDATE auth.workspaces SET name = 'Conta Inventada'")
        .execute(&pool)
        .await
        .unwrap();
    insert_member(&pool, own, ana, Role::Owner).await;
    insert_member(&pool, agency, ana, Role::Broker).await;

    let me = api.get("/me", ana).await.body;

    let mut expected = [
        json!({ "id": own, "name": "Conta Inventada", "kind": "individual", "role": "owner", "is_suspended": false }),
        json!({ "id": agency, "name": "Conta Inventada", "kind": "agency", "role": "broker", "is_suspended": false }),
    ];
    expected.sort_by_key(|account| account["id"].to_string());
    assert_eq!(me["data"]["workspaces"], json!(expected));
}

#[sqlx::test(migrations = "./migrations")]
async fn an_agency_invites_only_brokers_and_admins_and_removes_nobody_yet(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let agency = insert_agency(&pool, CNPJ).await;
    let mut people = Vec::new();
    for (index, role) in [Role::Owner, Role::Admin, Role::Broker]
        .into_iter()
        .enumerate()
    {
        let email = format!("{}@example.com", role.as_str());
        let user = insert_user(&pool, &email, &format!("6290000000{index}")).await;
        people.push((user, insert_member(&pool, agency, user, role).await));
    }
    let [(owner, _), (admin, _), (broker, broker_member)] = people[..] else {
        unreachable!()
    };

    for manager in [owner, admin] {
        let refused = api.invite(manager, "nova@example.com", "assistant").await;
        assert_eq!(refused.error(), (422, "validation_error", Some("role")));
        let path = format!("/members/{broker_member}");
        let removed = api
            .call(Method::DELETE, &path, Some(manager), None, Value::Null)
            .await;
        assert_eq!(removed.error(), (409, "refused", None));
    }
    let finance = api.invite(owner, "nova@example.com", "finance").await;
    assert_eq!(finance.error(), (422, "validation_error", Some("role")));
    let by_broker = api.invite(broker, "nova@example.com", "broker").await;
    assert_eq!(by_broker.error(), (403, "forbidden", None));
    assert_eq!(api.get("/members", owner).await.body["meta"]["total"], 3);

    let invited = api.invite(admin, "nova@example.com", "broker").await;
    assert_eq!(invited.status, StatusCode::CREATED);
    let (_, opened) = api.open_last_invitation(None).await;
    assert_eq!(opened.body["data"]["workspace_kind"], "agency");
}

#[sqlx::test(migrations = "./migrations")]
async fn an_agency_is_created_once_and_joined_through_an_invitation(pool: PgPool) {
    let mut context = context(pool.clone());
    context.config.agency_creation_enabled = true;
    let api = Api::with(context).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let nova = insert_user(&pool, "nova@example.com", "62900000002").await;
    let body = json!({ "kind": "agency", "name": "Imobiliária Inventada", "document_type": "cnpj", "document": CNPJ });

    let me = api.get("/me", ana).await.body;
    assert_eq!(me["data"]["agency_creation_enabled"], true);
    let created = api.post("/workspaces", ana, body.clone()).await;
    let repeated = api.post("/workspaces", ana, body).await;

    assert_eq!(created.status, StatusCode::CREATED);
    assert_eq!(repeated.body, created.body);
    assert_eq!(api.count("SELECT count(*) FROM auth.workspaces").await, 1);
    let audited = "SELECT count(*) FROM kernel.outbox WHERE payload->>'entity' = 'workspace' \
         AND payload->'changes'->>'hold_days' = '90'";
    assert_eq!(api.count(audited).await, 1);
    let invited = api.invite(ana, "nova@example.com", "broker").await;
    assert_eq!(invited.status, StatusCode::CREATED);
    let (token, _) = api.open_last_invitation(None).await;
    let cookie = format!("__Host-invitation={token}");
    let path = "/opened-invitation/accept";
    let joined = api
        .call(
            Method::POST,
            path,
            Some(nova),
            Some(&cookie),
            json!({
                "invitation_id": invited.body["data"]["id"],
                "rule": { "accepted": true, "text_version": 1, "hold_days": 90 },
            }),
        )
        .await;
    assert_eq!(joined.status, StatusCode::OK);
    for (user, role) in [(ana, "owner"), (nova, "broker")] {
        let me = api.get("/me", user).await.body;
        assert_eq!(me["data"]["workspaces"][0]["kind"], "agency");
        assert_eq!(me["data"]["workspaces"][0]["role"], role);
    }
    let kinds = "SELECT count(*) FROM auth.members WHERE kind = 'agency'";
    assert_eq!(api.count(kinds).await, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn properties_show_only_when_turned_on_and_in_an_agency_with_its_own_key(pool: PgPool) {
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    let nova = insert_user(&pool, "nova@example.com", "62900000003").await;
    let own = insert_workspace(&pool, CPF_A).await;
    let agency = insert_agency(&pool, CNPJ).await;
    let caio = insert_user(&pool, "caio@example.com", "62900000004").await;
    let duda = insert_user(&pool, "duda@example.com", "62900000005").await;
    insert_member(&pool, own, ana, Role::Owner).await;
    insert_member(&pool, own, caio, Role::Assistant).await;
    insert_member(&pool, own, duda, Role::Finance).await;
    insert_member(&pool, agency, bia, Role::Owner).await;
    for (is_on, part, in_agency) in [
        (true, true, false),
        (true, false, true),
        (false, true, true),
        (false, false, false),
    ] {
        // One without the other: neither turns the other on.
        let (developments, months) = (part, !part);
        let mut context = context(pool.clone());
        context.config.properties_enabled = is_on;
        context.config.developments_enabled = developments;
        context.config.development_units_enabled = true;
        context.config.rental_months_enabled = months;
        context.config.ad_texts_enabled = part;
        context.config.rental_fees_enabled = true;
        context.config.transfer_shares_enabled = true;
        context.config.agency_properties_enabled = in_agency;
        let api = Api::with(context).await;
        for (person, expected) in [
            (ana, is_on),
            (caio, is_on),
            (duda, is_on),
            (bia, is_on && in_agency),
            (nova, false),
        ] {
            let me = api.get("/me", person).await.body;
            assert_eq!(me["data"]["properties_enabled"], expected, "{is_on}");
            let registers = &me["data"]["can_register_properties"];
            assert_eq!(registers, expected && person != duda, "{is_on}");
            let shown = &me["data"]["developments_enabled"];
            assert_eq!(
                shown,
                expected && person != bia && developments,
                "{is_on} {part}"
            );
            // Only with the developments.
            assert_eq!(&me["data"]["development_units_enabled"], shown);
            let shown = &me["data"]["rental_months_enabled"];
            assert_eq!(shown, expected && person != bia && months, "{is_on} {part}");
            // Never without the months, although its own switch is on.
            assert_eq!(&me["data"]["rental_fees_enabled"], shown, "{is_on} {part}");
            // The same, and left out when it is off.
            let shares = me["data"].get("transfer_shares_enabled");
            assert_eq!(shares, (shown == true).then_some(shown), "{is_on} {part}");
            // Also in an agency that has the properties, and left out when it is off.
            let shown = me["data"].get("ad_texts_enabled");
            let expected = (expected && part).then_some(json!(true));
            assert_eq!(shown, expected.as_ref(), "{is_on} {part}");
        }
    }
}

async fn shows_site(api: &Api, user: Uuid) -> bool {
    let me = api.get("/me", user).await.body;
    match me["data"].get("site_enabled") {
        Some(shown) => shown.as_bool().unwrap(),
        None => false,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_site_shows_only_in_an_individual_account_that_was_let_in(pool: PgPool) {
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    let caio = insert_user(&pool, "caio@example.com", "62900000003").await;
    let duda = insert_user(&pool, "duda@example.com", "62900000004").await;
    let nova = insert_user(&pool, "nova@example.com", "62900000005").await;
    let let_in = insert_workspace(&pool, CPF_A).await;
    let other = insert_workspace(&pool, CPF_B).await;
    let agency = insert_agency(&pool, CNPJ).await;
    insert_member(&pool, let_in, ana, Role::Owner).await;
    insert_member(&pool, let_in, duda, Role::Assistant).await;
    insert_member(&pool, other, bia, Role::Owner).await;
    insert_member(&pool, agency, caio, Role::Owner).await;

    for (properties, accounts, expected) in [
        (true, Some(vec![let_in, agency]), true),
        (false, Some(vec![let_in, agency]), false),
        (true, Some(vec![]), false),
    ] {
        let mut context = context(pool.clone());
        context.config.properties_enabled = properties;
        context.config.agency_properties_enabled = properties;
        let api = Api::with(context.with_site_accounts(accounts)).await;
        for (person, expected) in [
            (ana, expected),
            (duda, expected),
            (bia, false),
            (caio, false),
            (nova, false),
        ] {
            assert_eq!(shows_site(&api, person).await, expected, "{properties}");
        }
    }

    // Every individual one: also the one that no list has, and never an agency.
    let mut context = context(pool.clone());
    context.config.properties_enabled = true;
    context.config.agency_properties_enabled = true;
    let api = Api::with(context.clone().with_site_accounts(None)).await;
    for (person, expected) in [(ana, true), (bia, true), (caio, false), (nova, false)] {
        assert_eq!(shows_site(&api, person).await, expected);
    }

    let api = Api::with(context.with_site_accounts(Some(vec![let_in, other]))).await;
    assert!(shows_site(&api, bia).await);
    sqlx::query("UPDATE auth.workspaces SET suspended_at = now() WHERE id = $1")
        .bind(other)
        .execute(&pool)
        .await
        .unwrap();
    let me = api.get("/me", bia).await.body;
    assert_eq!(me["data"]["workspaces"][0]["is_suspended"], true);
    assert!(!shows_site(&api, bia).await);
    assert!(shows_site(&api, ana).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_site_follows_the_account_that_is_open(pool: PgPool) {
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let let_in = insert_workspace(&pool, CPF_A).await;
    let other = insert_workspace(&pool, CPF_B).await;
    insert_member(&pool, let_in, ana, Role::Owner).await;
    insert_member(&pool, other, ana, Role::Assistant).await;
    let mut context = context(pool.clone());
    context.config.properties_enabled = true;
    let api = Api::with(context.with_site_accounts(Some(vec![let_in]))).await;

    let session = api.session_cookie(ana).await;
    for (open, expected) in [(let_in, Some(true)), (other, None), (let_in, Some(true))] {
        let choice = json!({ "workspace_id": open });
        let path = "/active-workspace";
        api.send(Method::PUT, path, &session, "same-origin", choice)
            .await;
        let me = api
            .send(Method::GET, "/me", &session, "same-origin", Value::Null)
            .await
            .body;
        assert_eq!(me["data"]["workspace"]["id"], open.to_string());
        let shown = me["data"].get("site_enabled").map(|shown| shown == true);
        assert_eq!(shown, expected);
    }
}
