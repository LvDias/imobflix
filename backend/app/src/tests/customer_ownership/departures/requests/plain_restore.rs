use sqlx::Row;

use super::on_leaving::{Before, Left, fields};
use super::*;
use crate::tests::property_owners::anonymize;
use crate::tests::restore::{close_what_nobody_can_check, command_between, run};

const NAME: &str = "Cliente Inventada";
const ARRIVED: &str = "SELECT count(*)::text FROM customers.arrivals";
/// The files that arrived in the individual accounts.
const FILES_THERE: &str = "SELECT count(*)::text FROM customers.contact_documents t \
     JOIN auth.workspaces w ON w.id = t.workspace_id WHERE w.kind = 'individual'";
const FOLLOW_UPS_THERE: &str = "SELECT count(*)::text FROM customers.follow_ups f \
     JOIN auth.workspaces w ON w.id = f.workspace_id WHERE w.kind = 'individual'";
/// Everything that the command of the guide may change.
const WAITING: &str = "SELECT concat( \
     (SELECT json_agg(p ORDER BY p.id) FROM customers.departure_packages p), \
     (SELECT json_agg(f ORDER BY f::text) FROM customers.departure_package_fields f), \
     (SELECT json_agg(f ORDER BY f::text) FROM customers.departure_package_files f), \
     (SELECT json_agg(d ORDER BY d::text) FROM customers.departure_package_deals d))";

impl Asked {
    /// The backup of this instant, already restored in another database.
    pub(super) async fn backup(&self) -> Asked {
        let options = (*self.pool.connect_options()).clone();
        let current = options.get_database().unwrap().to_string();
        let name = format!("restored_{}", Uuid::now_v7().simple());
        let connect = async |database: &str| {
            let options = options.clone().database(database);
            PgPoolOptions::new().connect_with(options).await.unwrap()
        };
        let admin = connect("postgres").await;
        // A database is only copied when nobody is connected to it. The pools connect again by themselves.
        let alone = format!(
            "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '{current}'"
        );
        run(&admin, &alone).await;
        run(
            &admin,
            &format!("CREATE DATABASE {name} TEMPLATE \"{current}\""),
        )
        .await;
        admin.close().await;

        let pool = connect(&name).await;
        let app = app_role_pool(&pool).await;
        let emails = Arc::new(InMemoryEmailGateway::default());
        let auth = auth_context(app.clone(), emails.clone(), Arc::default());
        let mut context = customers_context(&app, &auth);
        context.storage = self.files_that_wait().await;
        let people = self.people.each_ref().map(|person| Person {
            email: person.email,
            user_id: person.user_id,
            workspace_id: person.workspace_id,
        });
        let router = router(app.clone());
        Asked {
            of_ana: people[0].sign_in(&router).await,
            context,
            pool,
            app,
            router,
            emails,
            people,
        }
    }

    /// As the backup has them, because they leave the bucket when the customer arrives.
    async fn files_that_wait(&self) -> Arc<InMemoryStorage> {
        let files: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT p.departure_id, f.storage_key FROM customers.departure_package_files f \
             JOIN customers.departure_packages p ON p.id = f.package_id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        let backup = Arc::new(InMemoryStorage::default());
        for (folder, key) in files {
            let bytes = self.context.storage.read(folder, &key).await.unwrap();
            let kept = backup.put(folder, &key, bytes.unwrap(), "application/pdf");
            kept.await.unwrap();
        }
        backup
    }

    /// Runs what step 4 of the plain restore does about departures, and returns what it shows.
    pub(super) async fn checks_who_left(&self, current: &Asked) -> Vec<String> {
        let commands = command_between("SELECT format('SELECT ''left after the copy''", "\n   SQL");
        let written = run(&current.pool, commands).await;
        let written: Vec<String> = written.iter().map(|row| row.get(0)).collect();
        let shown = run(&self.pool, &written.join("\n")).await;
        let shown = shown.iter().map(|row| {
            let id = (row.len() > 1).then(|| {
                row.try_get::<Uuid, _>(2)
                    .map_or_else(|_| row.get(2), |id| id.to_string())
            });
            [Some(row.get(0)), id]
                .into_iter()
                .flatten()
                .collect::<Vec<String>>()
                .join(" ")
        });
        shown.collect()
    }

    /// The first line of step 4.
    async fn hides_who_was_erased(&self, current: &Asked) {
        let hide = command_between("-c \"SELECT format('UPDATE customers.contacts", "\" \\");
        for line in run(&current.pool, hide.trim_start_matches("-c \"")).await {
            run(&self.pool, &line.get::<String, _>(0)).await;
        }
    }

    pub(super) async fn dropped(self, current: &Asked) {
        let name = self.pool.connect_options();
        let name = name.get_database().unwrap();
        self.app.close().await;
        self.pool.close().await;
        run(&current.pool, &format!("DROP DATABASE {name} WITH (FORCE)")).await;
    }
}

/// Bia left with two customers of the same deal, which has a file with no name. Both wait. Returns who does not have
/// the file, with the number.
async fn two_of_a_deal(pool: PgPool) -> (Asked, Uuid, &'static str) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_ana = people[0].sign_in(&router).await;
    let bia = &people[1];
    let of_bia = bia.sign_in(&router).await;
    let mut contacts = Vec::new();
    for number in CPFS {
        let contact = register(&router, &of_bia, NAME, Some("me")).await;
        let uri = format!("/api/contacts/{contact}");
        let change = json!({ "document": { "type": "cpf", "value": number } });
        let change = with_version(&router, &of_bia, &uri, change).await;
        let (status, answer) = call(&router, &of_bia, "PATCH", &uri, change).await;
        assert_eq!(status, 200, "{answer}");
        contacts.push(contact);
    }
    let sale = closing_questions::sale_of(&router, &of_bia, contacts[0]).await;
    let member_id = member_of(&pool, bia).await;
    let file = Uuid::now_v7();
    let key = format!("contact-documents/{file}.pdf");
    sqlx::query(
        "INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) \
         VALUES ($1, $2, $3, 'co_buyer', 1)",
    )
    .bind(workspace_id)
    .bind(sale)
    .bind(contacts[1])
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO customers.contact_documents (id, workspace_id, deal_id, sender_member_id, kind, \
         file_name, storage_key, content_type, size_bytes, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'other', 'a.pdf', $5, 'application/pdf', 2, now(), now())",
    )
    .bind(file)
    .bind(workspace_id)
    .bind(sale)
    .bind(member_id)
    .bind(&key)
    .execute(&pool)
    .await
    .unwrap();
    for contact in &contacts {
        let next = json!({ "contact_id": contact, "deal_id": sale, "assignee_id": member_id, "action": "Ligar", "due_on": "2027-01-10" });
        create(&router, &of_bia, "/api/follow-ups", next).await;
    }
    let mine = preview(&router, &of_bia, "").await;
    leave(&app, workspace_id, bia, member_id, version(&mine))
        .await
        .unwrap();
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
    let storage = &asked.context.storage;
    let kept = storage.put(workspace_id, &key, b"rg".to_vec(), "application/pdf");
    kept.await.unwrap();
    asked.copy().await;
    asked.open_account(&asked.people[1]).await;
    assert_eq!(asked.copies().await, "agency true true, waits 2");
    // Erased is the one whose package does not have the file: it waits with the other customer.
    let holder: Uuid = sqlx::query_scalar(
        "SELECT p.contact_id FROM customers.departure_package_files f JOIN customers.departure_packages p ON p.id = f.package_id",
    )
    .fetch_one(&asked.pool)
    .await
    .unwrap();
    let place = usize::from(contacts[0] == holder);
    (asked, contacts[place], CPFS[place])
}

/// Only the second customer arrives in the restored version, without the file that may be of the first.
async fn only_the_other_arrives(restored: &Asked, first: Uuid) {
    assert_eq!(restored.copies().await, "agency true true, waits 1");
    restored.arrive().await;
    assert_eq!(text(&restored.pool, ARRIVED).await, "1");
    let arrived: Vec<Uuid> = sqlx::query_scalar(
        "SELECT p.contact_id FROM customers.arrivals a JOIN customers.departure_packages p ON p.id = a.package_id",
    )
    .fetch_all(&restored.pool)
    .await
    .unwrap();
    assert!(!arrived.contains(&first));
    assert_eq!(text(&restored.pool, FILES_THERE).await, "0");
    let deals =
        "SELECT count(*)::text FROM customers.departure_package_deals WHERE content IS NOT NULL";
    assert_eq!(text(&restored.pool, deals).await, "0");
}

#[sqlx::test(migrations = false)]
async fn who_arrived_and_was_erased_after_the_copy_does_not_arrive_again(pool: PgPool) {
    let (current, first, _) = two_of_a_deal(pool).await;
    let restored = current.backup().await;
    current.arrive().await;
    assert_eq!(text(&current.pool, ARRIVED).await, "2");
    assert_ne!(text(&current.pool, FILES_THERE).await, "0");
    assert_ne!(text(&current.pool, FOLLOW_UPS_THERE).await, "0");
    let erased = sqlx::query(
        "UPDATE customers.contacts SET name = 'Cliente removido', deleted_at = now(), anonymized_at = now(), \
         document_type = NULL, document = NULL, whatsapp = '' WHERE id = (SELECT a.contact_id FROM customers.arrivals a \
         JOIN customers.departure_packages p ON p.id = a.package_id WHERE p.contact_id = $1)",
    );
    let erased = erased.bind(first).execute(&current.pool).await.unwrap();
    assert_eq!(erased.rows_affected(), 1);

    assert_eq!(restored.checks_who_left(&current).await, ["CHECKED"]);
    let once = text(&restored.pool, WAITING).await;
    assert_eq!(restored.checks_who_left(&current).await, ["CHECKED"]);
    assert_eq!(text(&restored.pool, WAITING).await, once, "twice");
    let erased =
        "SELECT contact_id::text FROM customers.departure_packages WHERE erased_at IS NOT NULL";
    assert_eq!(text(&restored.pool, erased).await, first.to_string());
    only_the_other_arrives(&restored, first).await;
    assert_eq!(text(&restored.pool, FOLLOW_UPS_THERE).await, "0");
    restored.dropped(&current).await;
}

#[sqlx::test(migrations = false)]
async fn who_was_erased_while_waiting_takes_what_may_be_of_them_from_the_other_customer(
    pool: PgPool,
) {
    let (asked, first, number) = two_of_a_deal(pool).await;
    asked.ask_to_erase(number).await;
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = asked.answer(&asked.people[1], done).await;
    assert_eq!(status, 200, "{answer}");
    asked.arrive().await;
    let arrived: Vec<Uuid> = sqlx::query_scalar(
        "SELECT p.contact_id FROM customers.arrivals a JOIN customers.departure_packages p ON p.id = a.package_id",
    )
    .fetch_all(&asked.pool)
    .await
    .unwrap();
    assert_eq!(arrived.len(), 1);
    assert_ne!(arrived[0], first);
    assert_eq!(text(&asked.pool, FILES_THERE).await, "0");
    assert_eq!(text(&asked.pool, FOLLOW_UPS_THERE).await, "0");
}

#[sqlx::test(migrations = false)]
async fn who_was_erased_while_waiting_does_not_arrive_after_going_back(pool: PgPool) {
    let (current, first, number) = two_of_a_deal(pool).await;
    let restored = current.backup().await;
    current.ask_to_erase(number).await;
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = current.answer(&current.people[1], done).await;
    assert_eq!(status, 200, "{answer}");

    let expected = [
        format!("erased, asked in the agency {first}"),
        "CHECKED".to_owned(),
    ];
    assert_eq!(restored.checks_who_left(&current).await, expected);
    let once = text(&restored.pool, WAITING).await;
    assert_eq!(restored.checks_who_left(&current).await, expected);
    assert_eq!(text(&restored.pool, WAITING).await, once, "twice");
    only_the_other_arrives(&restored, first).await;
    assert_eq!(text(&restored.pool, FOLLOW_UPS_THERE).await, "0");

    // The request recorded again never says that the customer arrived.
    restored.ask_to_erase(number).await;
    let read = restored.read(&restored.people[1]).await;
    assert_eq!(read["has_arrived"], false, "{read}");
    restored.dropped(&current).await;
}

#[sqlx::test(migrations = false)]
async fn only_who_left_after_the_copy_is_shown(pool: PgPool) {
    let current = Asked::begin(pool, 1).await;
    let restored = current.backup().await;
    assert_eq!(restored.checks_who_left(&current).await, ["CHECKED"]);

    let caio = &current.people[2];
    let of_caio = caio.sign_in(&current.router).await;
    let mine = preview(&current.router, &of_caio, "").await;
    let member_id = member_of(&current.pool, caio).await;
    leave(
        &current.app,
        caio.workspace_id,
        caio,
        member_id,
        version(&mine),
    )
    .await
    .unwrap();
    let id: Uuid = sqlx::query_scalar("SELECT id FROM customers.departures WHERE user_id = $1")
        .bind(caio.user_id)
        .fetch_one(&current.pool)
        .await
        .unwrap();
    for _ in 0..2 {
        let shown = restored.checks_who_left(&current).await;
        assert_eq!(
            shown,
            [format!("left after the copy {id}"), "CHECKED".into()]
        );
    }
    restored.dropped(&current).await;
}

/// The agency released the customer after the copy, and then erased what was asked.
#[sqlx::test(migrations = false)]
async fn who_was_held_in_the_copy_is_erased_again_among_the_removed(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let current = &left.asked;
    let restored = current.backup().await;
    let (status, answer) = left.release().await;
    assert_eq!(status, 204, "{answer}");
    current.copy().await;
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = current.answer(left.bia(), done).await;
    assert_eq!(status, 200, "{answer}");
    left.agency_settles(1).await;
    assert_eq!(current.copies().await, "agency false, waits 0");

    restored.hides_who_was_erased(current).await;
    let contact = left.contact;
    let expected = [
        format!("erased, held in the copy {contact}"),
        "CHECKED".to_owned(),
    ];
    assert_eq!(restored.checks_who_left(current).await, expected);
    run(&restored.pool, close_what_nobody_can_check()).await;
    // Only a request erases who another person brought, also among the removed.
    let id = contact.to_string();
    let refused = anonymize(&restored.router, &restored.of_ana, &id, NAME).await;
    assert_eq!(refused, 409);
    let (status, answer) =
        erasure_requests::ask_to_erase(&restored.router, &restored.of_ana, contact, &fields(None))
            .await;
    assert_eq!(status, 201, "{answer}");
    restored.settle(0).await;
    erasure_requests::days_later(&restored.app, 11).await;
    assert_eq!(restored.copies().await, "agency false, waits 0");
    restored.dropped(current).await;
}

/// The request was made and agreed after the copy, so who left records it again.
#[sqlx::test(migrations = false)]
async fn who_was_erased_by_a_request_passed_on_is_erased_again_by_another(pool: PgPool) {
    let current = Asked::begin(pool, 1).await;
    current.copy().await;
    let restored = current.backup().await;
    let contact = "SELECT contact_id::text FROM customers.departure_contacts";
    let contact = text(&current.pool, contact).await;
    current.is_agreed(&contact).await;
    current.broker_requests(0).await;
    assert_eq!(current.copies().await, "agency false, waits 1");

    restored.hides_who_was_erased(&current).await;
    let expected = [
        format!("erased, passed on by the broker {contact}"),
        "CHECKED".to_owned(),
    ];
    assert_eq!(restored.checks_who_left(&current).await, expected);
    assert_eq!(restored.copies().await, "agency true, waits 1");
    restored.is_agreed(&contact).await;
    restored.broker_requests(0).await;
    assert_eq!(restored.copies().await, "agency false, waits 1");
    restored.dropped(&current).await;
}

/// Answered after the copy, before the package that the erasure waits for.
#[sqlx::test(migrations = false)]
async fn who_was_still_to_be_erased_in_the_agency_is_shown(pool: PgPool) {
    let current = Asked::begin(pool, 1).await;
    let restored = current.backup().await;
    current.ask_to_erase(CPFS[0]).await;
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = current.answer(&current.people[1], done).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(current.copies().await, "agency true, waits 0");

    let contact = "SELECT contact_id::text FROM customers.departure_contacts";
    let contact = text(&current.pool, contact).await;
    let expected = [
        format!("not erased yet, asked in the agency {contact}"),
        "CHECKED".to_owned(),
    ];
    assert_eq!(restored.checks_who_left(&current).await, expected);
    restored.ask_to_erase(CPFS[0]).await;
    restored.dropped(&current).await;
}

/// Released and answered after the copy, before the routine of the agency.
#[sqlx::test(migrations = false)]
async fn who_was_held_in_the_copy_and_still_to_be_erased_is_shown(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let current = &left.asked;
    let restored = current.backup().await;
    let (status, answer) = left.release().await;
    assert_eq!(status, 204, "{answer}");
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = current.answer(left.bia(), done).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(current.copies().await, "agency true, waits 0");

    let contact = left.contact;
    let expected = [
        format!("not erased yet, held in the copy {contact}"),
        "CHECKED".to_owned(),
    ];
    assert_eq!(restored.checks_who_left(current).await, expected);
    // Still in Clientes, where the agency asks again.
    run(&restored.pool, close_what_nobody_can_check()).await;
    let (status, answer) =
        erasure_requests::ask_to_erase(&restored.router, &restored.of_ana, contact, &fields(None))
            .await;
    assert_eq!(status, 201, "{answer}");
    restored.dropped(current).await;
}

/// In the copy one of the two had already arrived. The other one was erased later, while waiting.
#[sqlx::test(migrations = false)]
async fn a_deal_that_had_arrived_in_the_copy_is_emptied_with_the_last_who_waits(pool: PgPool) {
    let (current, arrived, number) = two_of_a_deal(pool).await;
    // Without the file, the arrival of who has it fails and runs again later.
    let (folder, key): (Uuid, String) = sqlx::query_as(
        "SELECT p.departure_id, f.storage_key FROM customers.departure_package_files f \
         JOIN customers.departure_packages p ON p.id = f.package_id",
    )
    .fetch_one(&current.pool)
    .await
    .unwrap();
    let storage = &current.context.storage;
    let bytes = storage.read(folder, &key).await.unwrap().unwrap();
    storage.delete(folder, &key).await.unwrap();
    current.arrive().await;
    storage
        .put(folder, &key, bytes, "application/pdf")
        .await
        .unwrap();
    let who = "SELECT p.contact_id::text FROM customers.arrivals a \
         JOIN customers.departure_packages p ON p.id = a.package_id";
    assert_eq!(text(&current.pool, who).await, arrived.to_string());
    let deals = "SELECT format('%s with content, %s arrived', count(content), count(arrived_as)) \
         FROM customers.departure_package_deals";
    assert_eq!(
        text(&current.pool, deals).await,
        "1 with content, 1 arrived"
    );
    let restored = current.backup().await;

    let other = CPFS[usize::from(number == CPFS[0])];
    current.ask_to_erase(other).await;
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = current.answer(&current.people[1], done).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        text(&restored.pool, deals).await,
        "1 with content, 1 arrived"
    );
    for _ in 0..2 {
        restored.checks_who_left(&current).await;
        assert_eq!(
            text(&restored.pool, deals).await,
            "0 with content, 1 arrived"
        );
    }
    assert_eq!(
        text(&current.pool, deals).await,
        "0 with content, 1 arrived"
    );
    restored.arrive().await;
    assert_eq!(text(&restored.pool, ARRIVED).await, "1");
    restored.dropped(&current).await;
}
