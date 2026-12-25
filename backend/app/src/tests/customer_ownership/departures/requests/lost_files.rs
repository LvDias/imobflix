use time::OffsetDateTime;

use super::*;
use crate::lost_files;

const LOSSES: &str = "customers.departure_losses";

/// Files of the package of the first customer.
struct Package {
    departure: Uuid,
    contact: Uuid,
    /// Document, key outside the agency, key in the agency.
    files: Vec<(Uuid, String, String)>,
    agency: Uuid,
}

#[derive(sqlx::FromRow)]
struct PackedRow {
    departure_id: Uuid,
    contact_id: Uuid,
    workspace_id: Uuid,
    document_id: Uuid,
    outside: String,
    original: String,
}

impl Asked {
    async fn package(&self) -> Package {
        let rows: Vec<PackedRow> = sqlx::query_as(
            "SELECT p.departure_id, p.contact_id, p.workspace_id, f.document_id, f.storage_key AS outside, \
             d.storage_key AS original \
             FROM customers.departure_package_files f JOIN customers.departure_packages p ON p.id = f.package_id \
             JOIN customers.contact_documents d ON d.id = f.document_id \
             WHERE p.contact_id = (SELECT min(contact_id::text)::uuid FROM customers.departure_packages) \
             ORDER BY f.document_id",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        let (departure, contact) = (rows[0].departure_id, rows[0].contact_id);
        let agency = rows[0].workspace_id;
        let files = rows
            .into_iter()
            .map(|row| (row.document_id, row.outside, row.original));
        Package {
            departure,
            contact,
            files: files.collect(),
            agency,
        }
    }

    pub(super) fn mailer(&self) -> EmailWaitingMailer {
        EmailWaitingMailer {
            pool: self.app.clone(),
            email_gateway: self.emails.clone(),
            web_url: "https://imobflix.example".into(),
            alert_email: Some(ALERTS.into()),
        }
    }

    async fn command(&self, args: &str, now: OffsetDateTime) -> Result<String, String> {
        let files = customers::lost_files(
            self.app.clone(),
            Arc::new(self.mailer()),
            self.context.storage.clone(),
        );
        let args: Vec<String> = args.split(' ').map(str::to_owned).collect();
        lost_files::run(&args, &files, now).await
    }

    async fn accept(
        &self,
        of: &Package,
        options: &str,
        now: OffsetDateTime,
    ) -> Result<String, String> {
        let (departure, contact) = (of.departure, of.contact);
        let args = format!("accept {departure} {contact} --decided-by Luan {options}");
        self.command(&args, now).await
    }

    async fn delete(&self, folder: Uuid, key: &str) {
        self.context.storage.delete(folder, key).await.unwrap();
    }

    async fn put(&self, folder: Uuid, key: &str, bytes: &[u8]) {
        let kept = self
            .context
            .storage
            .put(folder, key, bytes.to_vec(), "application/pdf");
        kept.await.unwrap();
    }

    async fn arrive_at(&self, now: OffsetDateTime) {
        let arrivals = customers::departure_arrivals(&self.context);
        arrivals.handle(now).await.unwrap();
    }

    async fn live_losses(&self) -> String {
        let sql = "SELECT format('%s of %s', count(*) FILTER (WHERE ended_at IS NULL), count(*)) \
                   FROM customers.departure_losses";
        text(&self.pool, sql).await
    }
}

pub(super) fn refusal(answer: Result<String, String>) -> String {
    answer.unwrap_err()
}

pub(super) fn decision(answer: &str) -> &str {
    let line = answer.lines().next().unwrap();
    line.strip_prefix("decision ").unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_lost_file_stops_holding_the_copy_24_hours_after_the_decision(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.give_files().await;
    asked.copy().await;
    let of = asked.package().await;
    let (id, outside, original) = &of.files[0];
    let now = clock::now() + time::Duration::days(31);
    let lost = format!("--reason lost --file {id}");
    assert!(refusal(asked.accept(&of, &lost, now).await).contains("there and whole"));

    asked.delete(of.departure, outside).await;
    let show = format!("show {} {}", of.departure, of.contact);
    let shown = asked.command(&show, now).await.unwrap();
    assert!(
        shown.contains(&format!("{id} outside missing, original ok")),
        "{shown}"
    );
    assert!(!shown.contains("rg.pdf"), "{shown}");
    assert!(refusal(asked.accept(&of, &lost, now).await).contains("still has the original"));
    asked.delete(of.agency, original).await;

    for wrong in [
        format!("--reason lost --file {}", Uuid::now_v7()),
        format!("--reason lost --file {id} --file {id}"),
        "--reason lost --arrived 1".into(),
        "--reason lost".into(),
        format!("--reason other --file {id}"),
        format!("--reason lost --file {id} --arrived 1"),
        format!("--reason lost --reason lost --file {id}"),
        format!("--reason lost --file {id} --file"),
    ] {
        assert!(asked.accept(&of, &wrong, now).await.is_err(), "{wrong}");
    }
    assert_eq!(asked.live_losses().await, "0 of 0");

    let events = "SELECT count(*)::text FROM kernel.outbox";
    let before = text(&asked.pool, events).await;
    let accepted = asked.accept(&of, &lost, now).await.unwrap();
    assert!(refusal(asked.accept(&of, &lost, now).await).contains("already decided"));
    assert_eq!(
        text(&asked.pool, events).await,
        before,
        "the agency reads the audit"
    );
    assert_eq!(asked.copies().await, "agency true, waits 1");
    let sent = asked.emails.sent();
    assert_eq!((sent.len(), sent[0].to.as_str()), (1, ALERTS));
    assert!(
        sent[0].text.contains(decision(&accepted)),
        "{}",
        sent[0].text
    );
    assert!(!sent[0].text.contains("Inventada"), "{}", sent[0].text);

    let holds_from = now + time::Duration::DAY;
    asked
        .originals_at(holds_from - time::Duration::MINUTE)
        .await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked.originals_at(holds_from).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    let undo = format!("undo {}", decision(&accepted));
    assert!(
        refusal(asked.command(&undo, holds_from).await).contains("already lost its copy"),
        "there is nothing to go back to"
    );
}

#[sqlx::test(migrations = false)]
async fn a_storage_that_does_not_answer_is_never_a_loss(pool: PgPool) {
    let mut asked = Asked::begin(pool, 1).await;
    asked.give_files().await;
    asked.copy().await;
    let of = asked.package().await;
    let storage = asked.context.storage.clone();
    asked.context.storage = Arc::new(originals::UnreadableStorage(storage));
    for reason in ["lost", "by-hand"] {
        let options = format!("--reason {reason} --file {}", of.files[0].0);
        let why = refusal(asked.accept(&of, &options, clock::now()).await);
        assert!(why.contains("not a loss"), "{why}");
    }
    assert_eq!(asked.live_losses().await, "0 of 0");
}

#[sqlx::test(migrations = false)]
async fn a_file_given_by_hand_covers_only_itself_and_can_be_undone(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.give_files().await;
    asked.give_files().await;
    asked.copy().await;
    let of = asked.package().await;
    let now = clock::now() + time::Duration::days(31);
    let later = now + time::Duration::DAY;
    asked.delete(of.departure, &of.files[0].1).await;
    let by_hand = |file: usize| format!("--reason by-hand --file {}", of.files[file].0);
    let accepted = asked.accept(&of, &by_hand(0), now).await.unwrap();

    asked.delete(of.departure, &of.files[1].1).await;
    asked.originals_at(later).await;
    assert_eq!(
        asked.copies().await,
        "agency true, waits 1",
        "nobody decided about the second"
    );
    asked.accept(&of, &by_hand(1), now).await.unwrap();
    let undo = format!("undo {}", decision(&accepted));
    asked.command(&undo, now).await.unwrap();
    assert!(asked.command(&undo, now).await.is_err(), "only once");
    asked.originals_at(later).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked.accept(&of, &by_hand(0), now).await.unwrap();
    asked.originals_at(later).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

#[sqlx::test(migrations = false)]
async fn a_changed_file_never_arrives_and_a_found_one_does(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.give_files().await;
    asked.give_files().await;
    asked.copy().await;
    let of = asked.package().await;
    let person = &asked.people[1];
    asked.open_account(person).await;
    let [changed, found] = &of.files[..] else {
        panic!("{:?}", of.files);
    };
    asked
        .put(of.departure, &changed.1, b"of somebody else")
        .await;
    asked.delete(of.departure, &found.1).await;
    let now = clock::now();
    let later = now + time::Duration::DAY;
    let both = format!("--reason by-hand --file {} --file {}", changed.0, found.0);
    asked.accept(&of, &both, now).await.unwrap();
    asked.arrive_at(later - time::Duration::MINUTE).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");

    asked.put(of.departure, &found.1, b"rg").await;
    asked.arrive_at(later).await;
    assert_eq!(asked.copies().await, "agency true, waits 0");
    let missing = "SELECT missing_files::text FROM customers.arrivals";
    assert_eq!(text(&asked.pool, missing).await, "{rg.pdf}");
    let account = "SELECT id::text FROM auth.workspaces WHERE kind = 'individual' AND name = 'Conta Inventada'";
    let account: Uuid = text(&asked.pool, account).await.parse().unwrap();
    let storage = &asked.context.storage;
    let there = storage.list(account, "contact-documents").await.unwrap();
    let [key] = &there[..] else {
        panic!("{there:?}");
    };
    let bytes = storage.read(account, key).await.unwrap();
    assert_eq!(bytes.as_deref(), Some(&b"rg"[..]));
    let packages = storage.list(of.departure, "departure-packages").await;
    assert!(packages.unwrap().is_empty());
    assert_eq!(
        asked.live_losses().await,
        "1 of 2",
        "the one that was found covers no other"
    );
    asked
        .originals_at(clock::now() + time::Duration::days(32))
        .await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn who_arrived_without_files_is_decided_by_how_many(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.give_files().await;
    asked.copy().await;
    let of = asked.package().await;
    asked.open_account(&asked.people[1]).await;
    asked.arrive().await;
    asked
        .run("UPDATE customers.arrivals SET missing_files = '{rg.pdf}'")
        .await;
    let now = clock::now() + time::Duration::days(31);
    let later = now + time::Duration::DAY;
    let why = refusal(asked.accept(&of, "--reason lost --arrived 1", now).await);
    assert!(why.contains("still has the original"), "{why}");
    let why = refusal(asked.accept(&of, "--reason by-hand --arrived 2", now).await);
    assert!(why.contains("1 files were missing"), "{why}");
    asked
        .accept(&of, "--reason by-hand --arrived 1", now)
        .await
        .unwrap();

    asked
        .run("UPDATE customers.arrivals SET missing_files = '{rg.pdf,cpf.pdf}'")
        .await;
    asked.originals_at(later).await;
    assert_eq!(asked.copies().await, "agency true, waits 0");
    asked
        .accept(&of, "--reason by-hand --arrived 2", now)
        .await
        .unwrap();
    let decided = "SELECT string_agg(files::text, ' ') FROM customers.departure_losses";
    assert_eq!(text(&asked.pool, decided).await, "1 1");
    asked
        .run("UPDATE customers.arrivals SET missing_files = '{rg.pdf,cpf.pdf,cnh.pdf}'")
        .await;
    asked.originals_at(later).await;
    assert_eq!(asked.copies().await, "agency true, waits 0");
    asked
        .run("UPDATE customers.arrivals SET missing_files = '{rg.pdf,cpf.pdf}'")
        .await;
    asked.originals_at(later).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn a_decision_and_a_routine_at_the_same_moment_never_both_count(pool: PgPool) {
    let asked = Asked::begin(pool, 2).await;
    asked.give_files().await;
    asked.copy().await;
    let now = clock::now() + time::Duration::days(31);
    let later = now + time::Duration::DAY;
    let of = asked.package().await;
    asked.delete(of.departure, &of.files[0].1).await;
    let by_hand = format!("--reason by-hand --file {}", of.files[0].0);
    let accepted = asked.accept(&of, &by_hand, now).await.unwrap();
    let undo = format!("undo {}", decision(&accepted));
    let (undone, ()) = one_behind_the_other_at(
        &asked.pool,
        LOSSES,
        asked.command(&undo, now),
        asked.originals_at(later),
    )
    .await;
    undone.unwrap();
    let kept = "SELECT (anonymized_at IS NULL)::text FROM customers.contacts \
                WHERE id = (SELECT contact_id FROM customers.departure_losses LIMIT 1)";
    assert_eq!(text(&asked.pool, kept).await, "true");

    let accepted = asked.accept(&of, &by_hand, now).await.unwrap();
    let undo = format!("undo {}", decision(&accepted));
    let ((), undone) = one_behind_the_other(
        &asked.pool,
        asked.originals_at(later),
        asked.command(&undo, now),
    )
    .await;
    assert!(undone.is_err());
    assert_eq!(text(&asked.pool, kept).await, "false");
}

#[sqlx::test(migrations = false)]
async fn a_decision_behind_an_arrival_reads_it_again(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.give_files().await;
    asked.copy().await;
    let of = asked.package().await;
    asked
        .run("UPDATE customers.departure_package_files SET storage_key = NULL, sha256 = NULL")
        .await;
    asked.open_account(&asked.people[1]).await;
    let by_hand = format!("--reason by-hand --file {}", of.files[0].0);
    let ((), accepted) = one_behind_the_other(
        &asked.pool,
        asked.arrive(),
        asked.accept(&of, &by_hand, clock::now()),
    )
    .await;
    assert!(refusal(accepted).contains("changed meanwhile"));
    assert_eq!(asked.live_losses().await, "0 of 0");
}

const DOCUMENTS: &str = "SELECT count(*)::text FROM customers.contact_documents WHERE deleted_at IS NULL \
     AND workspace_id = (SELECT workspace_id FROM customers.departures)";

impl Asked {
    /// The routine finds the only original back, then cannot read it. Only without it does the copy go.
    async fn is_kept_until_the_original_is_gone(&mut self, of: &Package, now: OffsetDateTime) {
        let original = &of.files[0].2;
        self.put(of.agency, original, b"rg").await;
        self.originals_at(now).await;
        assert_eq!(text(&self.pool, DOCUMENTS).await, "1", "it opens");
        assert_eq!(self.files_of_the_agency().await, 1);

        self.delete(of.agency, original).await;
        let storage = self.context.storage.clone();
        self.context.storage = Arc::new(originals::UnreadableStorage(storage.clone()));
        self.originals_at(now).await;
        assert_eq!(text(&self.pool, DOCUMENTS).await, "1", "nobody knows");
        self.context.storage = storage;

        self.originals_at(now).await;
        assert_eq!(text(&self.pool, DOCUMENTS).await, "0");
    }
}

#[sqlx::test(migrations = false)]
async fn an_original_that_is_back_after_the_decision_is_kept(pool: PgPool) {
    let mut asked = Asked::begin(pool, 1).await;
    asked.give_files().await;
    asked.copy().await;
    let of = asked.package().await;
    // Without a file outside, only the original is read.
    asked
        .run("UPDATE customers.departure_package_files SET storage_key = NULL, sha256 = NULL")
        .await;
    asked.delete(of.agency, &of.files[0].2).await;
    let now = clock::now() + time::Duration::days(31);
    let lost = format!("--reason lost --file {}", of.files[0].0);
    asked.accept(&of, &lost, now).await.unwrap();
    let later = now + time::Duration::DAY;
    asked.is_kept_until_the_original_is_gone(&of, later).await;
}

#[sqlx::test(migrations = false)]
async fn an_original_that_is_back_after_the_arrival_is_kept(pool: PgPool) {
    let mut asked = Asked::begin(pool, 1).await;
    asked.give_files().await;
    asked.copy().await;
    let of = asked.package().await;
    asked.open_account(&asked.people[1]).await;
    asked.arrive().await;
    asked
        .run("UPDATE customers.arrivals SET missing_files = '{rg.pdf}'")
        .await;
    asked.delete(of.agency, &of.files[0].2).await;
    let now = clock::now() + time::Duration::days(31);
    let lost = "--reason lost --arrived 1";
    asked.accept(&of, lost, now).await.unwrap();
    let later = now + time::Duration::DAY;
    asked.is_kept_until_the_original_is_gone(&of, later).await;
}

/// The copy of the customer is gone, and the file that names nobody is still in the deal.
async fn with_a_file_of_nobody(pool: PgPool) -> (Asked, Package) {
    let asked = Asked::begin(pool, 1).await;
    asked.give_files().await;
    asked.copy().await;
    let mut of = asked.package().await;
    asked.open_account(&asked.people[1]).await;
    asked.arrive().await;
    asked
        .originals_at(clock::now() + time::Duration::days(31))
        .await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
    asked.give_files().await;
    for sql in [
        "UPDATE customers.contact_documents t SET contact_id = NULL, \
         deal_id = (SELECT d.id FROM customers.deals d WHERE d.workspace_id = t.workspace_id) \
         WHERE t.deleted_at IS NULL AND t.workspace_id = (SELECT workspace_id FROM customers.departures)",
        "UPDATE customers.arrivals SET missing_files = '{rg.pdf}'",
    ] {
        asked.run(sql).await;
    }
    let file = "SELECT storage_key FROM customers.contact_documents WHERE deleted_at IS NULL \
                AND contact_id IS NULL";
    of.files[0].2 = text(&asked.pool, file).await;
    (asked, of)
}

const DECIDE: &str = "INSERT INTO customers.departure_losses (id, workspace_id, departure_id, contact_id, files, \
     reason, decided_by, decided_at, document_id) \
     SELECT gen_random_uuid(), workspace_id, departure_id, contact_id, 1, $1, 'Luan', $2, $3 \
     FROM customers.departure_contacts";

impl Asked {
    async fn decide(&self, reason: &str, at: OffsetDateTime, document_id: Option<Uuid>) {
        let decided = sqlx::query(DECIDE).bind(reason).bind(at).bind(document_id);
        decided.execute(&self.pool).await.unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn a_file_of_nobody_goes_24_hours_after_the_decision(pool: PgPool) {
    let (asked, _) = with_a_file_of_nobody(pool).await;
    let now = clock::now() + time::Duration::days(40);
    let later = now + time::Duration::DAY;
    asked.originals_at(now).await;
    assert_eq!(text(&asked.pool, DOCUMENTS).await, "1", "nobody decided");
    asked.decide("by_hand", now, None).await;
    asked.originals_at(later - time::Duration::MINUTE).await;
    assert_eq!(text(&asked.pool, DOCUMENTS).await, "1");
    asked
        .run("UPDATE customers.departure_losses SET ended_at = now()")
        .await;
    asked.originals_at(later).await;
    assert_eq!(text(&asked.pool, DOCUMENTS).await, "1", "undone");

    asked.decide("by_hand", now, None).await;
    asked.originals_at(later).await;
    assert_eq!(
        text(&asked.pool, DOCUMENTS).await,
        "0",
        "by hand, the original opens"
    );
    assert_eq!(asked.files_of_the_agency().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_file_of_nobody_that_is_back_is_kept(pool: PgPool) {
    let (mut asked, of) = with_a_file_of_nobody(pool).await;
    let now = clock::now() + time::Duration::days(40);
    asked.decide("lost", now, None).await;
    let later = now + time::Duration::DAY;
    asked.is_kept_until_the_original_is_gone(&of, later).await;
}

/// Decided while they waited, so by the id, which stays after the arrival.
#[sqlx::test(migrations = false)]
async fn a_file_of_nobody_decided_by_its_id_is_kept_too(pool: PgPool) {
    let (mut asked, of) = with_a_file_of_nobody(pool).await;
    // Another name, so that only the id finds it.
    asked
        .run(
            "UPDATE customers.contact_documents SET file_name = 'cpf.pdf' WHERE contact_id IS NULL",
        )
        .await;
    let file = "SELECT id::text FROM customers.contact_documents WHERE contact_id IS NULL AND deleted_at IS NULL";
    let file = text(&asked.pool, file).await.parse().unwrap();
    let now = clock::now() + time::Duration::days(40);
    asked.decide("lost", now, Some(file)).await;
    let later = now + time::Duration::DAY;
    asked.is_kept_until_the_original_is_gone(&of, later).await;
}
