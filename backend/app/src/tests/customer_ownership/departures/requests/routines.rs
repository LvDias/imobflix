use customers::{DepartureSwitches, StuckBy, StuckProperty, WaitingEmail, WaitingMailer};

use super::*;

/// One run of what follows a departure, with `DEPARTURE_PACKAGES_ENABLED` on or off.
async fn run(asked: &Asked, is_on: bool) {
    let switches = DepartureSwitches {
        packages: is_on,
        ..DepartureSwitches::default()
    };
    run_at(asked, clock::now(), switches).await;
}

async fn run_at(asked: &Asked, now: time::OffsetDateTime, switches: DepartureSwitches) {
    let mailer = Arc::new(EmailWaitingMailer {
        pool: asked.app.clone(),
        email_gateway: asked.emails.clone(),
        web_url: "https://imobflix.example".into(),
        alert_email: Some(ALERTS.into()),
    });
    let context = CustomersContext {
        departures: switches,
        ..asked.context.clone()
    };
    let packages = customers::package_routines(&context, mailer.clone());
    packages.handle(now).await;
    let routines = customers::departure_routines(&asked.context, mailer);
    routines.handle(now).await;
}

/// The e-mails to the operation about a property that waits, with the same id only once, as the provider sends them.
fn told_of_properties(asked: &Asked) -> Vec<String> {
    let mut told = std::collections::BTreeMap::new();
    for email in asked.emails.sent() {
        if email.to == ALERTS && email.subject.contains("imóvel que saiu") {
            let text = told.entry(email.id).or_insert_with(|| email.text.clone());
            assert_eq!(*text, email.text, "the provider refuses another text");
        }
    }
    told.into_values().collect()
}

/// Before the copy, and again before the arrival.
#[sqlx::test(migrations = false)]
async fn the_operation_is_told_once_a_day_of_a_property_that_waits_for_a_file(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let of = "SELECT format(E'Saída: %s\\nImóvel: %s', departure_id, property_id) FROM properties.departure_properties";
    let of = text(&asked.pool, of).await;
    let (agency, storage) = (asked.agency().await, &asked.context.storage);
    let key = "property-documents/iptu.pdf";
    let file = storage.read(agency, key).await.unwrap().unwrap();
    storage.delete(agency, key).await.unwrap();
    let now = clock::now();
    run(&asked, false).await;
    assert!(told_of_properties(&asked).is_empty(), "turned off");
    let on = DepartureSwitches {
        packages: true,
        ..DepartureSwitches::default()
    };
    run_at(&asked, now, on).await;
    run_at(&asked, now, on).await;
    let told = told_of_properties(&asked);
    assert_eq!(told.len(), 1);
    assert!(told[0].contains(&of), "{}", told[0]);
    assert!(!told[0].contains("iptu") && !told[0].contains("Rui"));
    run_at(&asked, now + time::Duration::days(1), on).await;
    assert_eq!(told_of_properties(&asked).len(), 2);

    let back = storage.put(agency, key, file, "application/pdf");
    back.await.unwrap();
    run_at(&asked, now, on).await;
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");
    assert_eq!(told_of_properties(&asked).len(), 2, "it waits no more");

    let packed = "SELECT departure_id::text || ' ' || storage_key FROM properties.departure_package_files f \
                  JOIN properties.departure_packages k ON k.id = f.package_id WHERE f.kind = 'document'";
    let packed = text(&asked.pool, packed).await;
    let (departure, outside) = packed.split_once(' ').unwrap();
    let departure = departure.parse().unwrap();
    storage.delete(departure, outside).await.unwrap();
    asked.open_account(&asked.people[1]).await;
    run_at(&asked, now + time::Duration::days(2), on).await;
    assert_eq!(told_of_properties(&asked).len(), 3);
}

/// The API runs the same routines every hour. Once could pass by itself, so it is told in the second run.
#[sqlx::test(migrations = false)]
async fn the_operation_is_told_of_a_property_stopped_by_an_error_that_repeats(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let breaks =
        "ALTER TABLE properties.departure_packages ADD CONSTRAINT broken CHECK (content IS NULL)";
    sqlx::query(breaks).execute(&asked.pool).await.unwrap();
    let context = CustomersContext {
        departures: DepartureSwitches {
            packages: true,
            ..DepartureSwitches::default()
        },
        ..asked.context.clone()
    };
    let routines = customers::package_routines(&context, Arc::new(asked.mailer()));
    let told = || {
        let sent = asked.emails.sent().into_iter();
        sent.filter(|email| email.subject.contains("imóvel que saiu"))
            .collect::<Vec<_>>()
    };
    let now = clock::now();
    for expected in [0, 1, 1] {
        routines.handle(now).await;
        assert_eq!(told().len(), expected);
    }
    let of = "SELECT format(E'Saída: %s\\nImóvel: %s', departure_id, property_id) FROM properties.departure_properties";
    let of = text(&asked.pool, of).await;
    let sent = told();
    let email = &sent[0];
    for expected in ["por um erro do sistema", &of] {
        assert!(email.text.contains(expected), "{}", email.text);
    }
    assert!(!email.text.contains("algum arquivo") && !email.text.contains("broken"));

    // After a restart nothing is remembered, and the provider sends the same id only once.
    let restarted = customers::package_routines(&context, Arc::new(asked.mailer()));
    for expected in [1, 2] {
        restarted.handle(now).await;
        assert_eq!(told().len(), expected);
    }
    assert_eq!(told()[1].id, email.id);

    let tomorrow = now + time::Duration::days(1);
    routines.handle(tomorrow).await;
    assert_eq!(told().len(), 3);
    assert_ne!(told()[2].id, email.id);
    let mends = "ALTER TABLE properties.departure_packages DROP CONSTRAINT broken";
    sqlx::query(mends).execute(&asked.pool).await.unwrap();
    routines.handle(tomorrow).await;
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");
    assert_eq!(told().len(), 3, "it waits no more");
}

/// The first try may have gone out before its answer was lost.
#[sqlx::test(migrations = false)]
async fn the_e_mail_of_the_departure_has_another_id_with_another_text_or_address(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let (id, bia) = (Uuid::now_v7(), asked.people[1].user_id);
    let mailer = asked.mailer();
    for (customers, has_properties) in [(2, true), (2, true), (2, false), (1, true)] {
        let told = mailer.tell_who_left(id, bia, customers, has_properties, None);
        told.await.unwrap();
    }
    asked
        .run("UPDATE auth.users SET email = 'outra@example.com' WHERE email = 'bia@example.com'")
        .await;
    mailer.tell_who_left(id, bia, 2, true, None).await.unwrap();
    let sent = asked.emails.sent();
    let mut ids: Vec<Uuid> = sent.iter().rev().take(5).map(|email| email.id).collect();
    assert_eq!(ids[3], ids[4], "the same text is sent only once");
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 4);
}

#[sqlx::test(migrations = false)]
async fn a_request_told_to_another_address_has_another_id(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let mailer = asked.mailer();
    let email = customers::RequestEmail {
        id: Uuid::now_v7(),
        user_id: asked.people[1].user_id,
        departure_id: Uuid::now_v7(),
        agency_name: None,
        answer_until: None,
        contested_before: false,
    };
    for _ in 0..2 {
        mailer.tell_of_request(&email).await.unwrap();
    }
    asked
        .run("UPDATE auth.users SET email = 'outra@example.com' WHERE email = 'bia@example.com'")
        .await;
    mailer.tell_of_request(&email).await.unwrap();
    let sent = asked.emails.sent().split_off(asked.emails.sent().len() - 3);
    assert_eq!(sent[0].id, sent[1].id, "the provider sends it only once");
    assert_eq!(sent[2].to, "outra@example.com");
    assert_ne!(sent[2].id, sent[1].id);
}

#[sqlx::test(migrations = false)]
async fn the_e_mail_to_the_operation_shows_at_most_20_properties(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let day = clock::business_date(clock::now());
    let stuck: Vec<_> = (0..25)
        .map(|n| StuckProperty {
            departure_id: Uuid::now_v7(),
            property_id: Uuid::now_v7(),
            by: if n % 2 == 0 {
                StuckBy::File
            } else {
                StuckBy::System
            },
        })
        .collect();
    for (waiting, shown, more) in [
        (25, 20, Some("E mais 5 imóveis.")),
        (21, 20, Some("E mais 1 imóvel.")),
        (20, 20, None),
    ] {
        let mailer = asked.mailer();
        let sent = mailer.alert_of_properties(day, &stuck[..waiting]).await;
        sent.unwrap();
        let text = asked.emails.sent().pop().unwrap().text;
        assert_eq!(text.matches("Imóvel: ").count(), shown, "{text}");
        assert!(text.contains("algum arquivo") && text.contains("por um erro do sistema"));
        match more {
            Some(more) => assert!(text.contains(more), "{text}"),
            None => assert!(!text.contains("E mais"), "{text}"),
        }
    }
}

/// A try whose answer was lost, and something arrived before the next one: the provider refuses an id that comes back
/// with another text.
#[sqlx::test(migrations = false)]
async fn the_e_mail_of_the_term_has_another_id_with_another_text(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let first = WaitingEmail {
        id: Uuid::now_v7(),
        user_id: asked.people[1].user_id,
        customers: 2,
        has_properties: true,
        last_day: clock::business_date(clock::now()),
    };
    let no_property = WaitingEmail {
        has_properties: false,
        ..first.clone()
    };
    let one_customer = WaitingEmail {
        customers: 1,
        ..first.clone()
    };
    for email in [&first, &first, &no_property, &one_customer] {
        asked.mailer().send(email).await.unwrap();
    }
    let sent = asked.emails.sent();
    let ids: Vec<Uuid> = sent.iter().rev().take(4).map(|email| email.id).collect();
    assert_eq!(ids[2], ids[3], "the same text is sent only once");
    let subject = &sent[sent.len() - 1].subject;
    assert!(
        subject.starts_with("Sua saída: receba tudo até "),
        "{subject}"
    );
    assert!(ids[0] != ids[1] && ids[0] != ids[2] && ids[1] != ids[2]);
}

/// Bia left two agencies, one of them 10 days before.
#[sqlx::test(migrations = false)]
async fn the_e_mail_of_the_departure_says_the_first_last_day_only_while_the_term_is_on(
    pool: PgPool,
) {
    let asked = Asked::begin(pool, 2).await;
    let bia = &asked.people[1];
    let now = clock::now();
    let ago = |days| now - time::Duration::days(days);
    let moved = sqlx::query("UPDATE customers.departures SET user_id = $1").bind(bia.user_id);
    moved.execute(&asked.pool).await.unwrap();
    for (person, left_at) in asked.people[1..].iter().zip([ago(0), ago(10)]) {
        let moved = sqlx::query(
            "UPDATE customers.departure_contacts SET left_at = $2 WHERE departure_id = \
             (SELECT d.id FROM customers.departures d JOIN auth.members m ON m.id = d.member_id WHERE m.user_id = $1)",
        );
        let moved = moved.bind(person.user_id).bind(left_at);
        let moved = moved.execute(&asked.pool).await.unwrap();
        assert_eq!(moved.rows_affected(), 1);
    }
    let told = async |originals, waits| {
        asked
            .run("UPDATE customers.departures SET told_at = NULL, next_tell_at = NULL")
            .await;
        let context = CustomersContext {
            departures: DepartureSwitches {
                packages: true,
                originals,
                waits,
            },
            ..asked.context.clone()
        };
        let notices = customers::departure_notices(&context, Arc::new(asked.mailer()));
        notices.handle(now).await.unwrap();
        asked.emails.sent().pop().unwrap().text
    };
    let account = "https://imobflix.example/criar-conta?tipo=individual\n\n\
         O Imobflix nunca pede sua senha ou código por e-mail.\n";
    let waits = "Você saiu de uma imobiliária, e 2 clientes que você trouxe esperam por você no Imobflix.\n\n";
    let off = format!("{waits}Para receber, crie a sua conta individual. É grátis:\n{account}");
    let until = |left_at| {
        let day = clock::business_date(left_at) + time::Duration::days(90);
        let month = u8::from(day.month());
        format!(
            "{waits}Para receber tudo, crie a sua conta individual até o fim do dia {:02}/{month:02}/{}. Depois, \
             os documentos e arquivos dos clientes podem ser apagados, e não dá para desfazer. A conta é grátis:\n{account}",
            day.day(),
            day.year()
        )
    };
    for (originals, waits) in [(false, false), (true, false), (false, true)] {
        assert_eq!(told(originals, waits).await, off);
    }
    assert_eq!(told(true, true).await, until(ago(10)), "before the copy");
    asked.copy().await;
    assert_eq!(told(true, true).await, until(ago(10)));

    // The first one still waits, without documents.
    asked
        .run(
            "UPDATE customers.departure_packages SET documents_erased_on = now()::date, erased_blocks = '{}' WHERE departure_id = \
             (SELECT departure_id FROM customers.departure_contacts ORDER BY left_at LIMIT 1)",
        )
        .await;
    assert_eq!(told(true, true).await, until(ago(0)));

    // Warned 8 days ago, the term of the first one ended yesterday. The routine did not erase the documents yet.
    asked
        .run("UPDATE customers.departure_packages SET documents_erased_on = NULL, erased_blocks = NULL")
        .await;
    for (over, expected) in [(1_i64, until(ago(0))), (2, off)] {
        let first =
            "SELECT departure_id FROM customers.departure_contacts ORDER BY left_at LIMIT $1";
        for (sql, day) in [
            (
                "UPDATE customers.departure_packages SET warned_on = $2::date, told_days = 7",
                clock::business_date(ago(8)),
            ),
            (
                "UPDATE customers.departure_contacts SET left_at = $2::date",
                clock::business_date(ago(100)),
            ),
        ] {
            let sql = format!("{sql} WHERE departure_id IN ({first})");
            let sql = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(over).bind(day);
            assert_eq!(
                sql.execute(&asked.pool).await.unwrap().rows_affected(),
                over as u64
            );
        }
        assert_eq!(told(true, true).await, expected, "{over} over");
    }
}

/// In the e-mail of the departure and in the one of the term, never how many nor which.
#[sqlx::test(migrations = false)]
async fn who_left_reads_that_the_properties_wait_only_when_one_does(pool: PgPool) {
    const TOO: &str =
        "\n\nOs seus imóveis também esperam e chegam depois dos clientes.\n\nPara receber";
    let asked = Asked::with_a_whole_property(pool).await;
    asked.copy().await;
    let noon = |days| {
        let day = clock::business_time(clock::now() + time::Duration::days(days));
        day.replace_time(time::Time::from_hms(12, 0, 0).unwrap())
    };
    let last = async |days| {
        asked
            .run("UPDATE customers.departures SET told_at = NULL, next_tell_at = NULL")
            .await;
        let mailer = Arc::new(asked.mailer());
        let notices = customers::departure_notices(&asked.context, mailer.clone());
        notices.handle(noon(days)).await.unwrap();
        let notice = asked.emails.sent().pop().unwrap();
        asked
            .run("UPDATE customers.departure_packages SET told_days = NULL")
            .await;
        // None before the first.
        let forgotten = sqlx::query("DELETE FROM customers.departure_wait_emails");
        forgotten.execute(&asked.pool).await.unwrap();
        let before = asked.emails.sent().len();
        let waits = customers::departure_waits(&asked.context, mailer);
        waits.handle(noon(days)).await.unwrap();
        let sent = asked.emails.sent();
        assert_eq!(sent.len(), before + 1, "the one of the term");
        (notice, sent.last().unwrap().clone())
    };
    asked.copy_properties().await;
    let (notice, term) = last(60).await;
    let id = text(&asked.pool, "SELECT id::text FROM properties.properties").await;
    for email in [&notice, &term] {
        assert!(email.text.contains(TOO), "{}", email.text);
        assert!(!email.text.contains(&id), "{}", email.text);
    }

    // Nobody learns by an e-mail that it was erased.
    asked
        .run("UPDATE properties.departure_packages SET content = NULL, erased_at = now()")
        .await;
    let (erased, erased_term) = last(60).await;
    assert_eq!(
        (&erased.text, &erased_term.text),
        (&notice.text, &term.text)
    );

    asked
        .run(
            "UPDATE properties.departure_packages SET erased_at = NULL, arrived_at = now(), \
             arrived_as = property_id",
        )
        .await;
    let (after, term) = last(60).await;
    assert_ne!(after.id, notice.id, "another text has another id");
    for email in [&after, &term] {
        assert!(!email.text.contains("imóveis"), "{}", email.text);
    }
}

/// Each switch alone, on the day after both terms.
#[sqlx::test(migrations = false)]
async fn nothing_is_erased_by_a_term_that_is_off(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    let state = "SELECT format('%s %s', (SELECT count(*) FROM customers.departure_contacts WHERE original_erased_at IS NULL), \
                 (SELECT count(*) FROM customers.departure_packages WHERE told_days IS NULL))";
    // At noon: nobody is told at night.
    let now = clock::business_time(clock::now() + time::Duration::days(100));
    let now = now.replace_time(time::Time::from_hms(12, 0, 0).unwrap());
    let switches = |packages, originals, waits| DepartureSwitches {
        packages,
        originals,
        waits,
    };
    for off in [
        switches(false, false, false),
        switches(true, false, false),
        switches(false, true, true),
        switches(true, false, true),
    ] {
        run_at(&asked, now, off).await;
        assert_eq!(text(&asked.pool, state).await, "1 1", "{off:?}");
    }
    run_at(&asked, now, switches(true, true, false)).await;
    assert_eq!(text(&asked.pool, state).await, "0 1");
    run_at(&asked, now, switches(true, true, true)).await;
    assert_eq!(text(&asked.pool, state).await, "0 0", "told of the term");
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
