use super::account_closure::{self, ASKED};
use super::restore::{KEEP, empty_database, run};
use super::*;

/// An open request for the property of this code, which is also the last part of the ids.
fn asked(code: u32, captor: Uuid, asker: Uuid) -> String {
    format!(
        "INSERT INTO catalogue.address_requests (id, action_id, offer_id, property_code, captor_workspace_id, \
         asker_workspace_id, asked_by_member_id, asker_name, asker_creci, asker_whatsapp, reason, status, asked_at, \
         expires_at, reader_epoch, captor_epoch, asker_epoch, version) \
         VALUES ('{id}', '{id}', '{id}', {code}, '{captor}', '{asker}', gen_random_uuid(), 'Pessoa Inventada', \
         'GO-00000', '+5562900000001', 'customer', 'open', now(), now() + interval '7 days', 0, 0, 0, 1)",
        id = Uuid::from_u128(code.into()),
    )
}

const RELEASED: &str = "status = 'released', answered_at = now(), answered_by_member_id = gen_random_uuid(), \
     owner_agreed_version = 1, released_until = (now() AT TIME ZONE 'America/Sao_Paulo')::date + 30";
const REFUSED: &str = "status = 'refused', asker_whatsapp = NULL, answered_at = now(), \
     answered_by_member_id = gen_random_uuid()";

fn changed(code: u32, set: &str) -> String {
    let id = Uuid::from_u128(code.into());
    format!("UPDATE catalogue.address_requests SET {set} WHERE id = '{id}'")
}

fn opened(code: u32) -> String {
    let id = Uuid::from_u128(code.into());
    format!(
        "INSERT INTO catalogue.address_openings VALUES ('{id}', '2027-01-10', gen_random_uuid())"
    )
}

/// The constraint that refused it.
async fn refused_by(pool: &PgPool, sql: &str) -> Option<String> {
    let error = sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(pool)
        .await
        .err()?;
    let error = error.into_database_error().unwrap();
    Some(error.constraint().unwrap_or(error.message()).to_string())
}

async fn lines(pool: &PgPool, sql: &'static str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_a_request_that_does_not_make_sense(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    run(&pool, &asked(1, ana, bia)).await;
    let ended = "status = 'ended', asker_whatsapp = NULL, ended_at = now(), end_cause = 'captor'";
    let without_the_owner = RELEASED.replace("owner_agreed_version = 1, ", "");
    let too_long = RELEASED.replace("+ 30", "+ 31");
    let already_over = RELEASED.replace("+ 30", "- 1");
    for (set, constraint) in [
        ("captor_workspace_id = asker_workspace_id", "two_accounts"),
        ("asked_by_member_id = NULL", "asker_is_whole"),
        (
            "asker_workspace_id = NULL, asked_by_member_id = NULL",
            "live_has_asker",
        ),
        ("property_code = 0", "property_code_check"),
        ("asker_whatsapp = '62 90000-0001'", "asker_whatsapp_check"),
        ("reason = 'other'", "reason_check"),
        ("status = 'paused', asker_whatsapp = NULL", "status_check"),
        ("status = 'withdrawn'", "whatsapp_only_while_live"),
        (
            "status = 'refused', answered_at = now()",
            "whatsapp_only_while_live",
        ),
        (
            "status = 'refused', asker_whatsapp = NULL",
            "refused_has_answer",
        ),
        ("expires_at = asked_at", "expires_after_asked"),
        ("end_cause = 'captor'", "end_has_cause"),
        (
            "status = 'cancelled', asker_whatsapp = NULL, ended_at = now()",
            "end_has_cause",
        ),
        (
            "status = 'cancelled', asker_whatsapp = NULL, ended_at = now(), end_cause = 'other'",
            "end_cause_check",
        ),
        (
            "status = 'cancelled', asker_whatsapp = NULL, end_cause = 'date'",
            "end_has_day",
        ),
        ("ended_at = now()", "end_has_day"),
        (ended, "released_is_whole"),
        (without_the_owner.as_str(), "released_is_whole"),
        (too_long.as_str(), "release_is_short"),
        (already_over.as_str(), "release_is_short"),
    ] {
        let refused = refused_by(&pool, &changed(1, set)).await;
        let expected = Some(format!("address_requests_{constraint}"));
        assert_eq!(refused, expected, "{set}");
    }

    let again = asked(2, ana, bia).replace(
        &format!("'{0}', '{0}', '{0}'", Uuid::from_u128(2)),
        &format!(
            "'{}', '{}', '{}'",
            Uuid::from_u128(2),
            Uuid::from_u128(2),
            Uuid::from_u128(1)
        ),
    );
    let live = Some("address_requests_live_key".to_string());
    assert_eq!(refused_by(&pool, &again).await, live);
    assert_eq!(refused_by(&pool, &changed(1, RELEASED)).await, None);
    assert_eq!(refused_by(&pool, &again).await, live);
    assert_eq!(refused_by(&pool, &changed(1, ended)).await, None);
    assert_eq!(refused_by(&pool, &again).await, None);
    let same_action = format!("action_id = '{}'", Uuid::from_u128(1));
    assert_eq!(
        refused_by(&pool, &changed(2, &same_action))
            .await
            .as_deref(),
        Some("address_requests_action_key")
    );
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_a_wrong_or_repeated_line_of_the_other_tables(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    run(&pool, &asked(1, ana, bia)).await;
    run(&pool, &opened(1)).await;
    let participant = |whatsapp: &str, rules: u8| {
        format!(
            "INSERT INTO catalogue.participants VALUES ('{ana}', '{whatsapp}', {rules}, now(), gen_random_uuid(), 1)"
        )
    };
    let reading = format!(
        "INSERT INTO catalogue.readings VALUES ('{ana}', '{bia}', '2027-01-10', gen_random_uuid(), now())"
    );
    let showing = format!("INSERT INTO catalogue.showings VALUES ('{ana}', '{bia}', '2027-01-10')");
    let total = |pages: i8, shown: i8, opened: i8| {
        format!(
            "INSERT INTO catalogue.daily_totals VALUES ('{ana}', '2027-01-10', {pages}, {shown}, {opened})"
        )
    };
    for sql in [&reading, &showing, &total(1, 1, 1)] {
        run(&pool, sql).await;
    }
    for (sql, constraint) in [
        (opened(1), "address_openings_pkey"),
        (opened(2), "address_openings_request_id_fkey"),
        (
            participant("62900000001", 1),
            "participants_partner_whatsapp_check",
        ),
        (
            participant("+5562900000001", 0),
            "participants_rules_version_check",
        ),
        (reading, "readings_pkey"),
        (showing, "showings_pkey"),
        (total(1, 1, 1), "daily_totals_pkey"),
        (total(-1, 0, 0), "daily_totals_pages_check"),
        (total(0, -1, 0), "daily_totals_shown_check"),
        (total(0, 0, -1), "daily_totals_opened_check"),
    ] {
        let refused = refused_by(&pool, &sql).await;
        assert_eq!(refused.as_deref(), Some(constraint), "{sql}");
    }
}

/// Or an answer to one account could become one to another.
#[sqlx::test(migrations = false)]
async fn the_api_changes_only_the_answer_of_a_request(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    run(&app, &asked(1, Uuid::now_v7(), Uuid::now_v7())).await;
    for column in [
        "id",
        "action_id",
        "offer_id",
        "property_code",
        "captor_workspace_id",
        "asker_workspace_id",
        "asked_by_member_id",
        "asker_name",
        "asker_creci",
        "reason",
        "asked_at",
        "expires_at",
        "reader_epoch",
        "captor_epoch",
        "asker_epoch",
    ] {
        let sql = changed(1, &format!("{column} = {column}"));
        let error = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&app)
            .await
            .unwrap_err();
        let code = error.as_database_error().and_then(|error| error.code());
        assert_eq!(code.as_deref(), Some("42501"), "{column}: {error}");
    }
    run(&app, &changed(1, RELEASED)).await;
    run(&app, &opened(1)).await;
    let seen = "captor_seen_at = now(), asker_seen_at = now(), version = version + 1";
    run(&app, &changed(1, seen)).await;
    let ended = "status = 'ended', asker_whatsapp = NULL, ended_at = now(), end_cause = 'captor'";
    run(&app, &changed(1, ended)).await;
    let suspend = "UPDATE auth.workspaces SET access_epoch = access_epoch + 1";
    run(&app, suspend).await;
    app.close().await;
}

const REQUESTS: &str = "SELECT concat_ws(' ', property_code, status, end_cause, ended_at IS NOT NULL, asker_name, \
     asker_creci, reason, answered_at IS NOT NULL, \
     num_nulls(asker_workspace_id, asked_by_member_id, asker_whatsapp), \
     (SELECT count(*) || ':' || count(opened_by_member_id) FROM catalogue.address_openings WHERE request_id = r.id)) \
     FROM catalogue.address_requests r ORDER BY property_code";

#[sqlx::test(migrations = false)]
async fn an_erased_account_leaves_with_the_other_only_to_whom_the_address_was_given(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let [of_ana, of_bia, of_caio] = [ana.workspace_id, bia.workspace_id, Uuid::now_v7()];
    for (code, captor, asker) in [
        (1, of_ana, of_bia),
        (2, of_bia, of_ana),
        (3, of_bia, of_ana),
        (4, of_bia, of_ana),
        (5, of_bia, of_caio),
    ] {
        run(&pool, &asked(code, captor, asker)).await;
    }
    for code in [1, 2] {
        run(&pool, &changed(code, RELEASED)).await;
        run(&pool, &opened(code)).await;
    }
    run(&pool, &changed(4, REFUSED)).await;
    for account in [of_ana, of_bia] {
        run(
            &pool,
            &format!(
                "INSERT INTO catalogue.participants VALUES ('{account}', '+5562900000001', 1, now(), gen_random_uuid(), 1); \
                 INSERT INTO catalogue.readings VALUES ('{account}', '{account}', '2027-01-10', gen_random_uuid(), now()); \
                 INSERT INTO catalogue.showings VALUES ('{account}', '{account}', '2027-01-10'); \
                 INSERT INTO catalogue.daily_totals VALUES ('{account}', '2027-01-10', 1, 1, 1); \
                 INSERT INTO catalogue.blocks VALUES ('{account}', now())"
            ),
        )
        .await;
    }

    for step in ["close", "erase", "erase"] {
        let sql = account_closure::script(step, &ana, ASKED);
        account_closure::run(&pool, sql).await.unwrap();
    }

    assert_eq!(
        lines(&pool, REQUESTS).await,
        [
            "2 ended account_erased t Pessoa Inventada GO-00000 customer t 3 1:0",
            "3 cancelled account_erased t Pessoa Inventada GO-00000 customer f 3 0:0",
            "4 refused f Pessoa Inventada GO-00000 customer t 3 0:0",
            "5 open f Pessoa Inventada GO-00000 customer f 0 0:0",
        ]
    );
    let left = "SELECT workspace_id::text FROM catalogue.participants UNION ALL SELECT workspace_id::text FROM catalogue.readings \
                UNION ALL SELECT workspace_id::text FROM catalogue.showings UNION ALL SELECT workspace_id::text FROM catalogue.daily_totals \
                UNION ALL SELECT workspace_id::text FROM catalogue.blocks";
    assert_eq!(lines(&pool, left).await, vec![of_bia.to_string(); 5]);
}

#[sqlx::test(migrations = false)]
async fn a_suspension_raises_the_number_that_ends_the_addresses_and_lifting_it_does_not_lower_it(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let epoch = async |person: &Person| -> i64 {
        sqlx::query_scalar("SELECT access_epoch FROM auth.workspaces WHERE id = $1")
            .bind(person.workspace_id)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    for (step, expected) in [("suspend", 1), ("lift", 1), ("suspend", 2)] {
        let sql = suspended_accounts::script(step, ana.workspace_id);
        account_closure::run(&pool, sql).await.unwrap();
        assert_eq!((epoch(&ana).await, epoch(&bia).await), (expected, 0));
    }
}

#[sqlx::test(migrations = false)]
async fn going_back_opens_no_address_that_ended_and_lets_no_blocked_account_in(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/catalogue_backup.sql")).await;
    }
    run(&pool, include_str!("restore/catalogue_after.sql")).await;
    let everything = "SELECT concat_ws(' ', 'request', property_code, status, end_cause) FROM catalogue.address_requests \
         UNION ALL SELECT concat_ws(' ', 'opening', opened_on) FROM catalogue.address_openings \
         UNION ALL SELECT concat_ws(' ', 'participant', partner_whatsapp, version) FROM catalogue.participants \
         UNION ALL SELECT concat_ws(' ', 'reading', read_on) FROM catalogue.readings \
         UNION ALL SELECT concat_ws(' ', 'showing', shown_on) FROM catalogue.showings \
         UNION ALL SELECT concat_ws(' ', 'total', day, pages) FROM catalogue.daily_totals \
         UNION ALL SELECT concat_ws(' ', 'block', workspace_id = id('a', 2)) FROM catalogue.blocks \
         UNION ALL SELECT concat_ws(' ', 'epoch', access_epoch) FROM auth.workspaces WHERE id = id('a', 2) ORDER BY 1";
    let keep = format!(
        "{}; DISCARD TEMP",
        KEEP.replace("imobflix_before", &current)
    );

    run(&restored, &keep).await;

    // The request 2 is of an account that is lost, and stays with who gave the address. The 3 was to that account.
    assert_eq!(
        lines(&restored, everything).await,
        [
            "block t",
            "epoch 3",
            "opening 2027-01-10",
            "opening 2027-01-11",
            "participant +5562900000002 2",
            "reading 2027-01-11",
            "request 1 ended captor",
            "request 2 refused",
            "showing 2027-01-11",
            "total 2027-01-10 9",
        ]
    );

    // A copy from before the catalogue: no request comes back, and nothing stops.
    run(
        &restored,
        "DROP SCHEMA catalogue CASCADE; ALTER TABLE auth.workspaces DROP COLUMN access_epoch",
    )
    .await;
    run(&restored, &keep).await;
    let is_there = "SELECT 'catalogue' FROM pg_namespace WHERE nspname LIKE '%catalogue'";
    assert_eq!(lines(&restored, is_there).await, Vec::<String>::new());
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}

fn uuid(number: u32) -> Uuid {
    Uuid::from_u128(number.into())
}

/// A property of this code with one photo, both in its copy. Every id is the code.
fn copied(code: u32, account: Uuid) -> String {
    let id = uuid(code);
    format!(
        "INSERT INTO properties.properties (id, workspace_id, action_id, code_number, registered_by_member_id, purpose, \
         category, status, title, title_is_manual, guarantees, state, city, district, reference_points, version, \
         created_at, updated_at) VALUES ('{id}', '{account}', '{id}', {code}, '{id}', 'sale', 'house', 'available', \
         'Casa Inventada', true, '{{}}', 'GO', 'Cidade', 'Bairro', '{{}}', 1, now(), now()); \
         INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, batch_id, \
         batch_place, position, status, content_type, sha256, size_bytes, versions_bytes, version_widths, \
         version_heights, attempts, next_attempt_at, created_at, updated_at) VALUES ('{id}', '{account}', '{id}', '{id}', \
         '{id}', '{id}', '{id}', 1, 1, 'preparing', 'image/jpeg', sha256('{id}'), 10, 0, '{{}}', '{{}}', 0, now(), \
         now(), now()); \
         INSERT INTO properties.site_listings (property_id, workspace_id, code_number, is_chosen, is_checked, checked_at, \
         checked_by_member_id, seen_photo_ids, source_text_hash, category, guarantees, state, city, district, published_at, \
         changed_at, version) VALUES ('{id}', '{account}', {code}, false, true, now(), '{id}', '{{}}', sha256('x'), 'house', '{{}}', 'GO', \
         'Cidade', 'Bairro', now(), now(), 1); \
         INSERT INTO properties.site_listing_photos (public_key, workspace_id, property_id, photo_id) \
         VALUES ('{id}', '{account}', '{id}', '{id}')"
    )
}

/// The offer `code` of the property `of`.
fn offered(code: u32, of: u32, account: Uuid) -> String {
    let (id, of) = (uuid(code), uuid(of));
    format!(
        "INSERT INTO properties.catalogue_offers (id, workspace_id, property_id, audience, partners_authorization_id, \
         partners_file_key, partners_confirmed_at, partners_confirmed_by_member_id, offered_at, offered_by_member_id, \
         version) VALUES ('{id}', '{account}', '{of}', 'chosen', '{of}', 'signed', now(), '{of}', now(), '{of}', 1)"
    )
}

/// Who sees the offer `code`, and asked for its address.
fn chosen(code: u32, account: Uuid, reader: Uuid) -> String {
    let id = uuid(code);
    format!(
        "INSERT INTO properties.catalogue_audiences VALUES ('{id}', '{account}', '{reader}'); \
         INSERT INTO properties.catalogue_accesses VALUES ('{id}', '{account}', '{reader}', 0, NULL)"
    )
}

/// Under the name `key`, the photo of the property `of`.
fn photographed(key: u32, code: u32, account: Uuid, of: u32) -> String {
    let [key, code, of] = [key, code, of].map(uuid);
    format!(
        "INSERT INTO properties.catalogue_offer_photos VALUES ('{key}', '{account}', '{code}', '{of}', '{of}')"
    )
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_an_offer_that_does_not_make_sense(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let [ana, bia, caio] = [Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7()];
    for sql in [
        copied(1, ana),
        copied(2, ana),
        copied(4, bia),
        offered(1, 1, ana),
        chosen(1, ana, bia),
        photographed(1, 1, ana, 1),
    ] {
        run(&pool, &sql).await;
    }
    let id = uuid(1);
    let offer = |set: &str| format!("UPDATE properties.catalogue_offers SET {set}");
    let access = |set: &str| format!("UPDATE properties.catalogue_accesses SET {set}");
    let audience = |account: Uuid, reader: Uuid| {
        format!(
            "INSERT INTO properties.catalogue_audiences VALUES ('{id}', '{account}', '{reader}')"
        )
    };
    for (sql, constraint) in [
        (
            offered(3, 3, ana),
            "catalogue_offers_workspace_id_property_id_fkey",
        ),
        (
            offered(3, 2, bia),
            "catalogue_offers_workspace_id_property_id_fkey",
        ),
        (offered(3, 1, ana), "catalogue_offers_property_id_key"),
        (
            offer("audience = 'nobody'"),
            "catalogue_offers_audience_check",
        ),
        (offer("version = 0"), "catalogue_offers_version_check"),
        // Who erases a copy closes its offer first.
        (
            "DELETE FROM properties.site_listings".into(),
            "catalogue_offers_workspace_id_property_id_fkey",
        ),
        (audience(ana, ana), "catalogue_audiences_two_accounts"),
        (audience(ana, bia), "catalogue_audiences_pkey"),
        (
            audience(bia, caio),
            "catalogue_audiences_workspace_id_offer_id_fkey",
        ),
        (
            access("reader_workspace_id = workspace_id"),
            "catalogue_accesses_two_accounts",
        ),
        (access("epoch = -1"), "catalogue_accesses_epoch_check"),
        (access("epoch = 1"), "catalogue_accesses_raised_has_cause"),
        (
            access("epoch = 1, epoch_cause = 'other'"),
            "catalogue_accesses_epoch_cause_check",
        ),
        (
            access(&format!("workspace_id = '{caio}'")),
            "catalogue_accesses_workspace_id_offer_id_fkey",
        ),
        // The photo of another property of the same account, with the property of the offer and with its own.
        (
            format!(
                "INSERT INTO properties.catalogue_offer_photos \
                 VALUES ('{0}', '{ana}', '{id}', '{id}', '{0}')",
                uuid(2)
            ),
            "catalogue_offer_photos_of_copy",
        ),
        (
            photographed(2, 1, ana, 2),
            "catalogue_offer_photos_of_offer",
        ),
        (
            photographed(2, 1, ana, 1),
            "catalogue_offer_photos_offer_id_photo_id_key",
        ),
        (
            photographed(2, 1, bia, 4),
            "catalogue_offer_photos_of_offer",
        ),
    ] {
        let refused = refused_by(&pool, &sql).await;
        assert_eq!(refused.as_deref(), Some(constraint), "{sql}");
    }

    let left = "SELECT 'audience' FROM properties.catalogue_audiences UNION ALL SELECT 'access' \
                FROM properties.catalogue_accesses UNION ALL SELECT 'photo' FROM properties.catalogue_offer_photos \
                ORDER BY 1";
    assert_eq!(lines(&pool, left).await, ["access", "audience", "photo"]);
    run(&pool, "DELETE FROM properties.site_listing_photos").await;
    assert_eq!(lines(&pool, left).await, ["access", "audience"]);
    run(&pool, "DELETE FROM properties.catalogue_offers").await;
    assert_eq!(lines(&pool, left).await, Vec::<String>::new());
}

/// The rest that it cannot do is in `the_app_role_cannot_alter_the_schema_nor_rewrite_the_audit`.
#[sqlx::test(migrations = false)]
async fn the_api_neither_holds_an_offer_nor_lets_it_go(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    run(&app, &copied(1, ana)).await;
    for column in ["held_at", "restored_from"] {
        let sql = offered(1, 1, ana)
            .replacen("version)", &format!("version, {column})"), 1)
            .replace(", 1)", ", 1, NULL)");
        let error = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&app)
            .await
            .unwrap_err();
        let code = error.as_database_error().and_then(|error| error.code());
        assert_eq!(code.as_deref(), Some("42501"), "{column}: {error}");
    }
    for sql in [
        offered(1, 1, ana),
        chosen(1, ana, bia),
        photographed(1, 1, ana, 1),
        "UPDATE properties.catalogue_offers SET audience = 'everyone', partners_authorization_id = id, \
         partners_file_key = 'another', partners_confirmed_at = now(), partners_confirmed_by_member_id = id, \
         restored_from = NULL, version = version + 1"
            .into(),
        "UPDATE properties.catalogue_accesses SET epoch = epoch + 1, epoch_cause = 'address'".into(),
        "DELETE FROM properties.catalogue_audiences".into(),
        "DELETE FROM properties.catalogue_offer_photos".into(),
        "DELETE FROM properties.catalogue_offers".into(),
    ] {
        run(&app, &sql).await;
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn an_erased_account_takes_its_offers_and_leaves_who_sees_the_ones_of_others(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let [of_ana, of_bia, of_caio] = [ana.workspace_id, bia.workspace_id, Uuid::now_v7()];
    for sql in [
        copied(1, of_ana),
        offered(1, 1, of_ana),
        chosen(1, of_ana, of_bia),
        photographed(1, 1, of_ana, 1),
        copied(2, of_bia),
        offered(2, 2, of_bia),
        chosen(2, of_bia, of_ana),
        chosen(2, of_bia, of_caio),
        photographed(2, 2, of_bia, 2),
    ] {
        run(&pool, &sql).await;
    }

    for step in ["close", "erase"] {
        let sql = account_closure::script(step, &ana, ASKED);
        account_closure::run(&pool, sql).await.unwrap();
    }

    let left = "SELECT 'access ' || reader_workspace_id FROM properties.catalogue_accesses \
                UNION ALL SELECT 'audience ' || reader_workspace_id FROM properties.catalogue_audiences \
                UNION ALL SELECT 'offer ' || workspace_id FROM properties.catalogue_offers \
                UNION ALL SELECT 'photo ' || workspace_id FROM properties.catalogue_offer_photos ORDER BY 1";
    let expected = [
        format!("access {of_caio}"),
        format!("audience {of_caio}"),
        format!("offer {of_bia}"),
        format!("photo {of_bia}"),
    ];
    assert_eq!(lines(&pool, left).await, expected);
}

#[sqlx::test(migrations = false)]
async fn going_back_shows_no_offer_again_and_ends_every_address(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/modules_backup.sql")).await;
        run(database, include_str!("restore/sites_backup.sql")).await;
        run(database, include_str!("restore/offers_backup.sql")).await;
    }
    run(&pool, include_str!("restore/modules_after.sql")).await;
    run(
        &pool,
        "DELETE FROM properties.catalogue_offers WHERE id = id('o', 1)",
    )
    .await;
    run(&pool, include_str!("restore/sites_after.sql")).await;
    run(&pool, include_str!("restore/offers_after.sql")).await;
    let offers = "SELECT concat_ws(' ', l.code_number, o.audience, o.version, o.held_at IS NOT NULL, \
         (SELECT count(*) FROM properties.catalogue_offer_photos f WHERE f.offer_id = o.id), \
         (SELECT string_agg((r.reader_workspace_id = id('a', 3))::text, ',') FROM properties.catalogue_audiences r \
          WHERE r.offer_id = o.id), \
         (SELECT string_agg(concat_ws(':', e.epoch, e.epoch_cause), ',') FROM properties.catalogue_accesses e \
          WHERE e.offer_id = o.id)) \
         FROM properties.catalogue_offers o JOIN properties.site_listings l USING (property_id) ORDER BY 1";
    let requests = "SELECT concat_ws(' ', property_code, status, end_cause, asker_whatsapp) \
         FROM catalogue.address_requests ORDER BY 1";
    let keep = format!(
        "{}; DISCARD TEMP",
        KEEP.replace("imobflix_before", &current)
    );

    // Twice, as the guide allows.
    for _ in 0..2 {
        run(&restored, &keep).await;
        let now = lines(&restored, offers).await;
        assert_eq!(
            now,
            [
                "1 everyone 5 t 0",
                "2 chosen 2 t 1 true 1:audience",
                "3 everyone 1 f 0 0"
            ]
        );
        let removed = "SELECT concat_ws(' ', p.deleted_at IS NOT NULL, l.is_chosen, l.is_checked, l.highlight_position) \
             FROM properties.site_listings l JOIN properties.properties p ON p.id = l.property_id WHERE l.code_number = 1";
        assert_eq!(lines(&restored, removed).await, ["t f f"]);
        let now = lines(&restored, requests).await;
        assert_eq!(now, ["2 cancelled restore", "3 ended restore"]);
    }

    // A copy from before the offers.
    run(
        &restored,
        "DROP TABLE properties.catalogue_offer_photos, properties.catalogue_accesses, properties.catalogue_audiences, \
         properties.catalogue_offers",
    )
    .await;
    run(&restored, &keep).await;
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}
