use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use shared_kernel::{Storage, UseCaseError, clock};
use sqlx::PgPool;
use time::OffsetDateTime;
use tokio::time::sleep;

use crate::application::ports::{OwnerNoticeMailer, SiteLeadMailer, StuckProperty, WaitingMailer};
use crate::application::usecases::broker_form::send_emails::SendSiteLeadEmailsUseCase;
use crate::application::usecases::contact_document::clean_up::CleanUpContactDocumentsUseCase;
use crate::application::usecases::departure::arrive::ArriveUseCase;
use crate::application::usecases::departure::arrive_properties::ArrivePropertiesUseCase;
use crate::application::usecases::departure::broker_request::BrokerRequestUseCase;
use crate::application::usecases::departure::clean_up::CleanUpPackagesUseCase;
use crate::application::usecases::departure::copy::CopyDeparturesUseCase;
use crate::application::usecases::departure::copy_properties::CopyPropertiesUseCase;
use crate::application::usecases::departure::erase_originals::EraseOriginalsUseCase;
use crate::application::usecases::departure::expire::ExpireHoldsUseCase;
use crate::application::usecases::departure::lost_files::LostFilesUseCase;
use crate::application::usecases::departure::settle_requests::SettleCustomerRequestsUseCase;
use crate::application::usecases::departure::stuck_properties::StuckProperties;
use crate::application::usecases::departure::tell::TellWhoLeftUseCase;
use crate::application::usecases::departure::wait::WaitForAccountsUseCase;
use crate::application::usecases::erasure::send_emails::SendErasureEmailsUseCase;
use crate::application::usecases::erasure::settle::SettleErasuresUseCase;
use crate::application::usecases::owner_notice::erase_old::EraseOldNoticesUseCase;
use crate::application::usecases::owner_notice::send_emails::SendOwnerNoticeEmailsUseCase;
use crate::application::usecases::privacy::erase_kept_values::EraseKeptValuesUseCase;
use crate::context::CustomersContext;
use crate::enterprise::value_objects::original_term;
use crate::infra::database::{
    PostgresArrivalRepository, PostgresBrokerRequestRepository, PostgresContactDocumentRepository,
    PostgresDepartureNoticeRepository, PostgresDeparturePackageRepository,
    PostgresDepartureRequestRepository, PostgresErasureRequestRepository, PostgresHoldRepository,
    PostgresLostFileRepository, PostgresOriginalTermRepository, PostgresOwnerNoticeRepository,
    PostgresPrivacyRepository, PostgresPropertyArrivalRepository, PostgresPropertyCopyRepository,
    PostgresSiteLeadNoticeRepository, PostgresWaitingTermRepository,
};

const SITE_LEAD_INTERVAL: Duration = Duration::from_secs(60);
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

pub fn old_notices(context: &CustomersContext) -> EraseOldNoticesUseCase {
    EraseOldNoticesUseCase {
        notices: Arc::new(PostgresOwnerNoticeRepository::new(
            context.pool.clone(),
            context.encryption.clone(),
        )),
        kept_for: context.owner_notice_retention,
    }
}

pub fn erasure_emails(
    context: &CustomersContext,
    mailer: Arc<dyn OwnerNoticeMailer>,
) -> SendErasureEmailsUseCase {
    SendErasureEmailsUseCase {
        requests: Arc::new(PostgresErasureRequestRepository::new(
            context.pool.clone(),
            context.encryption.clone(),
            context.properties.clone(),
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

pub fn site_lead_emails(
    pool: PgPool,
    mailer: Arc<dyn SiteLeadMailer>,
) -> SendSiteLeadEmailsUseCase {
    let notices = PostgresSiteLeadNoticeRepository::new(pool);
    SendSiteLeadEmailsUseCase::new(Arc::new(notices), mailer)
}

pub async fn send_site_leads(pool: PgPool, mailer: Arc<dyn SiteLeadMailer>) {
    let emails = site_lead_emails(pool, mailer);
    loop {
        if let Err(error) = emails.handle(clock::now()).await {
            tracing::error!(%error, "site lead e-mails were not sent, will retry");
        }
        sleep(SITE_LEAD_INTERVAL).await;
    }
}

pub fn erasures(context: &CustomersContext) -> SettleErasuresUseCase {
    SettleErasuresUseCase {
        requests: Arc::new(PostgresErasureRequestRepository::new(
            context.pool.clone(),
            context.encryption.clone(),
            context.properties.clone(),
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

pub fn departure_property_copies(context: &CustomersContext) -> CopyPropertiesUseCase {
    CopyPropertiesUseCase {
        properties: property_copies(context),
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

pub fn departure_property_arrivals(context: &CustomersContext) -> ArrivePropertiesUseCase {
    ArrivePropertiesUseCase {
        arrivals: Arc::new(PostgresPropertyArrivalRepository::new(
            context.pool.clone(),
            context.properties.clone(),
        )),
        members: context.members.clone(),
        storage: context.storage.clone(),
    }
}

pub fn departure_holds(context: &CustomersContext) -> ExpireHoldsUseCase {
    ExpireHoldsUseCase {
        holds: Arc::new(PostgresHoldRepository::new(
            context.pool.clone(),
            context.properties.clone(),
        )),
    }
}

pub fn departure_notices(
    context: &CustomersContext,
    mailer: Arc<dyn WaitingMailer>,
) -> TellWhoLeftUseCase {
    TellWhoLeftUseCase {
        departures: Arc::new(PostgresDepartureNoticeRepository::new(
            context.pool.clone(),
            context.properties.clone(),
        )),
        members: context.members.clone(),
        mailer,
        has_waiting_term: context.departures.has_waiting_term(),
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
            context.properties.clone(),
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
            context.properties.clone(),
        )),
        members: context.members.clone(),
        limits: context.limits.clone(),
        passwords: context.passwords.clone(),
        storage: context.storage.clone(),
    }
}

pub fn departure_originals(
    context: &CustomersContext,
    mailer: Arc<dyn WaitingMailer>,
) -> EraseOriginalsUseCase {
    EraseOriginalsUseCase::new(
        Arc::new(PostgresOriginalTermRepository::new(
            context.pool.clone(),
            context.encryption.clone(),
            context.properties.clone(),
        )),
        mailer,
        context.storage.clone(),
    )
}

/// Only for the command of the operation.
pub fn lost_files(
    pool: PgPool,
    mailer: Arc<dyn WaitingMailer>,
    storage: Arc<dyn Storage>,
) -> LostFilesUseCase {
    LostFilesUseCase {
        files: Arc::new(PostgresLostFileRepository::new(pool)),
        mailer,
        storage,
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
            context.properties.clone(),
        )),
        members: context.members.clone(),
        mailer,
        storage: context.storage.clone(),
    }
}

/// Each one is off unless turned on. The last two erase for good, and `waits` never runs before `originals`:
/// the CPF would leave the package and stay hidden in the agency.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DepartureSwitches {
    pub packages: bool,
    pub originals: bool,
    pub waits: bool,
}

impl DepartureSwitches {
    /// How long the agency keeps the copy of who left. None: no routine erases it, so no page may promise a term.
    pub fn agency_copy_days(self) -> Option<i64> {
        (self.packages && self.originals).then_some(original_term::DAYS_KEPT)
    }

    /// Whether the documents of who has no individual account are erased one day: only then may a text say a date.
    pub fn has_waiting_term(self) -> bool {
        self.agency_copy_days().is_some() && self.waits
    }

    /// Nothing is copied nor arrives until it is on again, so no page may say that it comes by itself.
    pub fn is_delivery_paused(self) -> bool {
        !self.packages
    }
}

struct Deliveries {
    holds: ExpireHoldsUseCase,
    copies: CopyDeparturesUseCase,
    property_copies: CopyPropertiesUseCase,
    arrivals: ArriveUseCase,
    property_arrivals: ArrivePropertiesUseCase,
    mailer: Arc<dyn WaitingMailer>,
    stuck: Mutex<StuckProperties>,
}

/// What delivers the customers to who left.
pub struct PackageRoutines {
    deliveries: Option<Deliveries>,
    originals: Option<EraseOriginalsUseCase>,
    waits: Option<WaitForAccountsUseCase>,
}

/// With `packages` off no customer is copied, arrives or leaves a hold by its term. After a restore, who
/// was erased since the copy would go again.
pub fn package_routines(
    context: &CustomersContext,
    mailer: Arc<dyn WaitingMailer>,
) -> PackageRoutines {
    let switches = context.departures;
    let erases = switches.agency_copy_days().is_some();
    PackageRoutines {
        deliveries: switches.packages.then(|| Deliveries {
            holds: departure_holds(context),
            copies: departure_copies(context),
            property_copies: departure_property_copies(context),
            arrivals: departure_arrivals(context),
            property_arrivals: departure_property_arrivals(context),
            mailer: mailer.clone(),
            stuck: Mutex::default(),
        }),
        originals: erases.then(|| departure_originals(context, mailer.clone())),
        waits: switches
            .has_waiting_term()
            .then(|| departure_waits(context, mailer)),
    }
}

impl PackageRoutines {
    /// One that fails does not stop the others.
    pub async fn handle(&self, now: OffsetDateTime) {
        if let Some(deliveries) = &self.deliveries {
            deliveries.handle(now).await;
        }
        if let Some(originals) = &self.originals
            && let Err(error) = originals.handle(now).await
        {
            tracing::error!(%error, "the copies of the agencies were not erased, will run again");
        }
        if let Some(waits) = &self.waits
            && let Err(error) = waits.handle(now).await
        {
            tracing::error!(%error, "who waits for an account was not told, will run again");
        }
    }
}

impl Deliveries {
    async fn handle(&self, now: OffsetDateTime) {
        if let Err(error) = self.holds.handle(now).await {
            tracing::error!(%error, "holds were not ended, will run again");
        }
        if let Err(error) = self.copies.handle(now).await {
            tracing::error!(%error, "who left was not copied, will run again");
        }
        let (mut stuck, mut is_partial) = (Vec::new(), false);
        match self.property_copies.handle(now).await {
            Ok(not_copied) => stuck.extend(not_copied),
            Err(error) => {
                is_partial = true;
                tracing::error!(%error, "the properties of who left were not copied, will run again");
            }
        }
        if let Err(error) = self.arrivals.handle(now).await {
            tracing::error!(%error, "nobody arrived, will run again");
        }
        match self.property_arrivals.handle(now).await {
            Ok(not_arrived) => stuck.extend(not_arrived),
            Err(error) => {
                is_partial = true;
                tracing::error!(%error, "no property arrived, will run again");
            }
        }
        if let Err(error) = self.tell_of(stuck, is_partial, now).await {
            tracing::error!(%error, "the operation was not told of the properties that wait, will run again");
        }
    }

    async fn tell_of(
        &self,
        stuck: Vec<StuckProperty>,
        is_partial: bool,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let today = clock::business_date(now);
        let known = || self.stuck.lock().unwrap_or_else(PoisonError::into_inner);
        let stuck = known().untold(stuck, is_partial, today);
        if stuck.is_empty() {
            return Ok(());
        }
        self.mailer.alert_of_properties(today, &stuck).await?;
        known().were_told(&stuck);
        Ok(())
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
pub async fn deliver_packages(context: CustomersContext, mailer: Arc<dyn WaitingMailer>) {
    let routines = package_routines(&context, mailer);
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
        properties: property_copies(context),
        storage: context.storage.clone(),
    }
}

fn property_copies(context: &CustomersContext) -> Arc<PostgresPropertyCopyRepository> {
    Arc::new(PostgresPropertyCopyRepository::new(
        context.pool.clone(),
        context.properties.clone(),
    ))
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
    let old_notices = old_notices(&context);
    let kept_values = EraseKeptValuesUseCase::new(Arc::new(PostgresPrivacyRepository::new(
        context.pool.clone(),
        context.encryption,
        context.properties,
    )));
    let cleanup = CleanUpContactDocumentsUseCase::new(
        Arc::new(PostgresContactDocumentRepository::new(context.pool)),
        context.members,
        context.storage,
    );
    loop {
        // Only needs the database, so it never waits for a slow storage.
        if let Err(error) = kept_values.handle().await {
            tracing::error!(%error, "kept values were not erased, will run again");
        }
        if let Err(error) = old_notices.handle(clock::now()).await {
            tracing::error!(%error, "old notices were not erased, will run again");
        }
        if let Err(error) = cleanup.handle().await {
            tracing::error!(%error, "contact documents were not cleaned, will run again");
        }
        if let Err(error) = leftovers.handle(clock::now()).await {
            tracing::error!(%error, "files of departures were not cleaned, will run again");
        }
        sleep(CLEANUP_INTERVAL).await;
    }
}
