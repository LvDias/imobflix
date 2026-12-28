use std::sync::Arc;
use std::time::Duration;

use shared_kernel::{UseCaseError, clock};
use time::OffsetDateTime;
use tokio::time::sleep;

use crate::application::ports::{AccountSheets, AppointmentHours, DayAgenda};
use crate::application::usecases::account_export::prepare::PrepareAccountExportUseCase;
use crate::application::usecases::cleanup::run::RunCleanupUseCase;
use crate::application::usecases::morning_email::send::SendMorningEmailUseCase;
use crate::application::usecases::notice::send_due::SendDueNoticesUseCase;
use crate::application::usecases::push_device::send_due::SendDuePushNoticesUseCase;
use crate::application::usecases::terms::announce::AnnounceTermsUseCase;
use crate::context::AuthContext;
use crate::infra::database::{
    PostgresAccountExportRepository, PostgresCleanupRepository, PostgresMorningEmailRepository,
    PostgresNoticeRepository, PostgresPushDeviceRepository, PostgresTermsEmailRepository,
};

const NOTICE_INTERVAL: Duration = Duration::from_secs(1);
const PUSH_INTERVAL: Duration = Duration::from_secs(60);
const TERMS_EMAIL_INTERVAL: Duration = Duration::from_secs(1);
const TERMS_EMAIL_PAUSE: Duration = Duration::from_secs(60);
const MORNING_EMAIL_INTERVAL: Duration = Duration::from_secs(1);
const MORNING_EMAIL_PAUSE: Duration = Duration::from_secs(5 * 60);
const ACCOUNT_EXPORT_PAUSE: Duration = Duration::from_secs(20);
const CLEANUP_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

pub fn notices(context: &AuthContext) -> SendDueNoticesUseCase {
    SendDueNoticesUseCase {
        notice_repository: Arc::new(PostgresNoticeRepository::new(context.pool.clone())),
        email_gateway: context.email_gateway.clone(),
        web_url: context.config.web_url.clone(),
        support_email: context.config.support_email.clone(),
    }
}

pub async fn send_notices(context: AuthContext) {
    let notices = notices(&context);
    loop {
        if let Err(error) = notices.handle().await {
            tracing::error!(%error, "notices were not read, will retry");
        }
        sleep(NOTICE_INTERVAL).await;
    }
}

/// None: off, and nothing is ever sent.
pub fn push_notices(
    context: &AuthContext,
    appointments: Arc<dyn AppointmentHours>,
) -> Option<SendDuePushNoticesUseCase> {
    Some(SendDuePushNoticesUseCase {
        devices: Arc::new(PostgresPushDeviceRepository::new(context.pool.clone())),
        appointments,
        gateway: context.push_gateway.clone()?,
        secrets: context.secrets.clone(),
    })
}

pub async fn send_push_notices(context: AuthContext, appointments: Arc<dyn AppointmentHours>) {
    let Some(notices) = push_notices(&context, appointments) else {
        return;
    };
    loop {
        if let Err(error) = notices.handle().await {
            tracing::error!(%error, "the notices to the devices were not read, will retry");
        }
        sleep(PUSH_INTERVAL).await;
    }
}

pub async fn announce_terms(context: AuthContext) {
    if context.config.terms.is_empty() {
        return;
    }
    let announce = AnnounceTermsUseCase {
        schedule: context.config.terms.clone(),
        terms_email_repository: Arc::new(PostgresTermsEmailRepository::new(context.pool.clone())),
        email_gateway: context.email_gateway.clone(),
        web_url: context.config.web_url.clone(),
    };
    loop {
        let wait = match announce.handle().await {
            Ok(true) => TERMS_EMAIL_INTERVAL,
            Ok(false) => TERMS_EMAIL_PAUSE,
            Err(error) => {
                tracing::warn!(%error, "an e-mail about the terms was not sent, will retry");
                TERMS_EMAIL_PAUSE
            }
        };
        sleep(wait).await;
    }
}

/// The e-mail of the morning of the next person who waits for it. False when nobody does.
pub async fn send_next_morning_email(
    context: &AuthContext,
    agenda: Arc<dyn DayAgenda>,
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    SendMorningEmailUseCase {
        morning_email_repository: Arc::new(PostgresMorningEmailRepository::new(
            context.pool.clone(),
        )),
        agenda,
        terms_check: context.terms_check(),
        email_gateway: context.email_gateway.clone(),
        web_url: context.config.web_url.clone(),
    }
    .handle(now)
    .await
}

pub async fn send_morning_emails(context: AuthContext, agenda: Arc<dyn DayAgenda>) {
    loop {
        let wait = match send_next_morning_email(&context, agenda.clone(), clock::now()).await {
            Ok(true) => MORNING_EMAIL_INTERVAL,
            Ok(false) => MORNING_EMAIL_PAUSE,
            Err(error) => {
                tracing::warn!(%error, "the morning e-mails were not read, will retry");
                MORNING_EMAIL_PAUSE
            }
        };
        sleep(wait).await;
    }
}

/// The next file of an account that waits, and the next one that must go. False when there was neither.
pub async fn prepare_next_account_export(
    context: &AuthContext,
    sheets: Arc<dyn AccountSheets>,
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    PrepareAccountExportUseCase {
        account_export_repository: Arc::new(PostgresAccountExportRepository::new(
            context.pool.clone(),
        )),
        sheets,
        storage: context.storage.clone(),
        is_enabled: context.config.account_export_enabled,
    }
    .handle(now)
    .await
}

/// It also runs with the files of the accounts turned off, to erase what was left.
pub async fn prepare_account_exports(context: AuthContext, sheets: Arc<dyn AccountSheets>) {
    loop {
        match prepare_next_account_export(&context, sheets.clone(), clock::now()).await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => {
                tracing::error!(%error, "the files of the accounts were not looked at, will retry");
            }
        }
        sleep(ACCOUNT_EXPORT_PAUSE).await;
    }
}

pub async fn clean_up(context: AuthContext) {
    let cleanup = RunCleanupUseCase {
        cleanup_repository: Arc::new(PostgresCleanupRepository::new(context.pool.clone())),
        storage: context.storage.clone(),
        person_event_retention: context.config.person_event_retention,
    };
    loop {
        cleanup.handle().await;
        sleep(CLEANUP_INTERVAL).await;
    }
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::application::gateways::InMemoryEmailGateway;
    use crate::application::repositories::traits::{NoticeRepository, UserRepository};
    use crate::enterprise::entities::{Notice, NoticeKind, TermsSchedule};
    use crate::infra::database::PostgresUserRepository;
    use crate::test_support::{context, insert_user};

    async fn rows(pool: &PgPool) -> i64 {
        sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM auth.notices) + (SELECT count(*) FROM auth.contact_changes)",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn until_empty(pool: &PgPool) {
        for _ in 0..500 {
            if rows(pool).await == 0 {
                return;
            }
            sleep(Duration::from_millis(10)).await;
        }
        panic!("the job did nothing");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_notice_left_by_a_stopped_process_is_sent_by_the_next_one(pool: PgPool) {
        let id = insert_user(&pool, "ana@example.com", "62900000001").await;
        let users = PostgresUserRepository::new(pool.clone());
        let user = users.find_by_id(id).await.unwrap().unwrap();
        let notice = Notice::new(&user, NoticeKind::PasswordChanged, clock::now());
        let repository = PostgresNoticeRepository::new(pool.clone());
        repository.save(&notice).await.unwrap();
        let emails = Arc::new(InMemoryEmailGateway::default());
        let mut context = context(pool.clone());
        context.email_gateway = emails.clone();

        let job = tokio::spawn(send_notices(context));
        until_empty(&pool).await;
        job.abort();

        assert_eq!(emails.sent().len(), 1);
        assert_eq!(emails.sent()[0].id, notice.id);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_announced_version_reaches_the_person_by_email(pool: PgPool) {
        insert_user(&pool, "ana@example.com", "62900000001").await;
        let emails = Arc::new(InMemoryEmailGateway::default());
        let mut context = context(pool.clone());
        context.email_gateway = emails.clone();
        context.config.terms = TermsSchedule::parse("1.0@2999-01-15").unwrap();

        let job = tokio::spawn(announce_terms(context));
        let sent = "SELECT count(*) FROM auth.terms_emails WHERE sent_at IS NOT NULL";
        for _ in 0..500 {
            let told: i64 = sqlx::query_scalar(sent).fetch_one(&pool).await.unwrap();
            if told == 1 {
                break;
            }
            sleep(Duration::from_millis(10)).await;
        }
        job.abort();

        assert_eq!(emails.sent().len(), 1);
        assert_eq!(emails.sent()[0].to, "ana@example.com");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_cleanup_runs_as_soon_as_the_process_starts(pool: PgPool) {
        let id = insert_user(&pool, "ana@example.com", "62900000001").await;
        sqlx::query(
            "INSERT INTO auth.contact_changes (user_id, channel, session_id, address, address_normalized, created_at) \
             VALUES ($1, 'email', $1, 'a@example.com', 'a@example.com', now() - interval '25 hours')",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(rows(&pool).await, 1);

        let job = tokio::spawn(clean_up(context(pool.clone())));
        until_empty(&pool).await;
        job.abort();
    }
}
