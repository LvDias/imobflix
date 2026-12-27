use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use shared_kernel::Storage;

use super::*;
use crate::cleanup::{self, CleanupStorage};
use crate::property_members::properties_context;
use crate::routines;

/// From 2023, so no upload is still on its way. One for each cleanup, and nothing points to them.
const LEFT_BEHIND: [&str; 5] = [
    "profiles/01890000-0000-7000-8000-000000000001.jpg",
    "contact-documents/01890000-0000-7000-8000-000000000002.pdf",
    "property-photos/01890000-0000-7000-8000-000000000003/original",
    "property-documents/01890000-0000-7000-8000-000000000004.pdf",
    "development-files/01890000-0000-7000-8000-000000000005.pdf",
];

const A_CUSTOMER: &str = "INSERT INTO customers.contacts (id, workspace_id, version, contact_type, name, whatsapp, \
    profiles, first_contact_on, legal_basis, created_at, updated_at) VALUES (gen_random_uuid(), $1, 1, 'person', \
    'Lia Inventada', '+5562911111111', '{}', current_date, 'pre_contract', now(), now())";

/// Lists the files, while it is not closed, and refuses to erase them.
#[derive(Default)]
struct RefusesToErase {
    files: InMemoryStorage,
    refused: Mutex<Vec<String>>,
    is_closed: AtomicBool,
    never_answers: AtomicBool,
}

#[async_trait]
impl Storage for RefusesToErase {
    async fn put(
        &self,
        workspace_id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError> {
        self.files.put(workspace_id, key, bytes, content_type).await
    }

    async fn read(&self, workspace_id: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        self.files.read(workspace_id, key).await
    }

    async fn presigned_get(
        &self,
        workspace_id: Uuid,
        key: &str,
        expires_in: Duration,
    ) -> Result<String, UseCaseError> {
        self.files
            .presigned_get(workspace_id, key, expires_in)
            .await
    }

    async fn delete(&self, _: Uuid, key: &str) -> Result<(), UseCaseError> {
        self.refused.lock().unwrap().push(key.into());
        Err(UseCaseError::ExternalService("read only".into()))
    }

    async fn list(&self, workspace_id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        if self.never_answers.load(Ordering::Relaxed) {
            std::future::pending::<()>().await;
        }
        if self.is_closed.load(Ordering::Relaxed) {
            return Err(UseCaseError::ExternalService("no answer".into()));
        }
        self.files.list(workspace_id, folder).await
    }
}

fn alert(email: &Arc<InMemoryEmailGateway>, auth: &AuthContext) -> Arc<OperatorAlert> {
    Arc::new(OperatorAlert {
        to: auth::Email::parse("alerta@example.com").ok(),
        email_gateway: email.clone(),
        rate_limiter: auth.rate_limiter(),
    })
}

#[sqlx::test(migrations = false)]
async fn the_operator_is_told_when_no_cleanup_can_erase(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    for sql in [
        A_CUSTOMER,
        "INSERT INTO properties.code_counters (workspace_id, last_number) VALUES ($1, 1)",
    ] {
        let account = sqlx::query(sql).bind(ana.workspace_id);
        account.execute(&pool).await.unwrap();
    }
    let email = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(pool.clone(), email.clone(), Arc::default());
    let customers = customers_context(&pool, &auth);
    let properties = properties_context(pool.clone(), &auth, &customers, roomy());
    let refusing = Arc::new(RefusesToErase::default());
    for key in LEFT_BEHIND {
        let file = refusing.put(ana.workspace_id, key, vec![1], "application/pdf");
        file.await.unwrap();
    }
    let storage = Arc::new(CleanupStorage::new(refusing.clone(), alert(&email, &auth)));

    // Each routine does its first round when it starts.
    for round in 1..=2 {
        assert!(email.sent().is_empty(), "told in the first round");
        let routines = cleanup::start(storage.clone(), &auth, &customers, &properties);
        for _ in 0..500 {
            let is_told = round == 1 || !email.sent().is_empty();
            if refusing.refused.lock().unwrap().len() >= LEFT_BEHIND.len() && is_told {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        for routine in routines {
            routine.abort();
            let _ = routine.await;
        }
        let mut refused = std::mem::take(&mut *refusing.refused.lock().unwrap());
        refused.sort();
        let mut all = LEFT_BEHIND.to_vec();
        all.sort_unstable();
        assert_eq!(refused, all, "round {round}");
    }

    let sent = email.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, "alerta@example.com");
    for hidden in ["01890000", "read only", &ana.workspace_id.to_string()] {
        assert!(!sent[0].text.contains(hidden), "{}", sent[0].text);
    }
}

#[sqlx::test(migrations = false)]
async fn one_failure_is_not_told_and_the_e_mail_goes_once_a_day(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let email = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(pool.clone(), email.clone(), Arc::default());
    let refusing = Arc::new(RefusesToErase::default());
    let storage = CleanupStorage::new(refusing, alert(&email, &auth));
    let (owner, key) = (Uuid::now_v7(), LEFT_BEHIND[0]);

    storage.delete(owner, key).await.unwrap_err();
    storage.delete(owner, LEFT_BEHIND[1]).await.unwrap_err();
    assert!(email.sent().is_empty(), "two files, once each");
    // A refused e-mail does not take the one of the day.
    email.refuse(true);
    storage.delete(owner, key).await.unwrap_err();
    email.refuse(false);
    for _ in 0..4 {
        storage.delete(owner, key).await.unwrap_err();
    }
    assert_eq!(email.sent().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_folder_that_cannot_be_listed_is_told_unless_it_opens_again(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let email = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(pool.clone(), email.clone(), Arc::default());
    let folder = Arc::new(RefusesToErase::default());
    let storage = CleanupStorage::new(folder.clone(), alert(&email, &auth));
    let owner = Uuid::now_v7();

    folder.is_closed.store(true, Ordering::Relaxed);
    storage.list(owner, "profiles").await.unwrap_err();
    folder.is_closed.store(false, Ordering::Relaxed);
    storage.list(owner, "profiles").await.unwrap();
    folder.is_closed.store(true, Ordering::Relaxed);
    storage.list(owner, "profiles").await.unwrap_err();
    assert!(email.sent().is_empty(), "it opened between the two");
    storage.list(owner, "profiles").await.unwrap_err();
    assert_eq!(email.sent().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_storage_that_does_not_answer_does_not_hold_the_values_kept_for_30_days(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    for sql in [
        A_CUSTOMER,
        "INSERT INTO customers.contact_data_facts (workspace_id, contact_id, block, member_id, recorded_at, \
         replaced_at, kept_value) SELECT workspace_id, id, 'address', gen_random_uuid(), now() - interval '31 days', \
         now() - interval '31 days', '\\x01' FROM customers.contacts WHERE workspace_id = $1",
    ] {
        let account = sqlx::query(sql).bind(ana.workspace_id);
        assert_eq!(account.execute(&pool).await.unwrap().rows_affected(), 1);
    }
    let auth = auth_context(pool.clone(), Arc::default(), Arc::default());
    let storage = Arc::new(RefusesToErase::default());
    storage.never_answers.store(true, Ordering::Relaxed);
    let customers = CustomersContext {
        storage,
        ..customers_context(&pool, &auth)
    };
    let routine = tokio::spawn(customers::clean_up(customers));
    let kept = "SELECT count(*) FROM customers.contact_data_facts WHERE kept_value IS NOT NULL";
    let mut left = 1;
    for _ in 0..500 {
        left = sqlx::query_scalar::<_, i64>(kept)
            .fetch_one(&pool)
            .await
            .unwrap();
        if left == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    routine.abort();
    assert_eq!(left, 0);
}

#[sqlx::test(migrations = false)]
async fn the_operator_gets_one_email_a_day_with_the_name_of_a_routine_that_stopped(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let email = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(pool.clone(), email.clone(), Arc::default());
    let alert = alert(&email, &auth);

    email.refuse(true);
    assert!(alert.routine_stopped("invented routine").await.is_err());
    email.refuse(false);
    let person = "Lia Inventada";
    let routine = routines::start("invented routine", &alert, person, |person| async move {
        assert!(person.is_empty(), "{person}");
    });
    for _ in 0..500 {
        if !email.sent().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(!routine.is_finished(), "it starts again later");
    routine.abort();
    for name in ["invented routine", "another routine"] {
        alert.routine_stopped(name).await.unwrap();
    }

    let sent = email.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, "alerta@example.com");
    assert!(sent[0].text.contains("\"invented routine\""));
    for text in [&sent[0].subject, &sent[0].text] {
        assert!(!text.contains("Lia"), "{text}");
    }
}
