use super::*;

/// One run of what follows a departure, with `DEPARTURE_PACKAGES_ENABLED` on or off.
async fn run(asked: &Asked, is_on: bool) {
    let mailer = EmailWaitingMailer {
        pool: asked.app.clone(),
        email_gateway: asked.emails.clone(),
        web_url: "https://imobflix.example".into(),
        alert_email: Some(ALERTS.into()),
    };
    let packages = customers::package_routines(&asked.context, is_on);
    packages.handle(clock::now()).await;
    let routines = customers::departure_routines(&asked.context, Arc::new(mailer));
    routines.handle(clock::now()).await;
}

#[sqlx::test(migrations = false)]
async fn turned_off_nothing_is_copied_and_the_requests_still_run(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.ask_to_erase(CPFS[0]).await;
    let copied = "SELECT count(*)::text FROM customers.departure_packages";
    let told = "SELECT count(told_at)::text FROM customers.departure_requests";
    assert_eq!(text(&asked.pool, told).await, "0");
    run(&asked, false).await;
    assert_eq!(text(&asked.pool, copied).await, "0");
    assert_eq!(
        text(&asked.pool, told).await,
        "1",
        "who left is told anyway"
    );
    run(&asked, true).await;
    assert_eq!(text(&asked.pool, copied).await, "1");
}

#[sqlx::test(migrations = false)]
async fn turned_off_who_left_and_the_agency_are_still_told(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    let (_, found) = asked.looks_for(bia, CPFS[0]).await;
    let contact = found["data"][0]["contact_id"].as_str().unwrap();
    let correction = json!({ "kind": "correction", "note": "O telefone" });
    let (status, answer) = asked.passes_on(bia, contact, correction).await;
    assert_eq!(status, 204, "{answer}");
    sqlx::query("UPDATE customers.broker_requests SET told_on = told_on - 6")
        .execute(&asked.pool)
        .await
        .unwrap();
    let state = "SELECT format('%s %s', (SELECT count(told_at) FROM customers.departures), \
                 (SELECT count(*) FROM customers.broker_requests WHERE told_on > now()::date - 3))";
    assert_eq!(text(&asked.pool, state).await, "0 0");
    run(&asked, false).await;
    assert_eq!(text(&asked.pool, state).await, "1 1");
}

/// The end of the holds, the notices and the e-mails of the requests fail in the database.
#[sqlx::test(migrations = false)]
async fn a_routine_that_fails_does_not_stop_the_others(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.ask_to_erase(CPFS[0]).await;
    assert_eq!(asked.copies().await, "agency true, waits 0");
    for sql in [
        "ALTER TABLE customers.departure_deals RENAME COLUMN held_until TO broken",
        "ALTER TABLE customers.departures RENAME COLUMN told_at TO broken",
        "ALTER TABLE customers.departure_requests RENAME COLUMN next_tell_at TO broken",
    ] {
        sqlx::query(sql).execute(&asked.pool).await.unwrap();
    }
    run(&asked, true).await;
    assert_eq!(asked.emails.sent().len(), 0);
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

#[sqlx::test(migrations = false)]
async fn turned_off_nobody_arrives(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    asked.open_account(&asked.people[1]).await;
    let arrived = "SELECT count(*)::text FROM customers.arrivals";
    run(&asked, false).await;
    assert_eq!(text(&asked.pool, arrived).await, "0");
    run(&asked, true).await;
    assert_eq!(text(&asked.pool, arrived).await, "1");
}

#[sqlx::test(migrations = false)]
async fn turned_off_no_hold_ends_by_its_term(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_bia = people[1].sign_in(&router).await;
    let contact = closing_questions::complete(&router, &of_bia, CPFS[0]).await;
    let sale = closing_questions::sale_of(&router, &of_bia, contact).await;
    let account = (workspace_id, &people);
    let of_ana = leave_holding(&pool, (&router, &app), account, &[sale]).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(app.clone(), emails.clone(), Arc::default());
    let asked = Asked {
        context: customers_context(&app, &auth),
        pool,
        app,
        router,
        emails,
        of_ana,
        people,
    };
    let held = "SELECT status FROM customers.departure_deals";
    assert_eq!(text(&asked.pool, held).await, "held");
    sqlx::query("UPDATE customers.departure_deals SET held_until = held_until - 200")
        .execute(&asked.pool)
        .await
        .unwrap();
    run(&asked, false).await;
    assert_eq!(text(&asked.pool, held).await, "held");
    run(&asked, true).await;
    assert_ne!(text(&asked.pool, held).await, "held");
}
