use super::*;
use crate::tests::person_record::totp;

const START: &str = "/api/member-departures/start";

fn departing(pool: &PgPool, limits: AuthLimits) -> Router {
    departing_with(pool, limits, Arc::default()).0
}

fn departing_with(
    pool: &PgPool,
    limits: AuthLimits,
    emails: Arc<InMemoryEmailGateway>,
) -> (Router, AuthContext) {
    let auth = AuthContext::new(
        pool.clone(),
        AuthConfig {
            departures_enabled: true,
            limits,
            ..auth_config()
        },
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
        assistant_on(),
        limits,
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
    let told = "SELECT count(*)::text FROM auth.person_events WHERE kind = 'recovery_code_used'";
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
    let (status, answer) = call(router, session, "PATCH", &uri, json!({ "role": "admin" })).await;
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
        call(&router, &of_ana, "PATCH", &uri, json!({ "role": "admin" })),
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
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let caio_id = member_of(&pool, &caio).await;
    promote(&router, &of_ana, caio_id).await;
    register(&router, &of_bia, "Cliente Reservado", Some("me")).await;
    let sent = async || {
        // The routine never ends by itself.
        let routine = auth::send_notices(auth.clone());
        let _ = tokio::time::timeout(Duration::from_millis(500), routine).await;
        let mut sent: Vec<_> = emails
            .sent()
            .into_iter()
            .map(|email| (email.to, email.text))
            .collect();
        sent.sort();
        sent
    };

    let mine = preview(&router, &of_bia, "").await;
    emails.refuse(true);
    let departure = started(&router, &of_bia, body(None, version(&mine), PASSWORD, None)).await;
    assert!(sent().await.is_empty(), "a failed e-mail does not undo it");
    sqlx::query(
        "UPDATE auth.users SET email = 'outra@example.com', email_normalized = 'outra@example.com' \
         WHERE id = $1",
    )
    .bind(bia.user_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE auth.notices SET next_attempt_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    emails.refuse(false);
    let told = sent().await;
    let mut expected = [ana.email, bia.email, caio.email];
    expected.sort_unstable();
    assert_eq!(
        told.iter().map(|(to, _)| to.as_str()).collect::<Vec<_>>(),
        expected
    );
    for (to, text) in &told {
        let page = if to == bia.email {
            "seguranca"
        } else {
            "membros"
        };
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
    let told = sent().await;
    let of_the_second: Vec<_> = told
        .iter()
        .filter(|(_, text)| text.contains("terminou em"))
        .collect();
    assert_eq!(of_the_second.len(), 1, "who confirmed is not told");
    assert_eq!((told.len(), of_the_second[0].0.as_str()), (4, caio.email));
}
