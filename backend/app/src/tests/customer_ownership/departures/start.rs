use super::*;
use crate::terms_routes;
use crate::tests::assistant_locks::{operations, stored, with_ids};
use crate::tests::person_record::totp;
use crate::tests::terms::{
    ANNOUNCED, IN_FORCE, WEBHOOK_KEY, assert_the_rest_is_closed_to_who_may_leave, router_asking_for,
};

const START: &str = "/api/member-departures/start";

fn departing(pool: &PgPool, limits: AuthLimits) -> Router {
    departing_with(pool, limits, Arc::default()).0
}

fn departing_with(
    pool: &PgPool,
    limits: AuthLimits,
    emails: Arc<InMemoryEmailGateway>,
) -> (Router, AuthContext) {
    let config = AuthConfig {
        departures_enabled: true,
        limits,
        ..auth_config()
    };
    departing_as(pool, config, emails)
}

fn departing_with_terms(pool: &PgPool, versions: &str) -> Router {
    let config = AuthConfig {
        departures_enabled: true,
        terms: TermsSchedule::parse(versions).unwrap(),
        evolution_webhook_key: Some(WEBHOOK_KEY.into()),
        ..auth_config()
    };
    departing_as(pool, config, Arc::default()).0
}

fn departing_as(
    pool: &PgPool,
    config: AuthConfig,
    emails: Arc<InMemoryEmailGateway>,
) -> (Router, AuthContext) {
    let auth = AuthContext::new(
        pool.clone(),
        config,
        emails,
        Arc::new(InMemoryWhatsAppGateway::default()),
        Arc::new(InMemoryStorage::default()),
    )
    .with_manager_guard(Arc::new(ManagersOfAccount));
    let customers = customers_context(pool, &auth);
    let limits = UploadLimits::default();
    let api = http::router(
        pool.clone(),
        auth.clone(),
        customers,
        crate::tests::sites::configured(pool, []),
        roomy(),
        limits,
        BodyLimits::default(),
    );
    (showing_the_active_account(api), auth)
}

fn body(member: Option<Uuid>, version: &str, password: &str, code: Option<&str>) -> Value {
    json!({ "member_id": member, "version": version, "current_password": password, "code": code })
}

/// The status, the code of the error and the field it is about.
async fn refused(router: &Router, session: &str, body: Value) -> (u16, String, Option<String>) {
    let (status, answer) = call(router, session, "POST", START, body).await;
    let error = &answer["error"];
    let code = error["code"].as_str().unwrap_or_default().to_owned();
    (status, code, error["field"].as_str().map(str::to_owned))
}

fn refusal(status: u16, code: &str, field: Option<&str>) -> (u16, String, Option<String>) {
    (status, code.to_owned(), field.map(str::to_owned))
}

async fn started(router: &Router, session: &str, body: Value) -> Uuid {
    let (status, answer) = call(router, session, "POST", START, body).await;
    assert_eq!(status, 201, "{answer}");
    id_of(&answer)
}

async fn is_active(pool: &PgPool, member_id: Uuid) -> bool {
    sqlx::query_scalar("SELECT deleted_at IS NULL FROM auth.members WHERE id = $1")
        .bind(member_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn departures(pool: &PgPool) -> Vec<(Uuid, Uuid, Uuid)> {
    sqlx::query_as("SELECT id, member_id, ended_by_member_id FROM customers.departures ORDER BY id")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// The recovery codes.
async fn turn_on_second_step(router: &Router, session: &str) -> Vec<String> {
    let secret = second_step_secret(router, session).await;
    confirm_second_step(router, session, &secret).await
}

async fn second_step_secret(router: &Router, session: &str) -> String {
    let body = json!({ "current_password": PASSWORD });
    let (status, answer) = call(router, session, "POST", "/api/two-factor", body).await;
    assert_eq!(status, 200, "{answer}");
    answer["data"]["secret"].as_str().unwrap().to_owned()
}

async fn confirm_second_step(router: &Router, session: &str, secret: &str) -> Vec<String> {
    let body = json!({ "code": totp(secret) });
    let (status, answer) = call(router, session, "POST", "/api/two-factor/confirm", body).await;
    assert_eq!(status, 200, "{answer}");
    serde_json::from_value(answer["data"]["recovery_codes"].clone()).unwrap()
}

#[sqlx::test(migrations = false)]
async fn only_who_may_end_a_membership_starts_a_departure(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let switched_off = router(app.clone());
    let router = departing(&app, AuthLimits::default());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let [ana_id, bia_id, caio_id] = [
        member_of(&pool, &ana).await,
        member_of(&pool, &bia).await,
        member_of(&pool, &caio).await,
    ];
    let mine = preview(&router, &of_bia, "").await;
    let mine = version(&mine);

    let leaves = body(None, mine, PASSWORD, None);
    let off = refused(&switched_off, &of_bia, leaves.clone()).await;
    assert_eq!(off, refusal(409, "refused", None));
    let nobody = Uuid::now_v7();
    for (session, member, expected) in [
        (&of_caio, Some(bia_id), refusal(403, "forbidden", None)),
        (&of_ana, None, refusal(403, "forbidden", None)),
        (&of_ana, Some(ana_id), refusal(403, "forbidden", None)),
        (&of_ana, Some(nobody), refusal(404, "not_found", None)),
    ] {
        let asked = body(member, mine, PASSWORD, None);
        assert_eq!(refused(&router, session, asked).await, expected);
    }
    let wrong = body(None, mine, "outrasenha2?", None);
    assert_eq!(
        refused(&router, &of_bia, wrong).await,
        refusal(422, "validation_error", Some("current_password"))
    );
    let outdated = body(None, "outra", PASSWORD, None);
    assert_eq!(
        refused(&router, &of_bia, outdated).await,
        refusal(409, "conflict", None)
    );
    assert!(departures(&pool).await.is_empty());

    let notices = "SELECT count(*)::text FROM auth.notices";
    assert_eq!(text(&pool, notices).await, "0");

    let of_bia_departure = started(&router, &of_bia, leaves).await;
    let of_leaver = preview(&router, &of_ana, &format!("?member_id={caio_id}")).await;
    let removes = body(Some(caio_id), version(&of_leaver), PASSWORD, None);
    let of_caio_departure = started(&router, &of_ana, removes.clone()).await;
    assert_eq!(
        departures(&pool).await,
        [
            (of_bia_departure, bia_id, bia_id),
            (of_caio_departure, caio_id, ana_id)
        ]
    );
    assert!(!is_active(&pool, bia_id).await && !is_active(&pool, caio_id).await);
    let again = refused(&router, &of_ana, removes).await;
    assert_eq!(again, refusal(404, "not_found", None));
}

#[sqlx::test(migrations = false)]
async fn the_code_is_spent_only_with_the_departure(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = departing(&app, AuthLimits::default());
    let (_, [_, bia, _]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let mine = preview(&router, &of_bia, "").await;
    let mine = version(&mine);
    let codes = turn_on_second_step(&router, &of_bia).await;
    let code = Some(codes[0].as_str());

    for (code, expected) in [
        (None, "validation_error"),
        (Some(" "), "validation_error"),
        (Some("000000000000"), "code_invalid"),
    ] {
        assert_eq!(
            refused(&router, &of_bia, body(None, mine, PASSWORD, code)).await,
            refusal(422, expected, Some("code"))
        );
    }
    let outdated = body(None, "outra", PASSWORD, code);
    assert_eq!(
        refused(&router, &of_bia, outdated).await,
        refusal(409, "conflict", None)
    );
    let used = "SELECT count(*)::text FROM auth.recovery_codes WHERE used_at IS NOT NULL";
    let told = "SELECT count(*)::text FROM auth.person_events WHERE event = 'recovery_code_used'";
    assert_eq!(
        (text(&pool, used).await, text(&pool, told).await),
        ("0".into(), "0".into())
    );

    started(&router, &of_bia, body(None, mine, PASSWORD, code)).await;
    assert_eq!(
        (text(&pool, used).await, text(&pool, told).await),
        ("1".into(), "1".into())
    );
    let audit = text(
        &pool,
        "SELECT string_agg(payload::text, ' ') FROM kernel.outbox",
    )
    .await;
    assert!(!audit.contains(&codes[0]) && !audit.contains(PASSWORD));
}

#[sqlx::test(migrations = false)]
async fn what_was_confirmed_must_still_hold_when_the_wait_ends(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = departing(&app, AuthLimits::default());
    let (_, [_, bia, _]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let bia_id = member_of(&pool, &bia).await;
    let contact = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let mine = preview(&router, &of_bia, "").await;
    let mine = version(&mine);
    let hold = async || {
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
            .bind(contact)
            .execute(&mut *held)
            .await
            .unwrap();
        held
    };

    let held = hold().await;
    let password_changes = async {
        wait_for_locks(&pool, 1).await;
        sqlx::query("UPDATE auth.users SET password_hash = 'outra' WHERE id = $1")
            .bind(bia.user_id)
            .execute(&pool)
            .await
            .unwrap();
        held.commit().await.unwrap();
    };
    let leaving = refused(&router, &of_bia, body(None, mine, PASSWORD, None));
    let (answer, ()) = tokio::join!(leaving, password_changes);
    assert_eq!(
        answer,
        refusal(422, "validation_error", Some("current_password"))
    );
    sqlx::query("UPDATE auth.users SET password_hash = $2 WHERE id = $1")
        .bind(bia.user_id)
        .bind(PASSWORD_HASH)
        .execute(&pool)
        .await
        .unwrap();

    let secret = second_step_secret(&router, &of_bia).await;
    let held = hold().await;
    let second_step_turns_on = async {
        wait_for_locks(&pool, 1).await;
        let codes = confirm_second_step(&router, &of_bia, &secret).await;
        held.commit().await.unwrap();
        codes
    };
    let leaving = refused(&router, &of_bia, body(None, mine, PASSWORD, None));
    let (answer, codes) = tokio::join!(leaving, second_step_turns_on);
    assert_eq!(answer, refusal(422, "validation_error", Some("code")));

    let held = hold().await;
    let code_is_used = async {
        wait_for_locks(&pool, 1).await;
        sqlx::query("UPDATE auth.recovery_codes SET used_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        held.commit().await.unwrap();
    };
    let leaving = refused(
        &router,
        &of_bia,
        body(None, mine, PASSWORD, Some(&codes[0])),
    );
    let (answer, ()) = tokio::join!(leaving, code_is_used);
    assert_eq!(answer, refusal(422, "code_invalid", Some("code")));

    assert!(departures(&pool).await.is_empty());
    assert!(is_active(&pool, bia_id).await);
    let gone = "SELECT count(*)::text FROM customers.contacts WHERE transferred_at IS NOT NULL";
    assert_eq!(text(&pool, gone).await, "0");
}

#[sqlx::test(migrations = false)]
async fn without_the_locks_in_time_nothing_changes_and_the_code_still_serves(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = departing(&app, AuthLimits::default());
    let (_, [_, bia, _]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let contact = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let mine = preview(&router, &of_bia, "").await;
    let codes = turn_on_second_step(&router, &of_bia).await;
    let leaves = body(None, version(&mine), PASSWORD, Some(&codes[0]));

    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
        .bind(contact)
        .execute(&mut *held)
        .await
        .unwrap();
    let waited = refused(&router, &of_bia, leaves.clone());
    let waited = tokio::time::timeout(Duration::from_secs(20), waited).await;
    assert_eq!(waited.unwrap(), refusal(409, "refused", None));
    assert!(departures(&pool).await.is_empty());

    held.rollback().await.unwrap();
    started(&router, &of_bia, leaves).await;
}

/// Who comes back has a new membership.
async fn comes_back(pool: &PgPool, workspace_id: Uuid, person: &Person) -> Uuid {
    let back = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at) \
         VALUES ($1, $2, $3, 'broker', 'agency', now(), now())",
    )
    .bind(back)
    .bind(workspace_id)
    .bind(person.user_id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO auth.rule_acceptances (id, workspace_id, member_id, workspace_name, \
         text_version, hold_days, accepted_at) \
         VALUES ($1, $2, $3, 'Imobiliária Inventada', 1, 90, now())",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(back)
    .execute(pool)
    .await
    .unwrap();
    back
}

async fn promote(router: &Router, session: &str, member_id: Uuid) {
    let uri = format!("/api/members/{member_id}");
    let (status, answer) = call(router, session, "PATCH", &uri, new_role("admin")).await;
    assert_eq!(status, 200, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn an_admin_removes_only_so_many_in_a_day_and_the_owner_has_no_ceiling(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let limits = AuthLimits {
        removals_per_admin: RateLimit::daily("removals_per_admin", 1),
        ..AuthLimits::default()
    };
    let router = departing(&app, limits);
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_caio] = [ana.sign_in(&router).await, caio.sign_in(&router).await];
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    promote(&router, &of_ana, caio_id).await;
    let removes = async |session: &str, member: Uuid| {
        let of_leaver = preview(&router, session, &format!("?member_id={member}")).await;
        body(Some(member), version(&of_leaver), PASSWORD, None)
    };

    // A removal that did not happen does not count.
    let outdated = body(Some(bia_id), "outra", PASSWORD, None);
    assert_eq!(refused(&router, &of_caio, outdated).await.0, 409);
    started(&router, &of_caio, removes(&of_caio, bia_id).await).await;
    let back = comes_back(&pool, workspace_id, &bia).await;
    assert_eq!(
        refused(&router, &of_caio, removes(&of_caio, back).await).await,
        refusal(429, "daily_limit_reached", None)
    );
    assert!(is_active(&pool, back).await);

    started(&router, &of_ana, removes(&of_ana, back).await).await;
    let back = comes_back(&pool, workspace_id, &bia).await;
    started(&router, &of_ana, removes(&of_ana, back).await).await;

    // The ceiling is about removing others.
    let mine = preview(&router, &of_caio, "").await;
    started(
        &router,
        &of_caio,
        body(None, version(&mine), PASSWORD, None),
    )
    .await;
    assert!(!is_active(&pool, caio_id).await);
}

#[sqlx::test(migrations = false)]
async fn every_attempt_counts_for_who_confirms(pool: PgPool) {
    let limits = AuthLimits::default();
    assert_eq!(limits.departures_per_user.max, 10);
    assert_eq!(limits.removals_per_admin.max, 10);
    let app = app_role_pool(&pool).await;
    let limits = AuthLimits {
        departures_per_user: RateLimit::rolling("departures_per_user", 2, time::Duration::HOUR),
        ..limits
    };
    let router = departing(&app, limits);
    let (_, [_, bia, caio]) = agency(&pool).await;
    let [of_bia, of_caio] = [bia.sign_in(&router).await, caio.sign_in(&router).await];
    let outdated = body(None, "outra", PASSWORD, None);
    for (session, expected) in [
        (&of_bia, refusal(409, "conflict", None)),
        (&of_bia, refusal(409, "conflict", None)),
        (&of_bia, refusal(429, "rate_limited", None)),
        (&of_caio, refusal(409, "conflict", None)),
    ] {
        assert_eq!(refused(&router, session, outdated.clone()).await, expected);
    }
}

#[sqlx::test(migrations = false)]
async fn an_admin_who_loses_the_role_during_the_wait_removes_nobody(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = departing(&app, AuthLimits::default());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    promote(&router, &of_ana, caio_id).await;
    let contact = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let of_leaver = preview(&router, &of_caio, &format!("?member_id={bia_id}")).await;
    let removes = body(Some(bia_id), version(&of_leaver), PASSWORD, None);
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
        .bind(contact)
        .execute(&mut *held)
        .await
        .unwrap();
    let loses_the_role = async {
        wait_for_locks(&pool, 1).await;
        sqlx::query("UPDATE auth.members SET role = 'broker' WHERE id = $1")
            .bind(caio_id)
            .execute(&pool)
            .await
            .unwrap();
        held.commit().await.unwrap();
    };
    let (answer, ()) = tokio::join!(refused(&router, &of_caio, removes), loses_the_role);
    assert_eq!(answer, refusal(403, "forbidden", None));
    assert!(departures(&pool).await.is_empty() && is_active(&pool, bia_id).await);
}

#[sqlx::test(migrations = false)]
async fn a_change_of_role_and_a_departure_at_the_same_instant_never_half_happen(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = departing(&app, AuthLimits::default());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let mine = preview(&router, &of_bia, "").await;
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM auth.members ORDER BY id FOR UPDATE")
        .execute(&mut *held)
        .await
        .unwrap();
    let release = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let uri = format!("/api/members/{bia_id}");
    let leaves = body(None, version(&mine), PASSWORD, None);
    let (left, promoted, ()) = tokio::join!(
        call(&router, &of_bia, "POST", START, leaves),
        call(&router, &of_ana, "PATCH", &uri, new_role("admin")),
        release
    );
    let has_left = !is_active(&pool, bia_id).await;
    assert_eq!(left.0 == 201, has_left, "{}", left.1);
    assert!([201, 409].contains(&left.0), "{}", left.1);
    assert!([200, 404, 409].contains(&promoted.0), "{}", promoted.1);
    assert!(left.0 == 201 || promoted.0 == 200, "one of them happens");
    assert_eq!(departures(&pool).await.len(), usize::from(has_left));
}

#[sqlx::test(migrations = false)]
async fn who_left_the_owner_and_the_admins_are_told_at_the_address_of_that_day(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let (router, auth) = departing_with(&app, AuthLimits::default(), emails.clone());
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let caio_id = member_of(&pool, &caio).await;
    promote(&router, &of_ana, caio_id).await;
    register(&router, &of_bia, "Cliente Reservado", Some("me")).await;
    let sent = async |refused| delivered(&pool, &auth, &emails, refused).await;

    let mine = preview(&router, &of_bia, "").await;
    emails.refuse(true);
    let departure = started(&router, &of_bia, body(None, version(&mine), PASSWORD, None)).await;
    assert!(sent(3).await.is_empty(), "a failed e-mail does not undo it");
    sqlx::query(
        "UPDATE auth.users SET email = 'outra@example.com', email_normalized = 'outra@example.com' \
         WHERE id = $1",
    )
    .bind(bia.user_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE auth.workspaces SET name = 'Nome Novo' WHERE id = $1")
        .bind(workspace_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE auth.notices SET next_attempt_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    emails.refuse(false);
    let told = sent(0).await;
    let mut expected = [ana.email, bia.email, caio.email];
    expected.sort_unstable();
    assert_eq!(
        told.iter().map(|(to, _)| to.as_str()).collect::<Vec<_>>(),
        expected
    );
    for (to, text) in &told {
        // Who left does not learn the new name.
        let (page, name) = match to == bia.email {
            true => ("seguranca", "Imobiliária Inventada"),
            false => ("membros", "Nome Novo"),
        };
        assert!(text.contains(&format!("saiu de {name} em")), "{text}");
        assert!(
            text.contains(&format!("/configuracoes/{page}/saidas/{departure}")),
            "{text}"
        );
        assert!(
            !text.contains("Reservado") && !text.contains("cliente"),
            "{text}"
        );
    }

    let of_leaver = preview(&router, &of_ana, &format!("?member_id={caio_id}")).await;
    let removes = body(Some(caio_id), version(&of_leaver), PASSWORD, None);
    started(&router, &of_ana, removes).await;
    let told = sent(0).await;
    let of_the_second: Vec<_> = told
        .iter()
        .filter(|(_, text)| text.contains("terminou em"))
        .collect();
    assert_eq!(of_the_second.len(), 1, "who confirmed is not told");
    assert_eq!((told.len(), of_the_second[0].0.as_str()), (4, caio.email));
}

/// Everything sent until now, by address, once each notice was tried and only `refused` ones wait
/// for the next time.
async fn delivered(
    pool: &PgPool,
    auth: &AuthContext,
    emails: &InMemoryEmailGateway,
    refused: i64,
) -> Vec<(String, String)> {
    let all_tried = async {
        for _ in 0..1_000 {
            let is_done: bool = sqlx::query_scalar(
                "SELECT count(*) = $1 AND count(*) FILTER (WHERE attempts = 0) = 0 FROM auth.notices",
            )
            .bind(refused)
            .fetch_one(pool)
            .await
            .unwrap();
            if is_done {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the notices were not all tried");
    };
    // The routine never ends by itself.
    tokio::select! {
        () = auth::send_notices(auth.clone()) => {}
        () = all_tried => {}
    }
    let sent = emails.sent().into_iter();
    let mut sent: Vec<_> = sent.map(|email| (email.to, email.text)).collect();
    sent.sort();
    sent
}

#[sqlx::test(migrations = false)]
async fn the_owner_is_told_when_an_admin_removes_somebody(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let (router, auth) = departing_with(&app, AuthLimits::default(), emails.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_caio] = [ana.sign_in(&router).await, caio.sign_in(&router).await];
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    promote(&router, &of_ana, caio_id).await;
    sqlx::query("UPDATE auth.users SET name = 'Caio Inventado' WHERE id = $1")
        .bind(caio.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let of_leaver = preview(&router, &of_caio, &format!("?member_id={bia_id}")).await;
    let removes = body(Some(bia_id), version(&of_leaver), PASSWORD, None);
    started(&router, &of_caio, removes).await;

    let told = delivered(&pool, &auth, &emails, 0).await;
    let [(to_owner, of_owner), (to_bia, of_bia)] = &told[..] else {
        panic!("{told:?}");
    };
    assert_eq!((to_owner.as_str(), to_bia.as_str()), (ana.email, bia.email));
    assert!(
        of_owner.contains("Quem confirmou: Caio Inventado."),
        "{of_owner}"
    );
    assert!(!of_bia.contains("Caio Inventado"), "{of_bia}");
}

#[sqlx::test(migrations = false)]
async fn the_same_departure_sent_twice_at_once_happens_once(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = departing(&app, AuthLimits::default());
    let (_, [_, bia, _]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let contact = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let mine = preview(&router, &of_bia, "").await;
    let codes = turn_on_second_step(&router, &of_bia).await;
    let leaves = body(None, version(&mine), PASSWORD, Some(&codes[0]));
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
        .bind(contact)
        .execute(&mut *held)
        .await
        .unwrap();
    let release = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let (one, other, ()) = tokio::join!(
        call(&router, &of_bia, "POST", START, leaves.clone()),
        call(&router, &of_bia, "POST", START, leaves),
        release
    );
    let mut statuses = [one.0, other.0];
    statuses.sort_unstable();
    // The second one waited, and who asked is no longer in the agency.
    assert_eq!(statuses, [201, 403], "{} {}", one.1, other.1);
    assert_eq!(departures(&pool).await.len(), 1);
    let used = "SELECT count(*)::text FROM auth.recovery_codes WHERE used_at IS NOT NULL";
    assert_eq!(text(&pool, used).await, "1");
    let told = "SELECT string_agg(kind, ' ' ORDER BY kind) FROM auth.notices WHERE departure_id IS NOT NULL";
    assert_eq!(text(&pool, told).await, "left_agency member_left");
}

#[sqlx::test(migrations = false)]
async fn of_two_admins_who_remove_each_other_only_one_leaves(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = departing(&app, AuthLimits::default());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    promote(&router, &of_ana, bia_id).await;
    promote(&router, &of_ana, caio_id).await;
    let of_caio_leaving = preview(&router, &of_bia, &format!("?member_id={caio_id}")).await;
    let of_bia_leaving = preview(&router, &of_caio, &format!("?member_id={bia_id}")).await;
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM auth.members ORDER BY id FOR UPDATE")
        .execute(&mut *held)
        .await
        .unwrap();
    let release = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let removes_caio = body(Some(caio_id), version(&of_caio_leaving), PASSWORD, None);
    let removes_bia = body(Some(bia_id), version(&of_bia_leaving), PASSWORD, None);
    let (one, other, ()) = tokio::join!(
        call(&router, &of_bia, "POST", START, removes_caio),
        call(&router, &of_caio, "POST", START, removes_bia),
        release
    );
    let mut statuses = [one.0, other.0];
    statuses.sort_unstable();
    // The second one waited, and who asked is no longer in the agency.
    assert_eq!(statuses, [201, 403], "{} {}", one.1, other.1);
    assert_eq!(departures(&pool).await.len(), 1);
    assert_ne!(
        is_active(&pool, bia_id).await,
        is_active(&pool, caio_id).await
    );
}

/// The agency reads its audit, and must not learn there, nor from the answer or an e-mail, that who
/// left has an account of their own.
#[sqlx::test(migrations = false)]
async fn an_individual_account_changes_nothing_that_the_agency_reads(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let (router, auth) = departing_with(&app, AuthLimits::default(), emails.clone());
    let (_, [_, bia, caio]) = agency(&pool).await;
    let sessions = [bia.sign_in(&router).await, caio.sign_in(&router).await];
    // The first request records the account of the session, before there is another one to choose.
    preview(&router, &sessions[0], "").await;
    let own_id = Uuid::now_v7();
    for sql in [
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         SELECT $1, 'Conta Inventada', 'individual', 'cpf', '11144477735', now(), now() WHERE $2::uuid IS NOT NULL",
        "INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, 'owner', 'individual', now(), now())",
    ] {
        let run = sqlx::query(sql).bind(own_id).bind(bia.user_id);
        run.execute(&pool).await.unwrap();
    }
    let mut seen = Vec::new();
    for (session, person) in sessions.iter().zip([&bia, &caio]) {
        register(&router, session, "Cliente que vai", Some("me")).await;
        let mine = preview(&router, session, "").await;
        sqlx::query("DELETE FROM kernel.outbox")
            .execute(&pool)
            .await
            .unwrap();
        let leaves = body(None, version(&mine), PASSWORD, None);
        let (status, answer) = call(&router, session, "POST", START, leaves).await;
        let departure = id_of(&answer).to_string();
        let answer = answer.to_string().replace(&departure, "id");
        // The ids and the hours differ in any two departures.
        let events = text(
            &pool,
            "SELECT string_agg(event, E'\\n' ORDER BY event) FROM (SELECT event_type || \
             regexp_replace(regexp_replace(payload::text, \
             '[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}', 'id', 'g'), \
             '[0-9]{4}-[0-9]{2}-[0-9]{2}T[^\"]*', 'at', 'g') AS event FROM kernel.outbox) AS events",
        )
        .await;
        sqlx::query("UPDATE auth.notices SET occurred_at = '2026-01-01'")
            .execute(&pool)
            .await
            .unwrap();
        let told: Vec<_> = delivered(&pool, &auth, &emails, 0)
            .await
            .into_iter()
            .filter(|(_, text)| text.contains(&departure))
            .map(|(to, text)| (to == person.email, text.replace(&departure, "id")))
            .collect();
        assert_eq!((status, told.len()), (201, 2), "{answer}");
        assert!(!events.is_empty());
        seen.push((answer, events, told));
    }
    assert_eq!(seen[0], seen[1]);
}

#[sqlx::test(migrations = false)]
async fn before_the_new_terms_only_the_routes_to_leave_open_and_only_about_oneself(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = departing_with_terms(&app, IN_FORCE);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    for session in [&of_ana, &of_bia] {
        assert_the_rest_is_closed_to_who_may_leave(&pool, &router, session).await;
    }

    let routes = operations();
    for (method, path) in terms_routes::OPEN_TO_LEAVE {
        let exists = routes.iter().any(|(m, p)| m == method && p == path);
        assert!(exists, "{method} {path}");
        let (status, body) = call(&router, &of_bia, method, &with_ids(path), json!({})).await;
        assert_ne!(status, 403, "{method} {path}: {body}");
    }

    let before = stored(&pool).await;
    let closed = refusal(403, "terms_outdated", None);
    for session in [&of_ana, &of_bia] {
        for query in [
            format!("member_id={caio_id}"),
            format!("member_id={bia_id}"),
            format!("member%5Fid={caio_id}"),
            String::new(),
        ] {
            let uri = format!("/api/departure-preview?{query}");
            let (status, body) = get_as(&router, session, &uri).await;
            let code = &body["error"]["code"];
            assert_eq!((status.as_u16(), code), (403, &json!("terms_outdated")));
        }
        for member in [caio_id, bia_id] {
            let removes = body(Some(member), "qualquer", PASSWORD, None);
            assert_eq!(refused(&router, session, removes).await, closed);
        }
    }
    assert_eq!(before, stored(&pool).await);
    assert!(departures(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn who_does_not_accept_the_new_terms_sees_the_departure_and_leaves(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let accepted = departing(&app, AuthLimits::default());
    let router = departing_with_terms(&app, IN_FORCE);
    let (_, [_, bia, _]) = agency(&pool).await;
    let of_bia = bia.sign_in(&accepted).await;
    let contact = register(&accepted, &of_bia, "Cliente que vai", Some("me")).await;
    let codes = turn_on_second_step(&accepted, &of_bia).await;
    let code = Some(codes[0].as_str());

    let mine = preview(&router, &of_bia, "").await;
    assert_eq!(mine, preview(&accepted, &of_bia, "").await);
    assert_eq!(mine["goes"]["customers"], 1);
    let list = "/api/departure-preview/customers?group=goes&page=1&per_page=20";
    let (status, listed) = get_as(&router, &of_bia, list).await;
    assert_eq!(
        (status.as_u16(), names(&listed["data"])),
        (200, vec!["Cliente que vai"])
    );
    let one = format!("/api/departure-preview/customers/{contact}");
    assert_eq!(get_as(&router, &of_bia, &one).await.0, 200);

    let mine = version(&mine);
    for (asked, expected) in [
        (
            body(None, mine, "outrasenha2?", code),
            refusal(422, "validation_error", Some("current_password")),
        ),
        (
            body(None, mine, PASSWORD, None),
            refusal(422, "validation_error", Some("code")),
        ),
        (
            body(None, "outra", PASSWORD, code),
            refusal(409, "conflict", None),
        ),
    ] {
        assert_eq!(refused(&router, &of_bia, asked).await, expected);
    }
    assert!(departures(&pool).await.is_empty());

    let acceptances = "SELECT count(*)::text FROM auth.terms_acceptances";
    let before = text(&pool, acceptances).await;
    let bia_id = member_of(&pool, &bia).await;
    let departure = started(&router, &of_bia, body(None, mine, PASSWORD, code)).await;
    assert_eq!(departures(&pool).await, [(departure, bia_id, bia_id)]);
    assert!(!is_active(&pool, bia_id).await);
    assert_eq!(text(&pool, acceptances).await, before);
    assert_the_rest_is_closed_to_who_may_leave(&pool, &router, &of_bia).await;
}

#[sqlx::test(migrations = false)]
async fn the_person_is_told_which_agencies_they_may_leave_before_the_new_terms(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = departing_with_terms(&app, IN_FORCE);
    let (agency_id, [ana, bia, _]) = agency(&pool).await;
    let told = async |router: &Router, session: &str| {
        let (_, me) = get_as(router, session, "/api/me").await;
        let terms = &me["data"]["pending_terms"];
        assert_eq!(terms["outdated"], true);
        let part = |name: &str| terms.get(name).cloned().unwrap_or_default();
        (part("agencies_to_leave"), part("own_account_name"))
    };
    let agencies = json!([{ "id": agency_id, "name": "Imobiliária Inventada" }]);
    let nothing = (Value::Null, Value::Null);

    let of_ana = ana.sign_in(&router).await;
    assert_eq!(told(&router, &of_ana).await, nothing, "the owner");
    let of_bia = bia.sign_in(&router).await;
    let only_the_agency = (agencies.clone(), Value::Null);
    assert_eq!(told(&router, &of_bia).await, only_the_agency);

    let joins = async |role: &str, kind: &str, name: &str, document: &str, suspended: bool| {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, suspended_at, \
             created_at, updated_at) \
             VALUES (gen_random_uuid(), $1, $2, CASE length($3) WHEN 11 THEN 'cpf' ELSE 'cnpj' END, $3, \
             CASE WHEN $4 THEN now() END, now(), now()) RETURNING id",
        )
        .bind(name)
        .bind(kind)
        .bind(document)
        .bind(suspended)
        .fetch_one(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at) \
             VALUES (gen_random_uuid(), $1, $2, $3, $4, now(), now())",
        )
        .bind(id)
        .bind(bia.user_id)
        .bind(role)
        .bind(kind)
        .execute(&pool)
        .await
        .unwrap();
    };
    joins(
        "broker",
        "agency",
        "Imobiliária Suspensa",
        "11444777000161",
        true,
    )
    .await;
    joins(
        "assistant",
        "individual",
        "Conta de Outra Pessoa",
        "11144477735",
        false,
    )
    .await;
    let of_bia = bia.sign_in(&router).await;
    assert_eq!(told(&router, &of_bia).await, only_the_agency);

    joins("owner", "individual", "Conta da Bia", "39053344705", false).await;
    // Signing in with several accounts leaves none active.
    let of_bia = bia.sign_in(&router).await;
    let with_the_own_one = (agencies, json!("Conta da Bia"));
    assert_eq!(told(&router, &of_bia).await, with_the_own_one);

    let switched_off = router_asking_for(&app, IN_FORCE);
    assert_eq!(told(&switched_off, &of_bia).await, nothing);

    let announced = departing_with_terms(&app, ANNOUNCED);
    let (_, me) = get_as(&announced, &of_bia, "/api/me").await;
    let before_the_day = json!({
        "version": "1.0",
        "effective_on": "2999-01-01",
        "outdated": false,
        "active_workspace_id": null,
        "owns_an_account": false,
    });
    assert_eq!(me["data"]["pending_terms"], before_the_day);
}
