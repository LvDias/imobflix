//! The scripts of `docs/ops` for the catalogue, and the pages that say how to run them.
use super::restore::{BACKUP, command_between, run};
use super::*;
use sqlx::{Connection, Row};

const AFTER_RESTORE: &str = include_str!("../../../../docs/ops/catalogue-after-restore.sql");
const BLOCK: &str = include_str!("../../../../docs/ops/catalogue-block.sql");
const HOLD: &str = include_str!("../../../../docs/ops/catalogue-hold.sql");
const TOTALS: &str = include_str!("../../../../docs/ops/catalogue-totals.sql");
const PAGES: [&str; 3] = [
    include_str!("../../../../docs/ops/catalogue-block.md"),
    include_str!("../../../../docs/ops/catalogue-hold.md"),
    include_str!("../../../../docs/ops/catalogue-totals.md"),
];
const COPY: &str = "2026-01-15 03:00-03";

/// The script as psql sends it, with the values of the command line in their places.
fn script(sql: &str, values: &[(&str, &str)]) -> String {
    let lines = sql.lines().filter(|line| !line.starts_with('\\'));
    let mut sql = lines.collect::<Vec<_>>().join("\n");
    for (name, value) in values {
        let place = format!(":'{name}'");
        assert_eq!(sql.matches(&place).count(), 1, "{name}");
        sql = sql.replace(&place, &format!("'{value}'"));
    }
    assert!(!sql.contains(":'"), "a value without its place");
    sql
}

/// What it says that it changed. In a connection of its own, as psql: what fails leaves nothing open.
async fn answer(pool: &PgPool, sql: String) -> Result<String, String> {
    let mut connection = pool.acquire().await.unwrap().detach();
    let rows = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .fetch_all(&mut connection)
        .await;
    connection.close().await.unwrap();
    let rows = rows.map_err(|error| error.to_string())?;
    Ok(rows.last().unwrap().get("what_changed"))
}

async fn shut(pool: &PgPool, copy: &str) -> Result<String, String> {
    answer(pool, script(AFTER_RESTORE, &[("copy", copy)])).await
}

pub(super) async fn block(pool: &PgPool, step: &str, account: &str) -> Result<String, String> {
    answer(pool, script(BLOCK, &[("step", step), ("account", account)])).await
}

async fn hold(pool: &PgPool, step: &str, offer: &str) -> Result<String, String> {
    answer(pool, script(HOLD, &[("step", step), ("offer", offer)])).await
}

async fn text(pool: &PgPool, sql: &str) -> String {
    let found = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()));
    found.fetch_one(pool).await.unwrap()
}

/// Everything that the scripts may touch.
async fn state(pool: &PgPool) -> String {
    let tables = [
        "auth.workspaces",
        "catalogue.blocks",
        "catalogue.address_requests",
        "properties.catalogue_offers",
    ];
    let tables = tables.map(|table| {
        format!("(SELECT coalesce(jsonb_agg(to_jsonb(t) ORDER BY to_jsonb(t)::text), '[]') FROM {table} t)")
    });
    text(
        pool,
        &format!("SELECT jsonb_build_array({})::text", tables.join(", ")),
    )
    .await
}

/// The copy that was put in place: account 1 has three offers, 2 has an open request in one and an address of another.
async fn the_copy(pool: &PgPool) {
    migrate(pool).await.unwrap();
    for part in [
        include_str!("restore/backup.sql"),
        include_str!("restore/modules_backup.sql"),
        include_str!("restore/sites_backup.sql"),
        include_str!("restore/offers_backup.sql"),
    ] {
        run(pool, part).await;
    }
    let released = "UPDATE catalogue.address_requests SET status = 'released', answered_at = now(), \
         answered_by_member_id = id('m', 1), owner_agreed_version = 1, \
         released_until = (now() AT TIME ZONE 'America/Sao_Paulo')::date + 7 WHERE id = id('r', 3)";
    run(pool, released).await;
}

const EPOCHS: &str = "SELECT string_agg(DISTINCT access_epoch::text, ' ') FROM auth.workspaces";
const REQUESTS: &str = "SELECT string_agg(concat_ws(' ', status, end_cause, asker_whatsapp IS NULL, ended_at IS NOT NULL), \
     ', ' ORDER BY property_code) FROM catalogue.address_requests";

#[sqlx::test(migrations = false)]
async fn a_plain_restore_brings_the_catalogue_back_shut(pool: PgPool) {
    the_copy(&pool).await;
    let audiences = "SELECT count(*)::text FROM properties.catalogue_audiences";
    let before = text(&pool, audiences).await;
    let waiting = format!(
        "SELECT count(*)::text FROM properties.catalogue_offers WHERE restored_from = '{COPY}'"
    );
    for (epoch, said) in [
        (
            "1",
            "offers that wait for their captor: 3, requests cancelled: 1, addresses ended: 1",
        ),
        // Again, before the site opens: nothing opens, and nothing else is lost.
        (
            "2",
            "offers that wait for their captor: 3, requests cancelled: 0, addresses ended: 0",
        ),
    ] {
        assert_eq!(shut(&pool, COPY).await.unwrap(), said);
        assert_eq!(text(&pool, EPOCHS).await, epoch);
        assert_eq!(text(&pool, &waiting).await, "3");
        let requests = text(&pool, REQUESTS).await;
        assert_eq!(requests, "cancelled restore t t, ended restore t t");
        assert_eq!(text(&pool, audiences).await, before);
    }

    // One that was let go after the copy and one that was held, by the lists.
    let [first, second]: [String; 2] = [
        text(&pool, "SELECT id('o', 1)::text").await,
        text(&pool, "SELECT id('o', 2)::text").await,
    ];
    let account = text(&pool, "SELECT id('a', 2)::text").await;
    assert_eq!(
        hold(&pool, "lift", &first).await.unwrap(),
        "nothing: it was not held"
    );
    assert_eq!(hold(&pool, "hold", &second).await.unwrap(), "held now");
    assert_eq!(
        block(&pool, "block", &account).await.unwrap(),
        "blocked now"
    );
    assert_eq!(text(&pool, &waiting).await, "3");
}

#[sqlx::test(migrations = false)]
async fn a_copy_from_before_the_catalogue_has_nothing_to_shut(pool: PgPool) {
    migrate(&pool).await.unwrap();
    run(&pool, "DROP SCHEMA catalogue CASCADE").await;
    let half = shut(&pool, COPY).await.unwrap_err();
    assert!(half.contains("only a part of the catalogue"), "{half}");
    run(
        &pool,
        "DROP TABLE properties.catalogue_offers, properties.catalogue_audiences, properties.catalogue_accesses, \
         properties.catalogue_offer_photos CASCADE; ALTER TABLE auth.workspaces DROP COLUMN access_epoch",
    )
    .await;
    for _ in 0..2 {
        let said = shut(&pool, COPY).await.unwrap();
        assert_eq!(
            said,
            "the copy is from before the catalogue: nothing to shut"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn nothing_is_shut_with_a_wrong_day_or_with_the_site_open(pool: PgPool) {
    the_copy(&pool).await;
    let before = state(&pool).await;
    for (copy, reason) in [
        ("2999-01-01 03:00-03", "in the future"),
        ("", "invalid input syntax"),
        ("the last one", "invalid input syntax"),
    ] {
        let error = shut(&pool, copy).await.unwrap_err();
        assert!(error.contains(reason), "{copy}: {error}");
    }
    // The role of the tests enters by SET ROLE, which the list of connections does not show: here one that connects.
    let role = format!("api_{}", Uuid::now_v7().simple());
    run(
        &pool,
        &format!("CREATE ROLE {role} LOGIN PASSWORD 'invented'"),
    )
    .await;
    let options = (*pool.connect_options()).clone();
    let options = options.username(&role).password("invented");
    let api = PgPoolOptions::new().connect_with(options).await.unwrap();
    let whole = script(AFTER_RESTORE, &[("copy", COPY)]);
    let of_the_api = "usename = 'imobflix_app'";
    assert_eq!(whole.matches(of_the_api).count(), 1);
    let whole = whole.replace(of_the_api, &format!("usename = '{role}'"));
    let error = answer(&pool, whole).await.unwrap_err();
    assert!(error.contains("the API is connected"), "{error}");
    assert_eq!(state(&pool).await, before);
    api.close().await;
    run(&pool, &format!("DROP ROLE {role}")).await;
}

#[sqlx::test(migrations = false)]
async fn a_block_ends_the_addresses_once_and_repeating_a_step_changes_nothing(pool: PgPool) {
    the_copy(&pool).await;
    let account = text(&pool, "SELECT id('a', 2)::text").await;
    let epoch = "SELECT string_agg(access_epoch::text, ' ' ORDER BY access_epoch DESC) FROM auth.workspaces";
    for (step, said, again) in [
        ("block", "blocked now", "nothing: it was already blocked"),
        ("lift", "lifted now", "nothing: it was not blocked"),
    ] {
        assert_eq!(block(&pool, step, &account).await.unwrap(), said);
        let after = state(&pool).await;
        assert_eq!(block(&pool, step, &account).await.unwrap(), again);
        assert_eq!(state(&pool).await, after, "{step}");
        assert_eq!(text(&pool, epoch).await, "1 0 0", "{step}");
    }
    let nobody = Uuid::now_v7().to_string();
    let agency = text(&pool, "SELECT id('a', 1)::text").await;
    for (step, id, reason) in [
        ("block", nobody.as_str(), "no account has this id"),
        ("lift", nobody.as_str(), "no account has this id"),
        ("block", agency.as_str(), "only an individual account"),
        ("erase", account.as_str(), "the step is block or lift"),
        ("block", "GO-12345", "invalid input syntax"),
    ] {
        let before = state(&pool).await;
        let error = block(&pool, step, id).await.unwrap_err();
        assert!(error.contains(reason), "{step}: {error}");
        assert_eq!(state(&pool).await, before);
    }
}

#[sqlx::test(migrations = false)]
async fn a_hold_is_of_one_offer_and_repeating_a_step_changes_nothing(pool: PgPool) {
    the_copy(&pool).await;
    let offer = text(&pool, "SELECT id('o', 2)::text").await;
    let held = "SELECT coalesce(string_agg(id::text, ' '), '') FROM properties.catalogue_offers WHERE held_at IS NOT NULL";
    for (step, said, again, now) in [
        (
            "hold",
            "held now",
            "nothing: it was already held",
            offer.as_str(),
        ),
        ("lift", "let go now", "nothing: it was not held", ""),
    ] {
        assert_eq!(hold(&pool, step, &offer).await.unwrap(), said);
        let after = state(&pool).await;
        assert_eq!(hold(&pool, step, &offer).await.unwrap(), again);
        assert_eq!(state(&pool).await, after, "{step}");
        assert_eq!(text(&pool, held).await, now);
    }
    let nobody = Uuid::now_v7().to_string();
    for (step, id, reason) in [
        ("hold", nobody.as_str(), "no offer has this id"),
        ("hold", "IM-0042", "invalid input syntax"),
        ("block", offer.as_str(), "the step is hold or lift"),
    ] {
        let error = hold(&pool, step, id).await.unwrap_err();
        assert!(error.contains(reason), "{step}: {error}");
    }
    // The list repeats a step also for an offer that was closed.
    let said = hold(&pool, "lift", &nobody).await.unwrap();
    assert_eq!(said, "nothing: no offer has this id");
}

/// As the two pages make it: the step itself, undone at the end.
#[sqlx::test(migrations = false)]
async fn the_preview_says_whose_it_is_and_changes_nothing(pool: PgPool) {
    the_copy(&pool).await;
    run(
        &pool,
        "INSERT INTO auth.members (id, workspace_id, kind, user_id, role, created_at, updated_at) \
         VALUES (id('m', 9), id('a', 2), 'individual', id('u', 2), 'owner', now(), now())",
    )
    .await;
    let account = text(&pool, "SELECT id('a', 2)::text").await;
    let offer = text(&pool, "SELECT id('o', 2)::text").await;
    let before = state(&pool).await;
    let undone = |sql: &str| sql.replace("\nCOMMIT;", "\nROLLBACK;");

    let block = undone(&script(BLOCK, &[("step", "block"), ("account", &account)]));
    let rows = run(&pool, &block).await;
    let row = rows.last().unwrap();
    assert_eq!(row.get::<String, _>("kind"), "individual");
    assert_eq!(row.get::<String, _>("owner"), "p2@example.com");
    assert_eq!(row.get::<String, _>("what_changed"), "blocked now");
    let counts = ["offers", "open_requests", "released_addresses"];
    assert_eq!(counts.map(|name| row.get::<i64, _>(name)), [0, 1, 1]);

    let hold = undone(&script(HOLD, &[("step", "hold"), ("offer", &offer)]));
    let rows = run(&pool, &hold).await;
    let row = rows.last().unwrap();
    assert_eq!(row.get::<i32, _>("code"), 2);
    assert_eq!(row.get::<String, _>("what_changed"), "held now");
    assert_eq!(state(&pool).await, before);

    for (page, name) in [(PAGES[0], "block"), (PAGES[1], "hold")] {
        let command = format!(
            "grep -qx 'COMMIT;' catalogue-{name}.sql && sed -e 's/^COMMIT;$/ROLLBACK;/' \
             -e 's/^\\\\echo APPLIED$/\\\\echo PREVIEW/' catalogue-{name}.sql | docker exec -i <postgres> psql"
        );
        let preview = page.find(&command).unwrap();
        assert!(preview < page.find(&format!("< catalogue-{name}.sql")).unwrap());
    }
}

const REMOVE: &str = "UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = id('m', 1) WHERE id = id('i', 2)";

#[sqlx::test(migrations = false)]
async fn letting_go_the_offer_of_a_removed_property_closes_it(pool: PgPool) {
    the_copy(&pool).await;
    let offer = text(&pool, "SELECT id('o', 2)::text").await;
    let left = "SELECT concat_ws(' ', (SELECT count(*) FROM properties.catalogue_offers), \
         (SELECT count(*) FROM properties.site_listings WHERE property_id = id('i', 2)), \
         (SELECT count(*) FROM properties.catalogue_audiences), (SELECT count(*) FROM kernel.outbox))";
    let events = text(&pool, "SELECT count(*)::text FROM kernel.outbox").await;
    assert_eq!(hold(&pool, "hold", &offer).await.unwrap(), "held now");
    run(&pool, REMOVE).await;
    assert_eq!(text(&pool, left).await, format!("3 1 2 {events}"));
    let said = hold(&pool, "hold", &offer).await.unwrap();
    assert_eq!(said, "nothing: it was already held");
    for said in [
        "let go now, and closed: its property was removed",
        "nothing: no offer has this id",
    ] {
        assert_eq!(hold(&pool, "lift", &offer).await.unwrap(), said);
        assert_eq!(text(&pool, left).await, format!("2 0 0 {events}"));
    }
}

/// The list has the offer of after the copy. The copy has the property without it, and the captor offers it again.
#[sqlx::test(migrations = false)]
async fn a_held_offer_from_after_the_copy_is_found_by_its_property(pool: PgPool) {
    the_copy(&pool).await;
    run(&pool, "CREATE TABLE properties.kept AS SELECT * FROM properties.catalogue_offers WHERE id = id('o', 1); \
         DELETE FROM properties.catalogue_offers WHERE id = id('o', 1)").await;
    let [listed, property]: [String; 2] = [
        text(&pool, "SELECT id('o', 1)::text").await,
        text(&pool, "SELECT id('i', 1)::text").await,
    ];
    let page = PAGES[1];
    let start = page.find("SELECT id AS offer").unwrap();
    let query = &page[start..start + page[start..].find("SQL").unwrap()];
    let query = script(query, &[("property", &property)]);
    shut(&pool, COPY).await.unwrap();
    let error = hold(&pool, "hold", &listed).await.unwrap_err();
    assert!(error.contains("no offer has this id"), "{error}");
    assert!(run(&pool, &query).await.is_empty());

    run(&pool, "UPDATE properties.kept SET id = id('o', 9); INSERT INTO properties.catalogue_offers SELECT * FROM properties.kept; \
         DROP TABLE properties.kept").await;
    let found = run(&pool, &query).await;
    let [found] = found.as_slice() else {
        panic!("{} offers", found.len());
    };
    let found = found.get::<Uuid, _>("offer").to_string();
    assert_ne!(found, listed);
    assert_eq!(hold(&pool, "hold", &found).await.unwrap(), "held now");
}

#[sqlx::test(migrations = false)]
async fn the_totals_count_each_property_once_in_the_30_days(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let [ana, bia, caio] = [1, 2, 3].map(Uuid::from_u128);
    run(
        &pool,
        &format!(
            "CREATE TEMP TABLE seen AS SELECT account::uuid, offer, (now() AT TIME ZONE 'America/Sao_Paulo')::date - days AS day \
               FROM (VALUES ('{ana}', 1, 0), ('{ana}', 1, 29), ('{ana}', 2, 30), ('{bia}', 1, 0), ('{bia}', 2, 29), \
                     ('{caio}', 1, 30)) v (account, offer, days); \
             INSERT INTO catalogue.showings SELECT account, lpad(offer::text, 32, '0')::uuid, day FROM seen; \
             INSERT INTO catalogue.readings SELECT account, lpad(offer::text, 32, '0')::uuid, day, account, now() FROM seen \
              WHERE account = '{ana}'; \
             INSERT INTO catalogue.daily_totals SELECT DISTINCT account, day, 4, 1, 1 FROM seen WHERE account = '{ana}'; \
             INSERT INTO catalogue.blocks VALUES ('{bia}', now()); DROP TABLE seen",
        ),
    )
    .await;
    let rows = run(&pool, &script(TOTALS, &[])).await;
    let rows: Vec<(Uuid, i64, i64, i32, i32, i32, bool)> = rows
        .iter()
        .map(|row| {
            (
                row.get("account"),
                row.get("shown_30_days"),
                row.get("opened_30_days"),
                row.get("pages_today"),
                row.get("shown_today"),
                row.get("opened_today"),
                row.get("is_blocked"),
            )
        })
        .collect();
    let expected = [(bia, 2, 0, 0, 0, 0, true), (ana, 1, 1, 4, 1, 1, false)];
    assert_eq!(rows, expected);
}

/// Without the step, or after the Deploy, the site would open with everything of the copy (criterion 42).
#[test]
fn the_plain_restore_shuts_the_catalogue_before_the_site_opens() {
    let step = command_between("5. End the sessions", "\n6. Files");
    let call = "-v copy=\"$COPY\" -U imobflix -d imobflix < catalogue-after-restore.sql";
    assert_eq!(BACKUP.matches(call).count(), 1);
    let places = [
        "list of suspended accounts",
        "read -r COPY\n",
        call,
        "It must end with `CHECKED`",
        "list of blocked accounts and the list of offers held",
    ];
    let places = places.map(|text| step.find(text).unwrap_or_else(|| panic!("{text}")));
    assert!(places.is_sorted(), "{places:?}");
    let deploy = BACKUP
        .find("Press **Deploy**. It starts everything again")
        .unwrap();
    assert!(BACKUP.find(call).unwrap() < deploy);
}

#[test]
fn what_a_person_types_never_enters_a_command_and_the_end_is_said_only_after_it_was_kept() {
    for (sql, end) in [
        (AFTER_RESTORE, "\nCOMMIT;\n\\echo CHECKED\n"),
        (BLOCK, "\nCOMMIT;\n\\echo APPLIED\n"),
        (HOLD, "\nCOMMIT;\n\\echo APPLIED\n"),
        (TOTALS, "\nCOMMIT;\n"),
    ] {
        assert!(sql.ends_with(end), "{end}");
        assert_eq!(
            sql.matches("\nBEGIN").count(),
            1 + sql.matches("$$ DECLARE").count()
        );
        assert_eq!(sql.matches("COMMIT;").count(), 1);
    }
    let guides = PAGES.iter().flat_map(|page| page.lines());
    let step = command_between("5. End the sessions", "\n6. Files");
    for line in guides.chain(step.lines()) {
        // The only thing written by hand inside a command is the name of the container.
        if line.contains("docker exec") {
            let line = line
                .replace("<postgres container>", "")
                .replace("<postgres>", "");
            assert!(!line.contains("=<") && !line.contains("'<"), "{line}");
        }
        assert!(!line.contains("@example"), "{line}");
        if let Some((_, name)) = line.split_once("read -r ") {
            assert!(!name.contains(' ') || line.contains('`'), "{line}");
        }
    }
}
