use std::sync::Arc;
use std::time::Duration;

use shared_kernel::clock;
use time::OffsetDateTime;
use tokio::time::sleep;

use crate::application::ports::{OwnerNoticeMailer, WaitingMailer};
use crate::application::usecases::contact_document::clean_up::CleanUpContactDocumentsUseCase;
use crate::application::usecases::departure::arrive::ArriveUseCase;
use crate::application::usecases::departure::broker_request::BrokerRequestUseCase;
use crate::application::usecases::departure::clean_up::CleanUpPackagesUseCase;
use crate::application::usecases::departure::copy::CopyDeparturesUseCase;
use crate::application::usecases::departure::erase_originals::EraseOriginalsUseCase;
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
    PostgresOriginalTermRepository, PostgresOwnerNoticeRepository, PostgresPrivacyRepository,
    PostgresWaitingTermRepository,
};

const EMAIL_INTERVAL: Duration = Duration::from_secs(300);
const ERASURE_INTERVAL: Duration = Duration::from_secs(60 * 60);
const DEPARTURE_INTERVAL: Duration = Duration::from_secs(60 * 60);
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

pub fn departure_holds(context: &CustomersContext) -> ExpireHoldsUseCase {
    ExpireHoldsUseCase {
        holds: Arc::new(PostgresHoldRepository::new(context.pool.clone())),
    }
}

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

/// Nothing calls it yet: its switch comes with the guides of the restore.
pub fn departure_originals(
    context: &CustomersContext,
    mailer: Arc<dyn WaitingMailer>,
) -> EraseOriginalsUseCase {
    EraseOriginalsUseCase {
        originals: Arc::new(PostgresOriginalTermRepository::new(context.pool.clone())),
        mailer,
        storage: context.storage.clone(),
    }
}

/// Starts only together with `departure_originals`.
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

/// What delivers the customers to who left.
pub struct PackageRoutines(Option<(ExpireHoldsUseCase, CopyDeparturesUseCase, ArriveUseCase)>);

/// With `is_on` false no customer is copied, arrives or leaves a hold by its term. After a restore, who
/// was erased since the copy would go again.
pub fn package_routines(context: &CustomersContext, is_on: bool) -> PackageRoutines {
    PackageRoutines(is_on.then(|| {
        (
            departure_holds(context),
            departure_copies(context),
            departure_arrivals(context),
        )
    }))
}

impl PackageRoutines {
    /// One that fails does not stop the others.
    pub async fn handle(&self, now: OffsetDateTime) {
        let Some((holds, copies, arrivals)) = &self.0 else {
            return;
        };
        if let Err(error) = holds.handle(now).await {
            tracing::error!(%error, "holds were not ended, will run again");
        }
        if let Err(error) = copies.handle(now).await {
            tracing::error!(%error, "who left was not copied, will run again");
        }
        if let Err(error) = arrivals.handle(now).await {
            tracing::error!(%error, "nobody arrived, will run again");
        }
    }
}

/// The notices and the requests of the customers, which have a term.
pub struct DepartureRoutines {
    notices: TellWhoLeftUseCase,
    requests: SettleCustomerRequestsUseCase,
    broker_requests: BrokerRequestUseCase,
}

pub fn departure_routines(
    context: &CustomersContext,
    mailer: Arc<dyn WaitingMailer>,
) -> DepartureRoutines {
    DepartureRoutines {
        notices: departure_notices(context, mailer.clone()),
        requests: departure_requests(context, mailer),
        broker_requests: broker_requests(context),
    }
}

impl DepartureRoutines {
    /// One that fails does not stop the others.
    pub async fn handle(&self, now: OffsetDateTime) {
        if let Err(error) = self.notices.handle(now).await {
            tracing::error!(%error, "who left was not told, will run again");
        }
        if let Err(error) = self.requests.handle(now).await {
            tracing::error!(%error, "requests of customers who left were not settled, will run again");
        }
        if let Err(error) = self.broker_requests.handle(now).await {
            tracing::error!(%error, "requests of who left were not settled, will run again");
        }
    }
}

/// A task of its own: many files, or a storage that does not answer, never hold `follow_departures`.
pub async fn deliver_packages(context: CustomersContext, is_on: bool) {
    let routines = package_routines(&context, is_on);
    loop {
        routines.handle(clock::now()).await;
        sleep(DEPARTURE_INTERVAL).await;
    }
}

pub async fn follow_departures(context: CustomersContext, mailer: Arc<dyn WaitingMailer>) {
    let routines = departure_routines(&context, mailer);
    loop {
        routines.handle(clock::now()).await;
        sleep(DEPARTURE_INTERVAL).await;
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
