use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{UseCaseError, clock};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::AccountManagers;
use super::departure_package::term;
use super::owned_properties::{OwnedProperties, has_properties_that_wait};
use crate::application::repositories::traits::{
    Arriving, Departed, Waiting, WaitingTermRepository,
};
use crate::enterprise::entities::WaitingTerm;

pub struct PostgresWaitingTermRepository {
    pool: PgPool,
    managers: Arc<dyn AccountManagers>,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresWaitingTermRepository {
    pub fn new(
        pool: PgPool,
        managers: Arc<dyn AccountManagers>,
        properties: Arc<dyn OwnedProperties>,
    ) -> Self {
        Self {
            pool,
            managers,
            properties,
        }
    }
}

#[derive(sqlx::FromRow)]
struct WaitingRow {
    id: Uuid,
    workspace_id: Uuid,
    departure_id: Uuid,
    contact_id: Uuid,
    user_id: Uuid,
    left_at: OffsetDateTime,
    told_days: Option<i16>,
    refused_since: Option<Date>,
    warned_on: Option<Date>,
    refused_days: i64,
    days_without_provider: i64,
}

impl From<WaitingRow> for Waiting {
    fn from(row: WaitingRow) -> Self {
        Self {
            package: Arriving {
                package_id: row.id,
                departed: Departed {
                    workspace_id: row.workspace_id,
                    departure_id: row.departure_id,
                    contact_id: row.contact_id,
                },
                user_id: row.user_id,
            },
            term: WaitingTerm {
                left_on: clock::business_date(row.left_at),
                told_days: row.told_days.map(i64::from),
                refused_since: row.refused_since,
                warned_on: row.warned_on,
                refused_days: row.refused_days,
                days_without_provider: row.days_without_provider,
            },
        }
    }
}

/// `departures`: pairs of the account and the departure, and all of them without it.
pub(super) async fn waiting_of(
    conn: &mut PgConnection,
    properties: &dyn OwnedProperties,
    departures: Option<&[(Uuid, Uuid)]>,
) -> Result<Vec<Waiting>, UseCaseError> {
    let accounts: BTreeSet<_> = match departures {
        Some(of) => of
            .iter()
            .map(|(workspace_id, _)| Some(*workspace_id))
            .collect(),
        None => BTreeSet::from([None]),
    };
    // Before the packages: a copy checked in between only starts to count in the next run.
    let mut copies = HashMap::new();
    for account in accounts {
        copies.extend(properties.last_copies(conn, account).await?);
    }
    let rows: Vec<WaitingRow> = sqlx::query_as(
            "SELECT p.id, p.workspace_id, p.departure_id, p.contact_id, d.user_id, l.left_at, p.told_days, \
             p.refused_since, p.warned_on, tries.refused_days, tries.days_without_provider \
             FROM customers.departure_packages p JOIN customers.departures d ON d.id = p.departure_id \
             JOIN customers.departure_contacts l ON l.departure_id = p.departure_id AND l.contact_id = p.contact_id \
             CROSS JOIN LATERAL (SELECT count(*) FILTER (WHERE m.provider_worked) AS refused_days, \
             count(*) FILTER (WHERE NOT m.provider_worked) AS days_without_provider \
             FROM customers.departure_wait_emails m \
             WHERE m.user_id = d.user_id AND m.day >= p.refused_since AND m.sent_at IS NULL) AS tries \
             WHERE p.content IS NOT NULL AND p.documents_erased_on IS NULL AND l.left_at IS NOT NULL \
             AND ($1::uuid[] IS NULL OR p.departure_id = ANY ($1)) \
             AND (EXISTS (SELECT FROM customers.departure_package_files f WHERE f.package_id = p.id) \
             OR EXISTS (SELECT FROM customers.departure_package_fields f WHERE f.package_id = p.id \
             AND f.block NOT IN ('name', 'whatsapp', 'email'))) ORDER BY l.left_at, p.id",
        )
        .bind(departures.map(|of| of.iter().map(|(_, id)| *id).collect::<Vec<_>>()))
        .fetch_all(&mut *conn)
        .await?;
    let counted = rows.into_iter().filter_map(|mut row| {
        if let Some(last_copy) = copies.get(&row.contact_id) {
            row.left_at = row.left_at.max((*last_copy)?);
        }
        Some(Waiting::from(row))
    });
    Ok(counted.collect())
}

#[async_trait]
impl WaitingTermRepository for PostgresWaitingTermRepository {
    async fn waiting(&self) -> Result<Vec<Waiting>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        waiting_of(&mut conn, self.properties.as_ref(), None).await
    }

    async fn has_properties(&self, user_id: Uuid) -> Result<bool, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        has_properties_that_wait(&mut conn, self.properties.as_ref(), user_id).await
    }

    async fn claim_email(
        &self,
        user_id: Uuid,
        day: Date,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "INSERT INTO customers.departure_wait_emails AS email (id, user_id, day, attempts, next_attempt_at) \
             VALUES ($1, $2, $3, 1, $4 + interval '5 minutes') \
             ON CONFLICT (user_id, day) DO UPDATE SET attempts = email.attempts + 1, next_attempt_at = $4 + \
             least(interval '5 minutes' * power(2, least(email.attempts, 6)), interval '4 hours') \
             WHERE email.sent_at IS NULL AND email.next_attempt_at <= $4 RETURNING id",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(day)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn accepted(
        &self,
        email_id: Uuid,
        package_ids: &[Uuid],
        days: i64,
        day: Date,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query(
            "WITH sent AS (UPDATE customers.departure_wait_emails SET sent_at = $2 WHERE id = $1) \
             UPDATE customers.departure_packages SET told_days = $4::int8::int2, \
             warned_on = CASE WHEN $5 THEN coalesce(warned_on, $6) ELSE warned_on END WHERE id = ANY ($3)",
        )
        .bind(email_id)
        .bind(now)
        .bind(package_ids)
        .bind(days)
        .bind(WaitingTerm::is_warning(days))
        .bind(day)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn refused(&self, package_ids: &[Uuid], day: Date) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE customers.departure_packages SET refused_since = $2 \
             WHERE id = ANY ($1) AND refused_since IS NULL",
        )
        .bind(package_ids)
        .bind(day)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn to_alert(&self, day: Date) -> Result<i64, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM customers.departure_wait_emails m \
             WHERE m.day = $1 AND m.sent_at IS NULL AND NOT m.provider_worked \
             AND (NOT EXISTS (SELECT FROM customers.departure_wait_emails told \
             WHERE told.user_id = m.user_id AND told.provider_worked) \
             OR EXISTS (SELECT FROM customers.departure_packages p JOIN customers.departures d ON d.id = p.departure_id \
             WHERE d.user_id = m.user_id AND p.refused_since IS NOT NULL AND p.warned_on IS NULL \
             AND p.content IS NOT NULL AND p.documents_erased_on IS NULL))",
        )
        .bind(day)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn provider_worked(&self, day: Date) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE customers.departure_wait_emails SET provider_worked = true \
             WHERE day = $1 AND sent_at IS NULL",
        )
        .bind(day)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn erase_documents(
        &self,
        package: Arriving,
        day: Date,
    ) -> Result<Vec<String>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        if !term::hold(&mut tx, package).await? {
            return Ok(Vec::new());
        }
        // Under the lock: an arrival that failed just now does not cost the documents of who already
        // created the account.
        let managers = self.managers.as_ref();
        if managers
            .owns_individual_account(&mut tx, package.user_id)
            .await?
        {
            return Ok(Vec::new());
        }
        let keys = term::erase_documents(&mut tx, package, day).await?;
        tx.commit().await?;
        Ok(keys)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use shared_kernel::{InMemoryStorage, Storage};
    use time::Duration;
    use time::macros::datetime;

    use super::*;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::ports::{
        LossEmail, RequestEmail, StuckProperty, WaitingEmail, WaitingMailer,
    };
    use crate::application::usecases::departure::wait::WaitForAccountsUseCase;
    use crate::infra::database::TheseManagers;
    use crate::test_support::{insert_contact, member, no_properties};

    const LEFT_AT: OffsetDateTime = datetime!(2026-10-20 12:00 UTC);
    const KEY: &str = "departure-packages/rg.pdf";

    #[derive(Clone, Copy, Default, PartialEq)]
    enum Refuses {
        #[default]
        Nobody,
        ThisPerson,
        Everybody,
    }

    #[derive(Default)]
    struct Mailer {
        refuses: Mutex<Refuses>,
        sent: Mutex<Vec<WaitingEmail>>,
        alerts: Mutex<Vec<i64>>,
    }

    fn refuse(is_refused: bool) -> Result<(), UseCaseError> {
        if is_refused {
            return Err(UseCaseError::ExternalService("refused".into()));
        }
        Ok(())
    }

    #[async_trait]
    impl WaitingMailer for Mailer {
        async fn tell_who_left(
            &self,
            _: Uuid,
            _: Uuid,
            _: i64,
            _: bool,
            _: Option<Date>,
        ) -> Result<(), UseCaseError> {
            unreachable!("it goes out with the departure")
        }

        async fn tell_of_request(&self, _: &RequestEmail) -> Result<(), UseCaseError> {
            unreachable!("it goes out with the request")
        }

        async fn send(&self, email: &WaitingEmail) -> Result<(), UseCaseError> {
            refuse(*self.refuses.lock().unwrap() != Refuses::Nobody)?;
            self.sent.lock().unwrap().push(email.clone());
            Ok(())
        }

        async fn alert(&self, people: i64) -> Result<(), UseCaseError> {
            refuse(*self.refuses.lock().unwrap() == Refuses::Everybody)?;
            self.alerts.lock().unwrap().push(people);
            Ok(())
        }

        async fn alert_of_requests(&self, _: Date) -> Result<(), UseCaseError> {
            unreachable!("it goes out with the requests")
        }

        async fn alert_of_originals(&self, _: Date) -> Result<(), UseCaseError> {
            unreachable!("it goes out with the originals")
        }

        async fn alert_of_properties(
            &self,
            _: Date,
            _: &[StuckProperty],
        ) -> Result<(), UseCaseError> {
            unreachable!("it goes out with the deliveries")
        }

        async fn alert_of_loss(&self, _: &LossEmail) -> Result<(), UseCaseError> {
            unreachable!("only a command sends it")
        }
    }

    struct Fixture {
        wait: WaitForAccountsUseCase,
        mailer: Arc<Mailer>,
        storage: Arc<InMemoryStorage>,
        departure_id: Uuid,
        contact_id: Uuid,
        user_id: Uuid,
    }

    /// One customer who left on day 0, with a CPF, a file and no account to arrive in.
    async fn fixture(pool: &PgPool) -> Fixture {
        let [workspace_id, departure_id, user_id, package_id] =
            std::array::from_fn(|_| Uuid::now_v7());
        let contact = insert_contact(pool, workspace_id, "Ana Inventada").await;
        for sql in [
            "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at) \
             SELECT $2, $1, gen_random_uuid(), $3, gen_random_uuid(), $6 WHERE num_nonnulls($4, $5) = 2",
            "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at) \
             SELECT $1, $2, $5, $6 WHERE num_nonnulls($3, $4) = 2",
            "INSERT INTO customers.departure_fields (workspace_id, departure_id, contact_id, block, value) \
             SELECT $1, $2, $5, block, '\\x01' FROM unnest(ARRAY['name', 'document']) block \
             WHERE num_nonnulls($3, $4, $6) = 3",
            "INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, content, checked_at) \
             SELECT $4, $1, $2, $5, '\\x01', $6 WHERE $3 IS NOT NULL",
            "INSERT INTO customers.departure_package_fields (workspace_id, package_id, block, value) \
             SELECT $1, $4, block, '\\x01' FROM unnest(ARRAY['name', 'document']) block \
             WHERE num_nonnulls($2, $3, $5, $6) = 4",
            "INSERT INTO customers.departure_package_files (id, workspace_id, package_id, document_id, details, \
             storage_key, sha256) SELECT gen_random_uuid(), $1, $4, gen_random_uuid(), '\\x01', \
             'departure-packages/rg.pdf', sha256('rg') WHERE num_nonnulls($2, $3, $5, $6) = 4",
        ] {
            sqlx::query(sql)
                .bind(workspace_id)
                .bind(departure_id)
                .bind(user_id)
                .bind(package_id)
                .bind(contact.id())
                .bind(LEFT_AT)
                .execute(pool)
                .await
                .unwrap();
        }
        let storage = Arc::new(InMemoryStorage::default());
        let kept = storage.put(departure_id, KEY, b"rg".to_vec(), "application/pdf");
        kept.await.unwrap();
        let mailer = Arc::new(Mailer::default());
        let managers = Arc::new(TheseManagers::default());
        Fixture {
            wait: WaitForAccountsUseCase {
                packages: Arc::new(PostgresWaitingTermRepository::new(
                    pool.clone(),
                    managers,
                    no_properties(),
                )),
                members: Arc::new(InMemoryMemberDirectory::default()),
                mailer: mailer.clone(),
                storage: storage.clone(),
            },
            mailer,
            storage,
            departure_id,
            contact_id: contact.id(),
            user_id,
        }
    }

    impl Fixture {
        /// The days an e-mail went out and, when they were erased, the day of it.
        async fn run(&self, days: std::ops::RangeInclusive<i64>) -> (Vec<i64>, Option<i64>) {
            let mut told = Vec::new();
            for day in days {
                let before = self.mailer.sent.lock().unwrap().len();
                let now = LEFT_AT + Duration::days(day);
                // Two servers during a deploy.
                let (one, other) = tokio::join!(self.wait.handle(now), self.wait.handle(now));
                one.unwrap();
                other.unwrap();
                let sent = self.mailer.sent.lock().unwrap().len();
                assert!(sent <= before + 1, "one a day");
                if sent > before {
                    told.push(day);
                }
                if self.storage.get(self.departure_id, KEY).is_none() {
                    return (told, Some(day));
                }
            }
            (told, None)
        }
    }

    async fn erased(pool: &PgPool, contact_id: Uuid) -> (Option<Vec<String>>, String, String, i64) {
        sqlx::query_as(
            "SELECT p.erased_blocks, \
             (SELECT string_agg(block, ' ' ORDER BY block) FROM customers.departure_package_fields WHERE package_id = p.id), \
             (SELECT string_agg(block, ' ' ORDER BY block) FROM customers.departure_fields WHERE contact_id = $1), \
             (SELECT count(*) FROM customers.departure_package_files WHERE package_id = p.id) \
             FROM customers.departure_packages p WHERE p.contact_id = $1 AND p.content IS NOT NULL",
        )
        .bind(contact_id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_documents_go_on_day_91_after_the_notices_and_the_rest_goes_on_waiting(
        pool: PgPool,
    ) {
        shared_kernel::migrate(&pool).await.unwrap();
        let fixture = fixture(&pool).await;
        assert_eq!(fixture.run(0..=90).await, (vec![60, 83, 89], None));
        let (blocks, waits, listed, files) = erased(&pool, fixture.contact_id).await;
        assert_eq!((blocks, files), (None, 1));
        assert_eq!([waits, listed], ["document name", "document name"]);

        assert_eq!(fixture.run(91..=130).await, (vec![], Some(91)));
        assert_eq!(fixture.run(92..=130).await.0, Vec::<i64>::new());
        let (blocks, waits, listed, files) = erased(&pool, fixture.contact_id).await;
        assert_eq!(blocks.unwrap(), ["document", "files"]);
        assert_eq!([waits, listed], ["name", "name"]);
        assert_eq!(files, 0);
        let sent = fixture.mailer.sent.lock().unwrap();
        let last_day = clock::business_date(LEFT_AT + Duration::days(90));
        assert!(
            sent.iter()
                .all(|email| (email.customers, email.last_day) == (1, last_day))
        );
        assert!(fixture.mailer.alerts.lock().unwrap().is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_file_of_two_customers_waits_for_the_last_one_who_left(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let fixture = fixture(&pool).await;
        let workspace_id: Uuid =
            sqlx::query_scalar("SELECT workspace_id FROM customers.departures")
                .fetch_one(&pool)
                .await
                .unwrap();
        // Held in the agency until day 60, and without a document of her own.
        let bia = insert_contact(&pool, workspace_id, "Bia Inventada").await;
        for sql in [
            "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at) \
             SELECT $1, $2, $3, $5 WHERE $4 IS NOT NULL",
            "INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, content, checked_at) \
             SELECT gen_random_uuid(), $1, $2, $3, '\\x01', $5 WHERE $4 IS NOT NULL",
            "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, storage_key, \
             content_type, size_bytes, created_at, updated_at) SELECT document_id, $1, $3, 'other', 'rg.pdf', \
             'contact-documents/rg.pdf', 'application/pdf', 2, $5, $5 FROM customers.departure_package_files \
             WHERE num_nonnulls($2, $4) = 2",
            "INSERT INTO customers.departure_files (workspace_id, departure_id, contact_id, document_id) \
             SELECT $1, $2, contact_id, document_id FROM customers.departure_package_files, \
             unnest(ARRAY[$3, $4]) contact_id WHERE $5 IS NOT NULL",
        ] {
            sqlx::query(sql)
                .bind(workspace_id)
                .bind(fixture.departure_id)
                .bind(bia.id())
                .bind(fixture.contact_id)
                .bind(LEFT_AT + Duration::days(60))
                .execute(&pool)
                .await
                .unwrap();
        }
        assert_eq!(fixture.run(0..=91).await.1, None);
        let (blocks, _, _, files) = erased(&pool, fixture.contact_id).await;
        assert_eq!((blocks.unwrap(), files), (vec!["document".into()], 0));
        let of_bia = fixture.run(92..=170).await;
        assert_eq!(of_bia, (vec![120, 143, 149], Some(151)));
        let files: i64 =
            sqlx::query_scalar("SELECT count(*) FROM customers.departure_package_files")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(files, 0);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn who_is_never_reached_loses_them_on_day_120_and_the_operation_knows(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let fixture = fixture(&pool).await;
        *fixture.mailer.refuses.lock().unwrap() = Refuses::ThisPerson;
        assert_eq!(fixture.run(0..=82).await, (vec![], None));
        assert_eq!(
            *fixture.mailer.alerts.lock().unwrap(),
            [1],
            "the first time"
        );
        assert_eq!(fixture.run(83..=130).await, (vec![], Some(120)));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn nothing_is_erased_while_no_e_mail_goes_out_and_then_the_warning_comes_first(
        pool: PgPool,
    ) {
        shared_kernel::migrate(&pool).await.unwrap();
        let fixture = fixture(&pool).await;
        *fixture.mailer.refuses.lock().unwrap() = Refuses::Everybody;
        assert_eq!(fixture.run(80..=199).await, (vec![], None));
        *fixture.mailer.refuses.lock().unwrap() = Refuses::Nobody;
        assert_eq!(fixture.run(200..=220).await, (vec![200, 206], Some(208)));
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_term_does_not_run_for_who_has_an_individual_account(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let mut fixture = fixture(&pool).await;
        assert_eq!(fixture.run(83..=88).await, (vec![83], None));
        // The arrival keeps failing.
        let mut owner = member("Bia Inventada", true);
        owner.user_id = fixture.user_id;
        owner.is_owner = true;
        let members = InMemoryMemberDirectory::default().with(Uuid::now_v7(), owner);
        fixture.wait.members = Arc::new(members);
        fixture.wait.packages = Arc::new(PostgresWaitingTermRepository::new(
            pool.clone(),
            Arc::new(TheseManagers(vec![fixture.user_id])),
            no_properties(),
        ));
        assert_eq!(fixture.run(89..=130).await, (vec![], None));
    }
}
