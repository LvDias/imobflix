use std::sync::Arc;
use std::time::Duration;

use shared_kernel::clock;
use tokio::time::sleep;

use crate::application::ports::{OwnerNoticeMailer, WaitingMailer};
use crate::application::usecases::contact_document::clean_up::CleanUpContactDocumentsUseCase;
use crate::application::usecases::departure::arrive::ArriveUseCase;
use crate::application::usecases::departure::broker_request::BrokerRequestUseCase;
use crate::application::usecases::departure::clean_up::CleanUpPackagesUseCase;
use crate::application::usecases::departure::copy::CopyDeparturesUseCase;
use crate::application::usecases::departure::expire::ExpireHoldsUseCase;
use crate::application::usecases::departure::settle_requests::SettleCustomerRequestsUseCase;
use crate::application::usecases::departure::tell::TellWhoLeftUseCase;
use crate::application::usecases::departure::wait::WaitForAccountsUseCase;
use crate::application::usecases::erasure::send_emails::SendErasureEmailsUseCase;
use crate::application::usecases::erasure::settle::SettleErasuresUseCase;
use crate::application::usecases::owner_notice::send_emails::SendOwnerNoticeEmailsUseCase;
use crate::application::usecases::privacy::erase_kept_values::EraseKeptValuesUseCase;
use crate::context::CustomersContext;
use crate::infra::database::{
    PostgresArrivalRepository, PostgresBrokerRequestRepository, PostgresContactDocumentRepository,
    PostgresDepartureNoticeRepository, PostgresDeparturePackageRepository,
    PostgresDepartureRequestRepository, PostgresErasureRequestRepository, PostgresHoldRepository,
    PostgresOwnerNoticeRepository, PostgresPrivacyRepository, PostgresWaitingTermRepository,
};

const EMAIL_INTERVAL: Duration = Duration::from_secs(300);
const ERASURE_INTERVAL: Duration = Duration::from_secs(60 * 60);
const CLEANUP_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

pub fn owner_notice_emails(
    context: &CustomersContext,
    mailer: Arc<dyn OwnerNoticeMailer>,
) -> SendOwnerNoticeEmailsUseCase {
    let notices =
        PostgresOwnerNoticeRepository::new(context.pool.clone(), context.encryption.clone());
    SendOwnerNoticeEmailsUseCase::new(Arc::new(notices), mailer)
}

pub fn erasure_emails(
    context: &CustomersContext,
    mailer: Arc<dyn OwnerNoticeMailer>,
) -> SendErasureEmailsUseCase {
    SendErasureEmailsUseCase {
        requests: Arc::new(PostgresErasureRequestRepository::new(
            context.pool.clone(),
            context.encryption.clone(),
        )),
        mailer,
    }
}

pub async fn send_owner_notices(context: CustomersContext, mailer: Arc<dyn OwnerNoticeMailer>) {
    let erasures = erasure_emails(&context, mailer.clone());
    let emails = owner_notice_emails(&context, mailer);
    loop {
        if let Err(error) = erasures.handle(clock::now()).await {
            tracing::error!(%error, "erasure e-mails were not sent, will retry");
        }
        if let Err(error) = emails.handle(clock::now()).await {
            tracing::error!(%error, "owner notices were not sent, will retry");
        }
        sleep(EMAIL_INTERVAL).await;
    }
}

pub fn erasures(context: &CustomersContext) -> SettleErasuresUseCase {
    SettleErasuresUseCase {
        requests: Arc::new(PostgresErasureRequestRepository::new(
            context.pool.clone(),
            context.encryption.clone(),
        )),
        members: context.members.clone(),
        storage: context.storage.clone(),
    }
}

/// Nothing starts this one and the next five: nobody leaves an agency yet.
pub fn departure_copies(context: &CustomersContext) -> CopyDeparturesUseCase {
    CopyDeparturesUseCase {
        packages: packages(context),
        storage: context.storage.clone(),
    }
}

pub fn departure_arrivals(context: &CustomersContext) -> ArriveUseCase {
    ArriveUseCase {
        arrivals: Arc::new(PostgresArrivalRepository::new(
            context.pool.clone(),
            context.encryption.clone(),
        )),
        members: context.members.clone(),
        storage: context.storage.clone(),
    }
}

/// Starts with the route of the departure.
pub fn departure_holds(context: &CustomersContext) -> ExpireHoldsUseCase {
    ExpireHoldsUseCase {
        holds: Arc::new(PostgresHoldRepository::new(context.pool.clone())),
    }
}

/// Starts with the route of the departure.
pub fn departure_notices(
    context: &CustomersContext,
    mailer: Arc<dyn WaitingMailer>,
) -> TellWhoLeftUseCase {
    TellWhoLeftUseCase {
        departures: Arc::new(PostgresDepartureNoticeRepository::new(context.pool.clone())),
        members: context.members.clone(),
        mailer,
    }
}

/// Starts with the route of the departure.
pub fn departure_requests(
    context: &CustomersContext,
    mailer: Arc<dyn WaitingMailer>,
) -> SettleCustomerRequestsUseCase {
    SettleCustomerRequestsUseCase {
        requests: Arc::new(PostgresDepartureRequestRepository::new(
            context.pool.clone(),
            context.encryption.clone(),
        )),
        members: context.members.clone(),
        mailer,
        storage: context.storage.clone(),
    }
}

/// Starts with the route of the departure.
pub fn broker_requests(context: &CustomersContext) -> BrokerRequestUseCase {
    BrokerRequestUseCase {
        requests: Arc::new(PostgresBrokerRequestRepository::new(
            context.pool.clone(),
            context.encryption.clone(),
        )),
        members: context.members.clone(),
        limits: context.limits.clone(),
        passwords: context.passwords.clone(),
        storage: context.storage.clone(),
    }
}

/// Starts only together with the erasure of the original (criterion 74), which does not exist yet.
pub fn departure_waits(
    context: &CustomersContext,
    mailer: Arc<dyn WaitingMailer>,
) -> WaitForAccountsUseCase {
    WaitForAccountsUseCase {
        packages: Arc::new(PostgresWaitingTermRepository::new(
            context.pool.clone(),
            context.managers.clone(),
        )),
        members: context.members.clone(),
        mailer,
        storage: context.storage.clone(),
    }
}

/// Runs even while nothing is copied: a file may be left from before that was turned off.
pub fn departure_leftovers(context: &CustomersContext) -> CleanUpPackagesUseCase {
    CleanUpPackagesUseCase {
        packages: packages(context),
        storage: context.storage.clone(),
    }
}

fn packages(context: &CustomersContext) -> Arc<PostgresDeparturePackageRepository> {
    Arc::new(PostgresDeparturePackageRepository::new(
        context.pool.clone(),
        context.encryption.clone(),
    ))
}

pub async fn apply_erasures(context: CustomersContext) {
    let erasures = erasures(&context);
    loop {
        if let Err(error) = erasures.handle(clock::now()).await {
            tracing::error!(%error, "erasure requests were not applied, will run again");
        }
        sleep(ERASURE_INTERVAL).await;
    }
}

pub async fn clean_up(context: CustomersContext) {
    let leftovers = departure_leftovers(&context);
    let kept_values = EraseKeptValuesUseCase::new(Arc::new(PostgresPrivacyRepository::new(
        context.pool.clone(),
        context.encryption,
    )));
    let cleanup = CleanUpContactDocumentsUseCase::new(
        Arc::new(PostgresContactDocumentRepository::new(context.pool)),
        context.storage,
    );
    loop {
        if let Err(error) = cleanup.handle().await {
            tracing::error!(%error, "contact documents were not cleaned, will run again");
        }
        if let Err(error) = leftovers.handle(clock::now()).await {
            tracing::error!(%error, "files of departures were not cleaned, will run again");
        }
        if let Err(error) = kept_values.handle().await {
            tracing::error!(%error, "kept values were not erased, will run again");
        }
        sleep(CLEANUP_INTERVAL).await;
    }
}
