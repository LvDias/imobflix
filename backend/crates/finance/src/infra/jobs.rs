use std::sync::Arc;
use std::time::Duration;

use shared_kernel::{UseCaseError, clock};
use tokio::time::sleep;

use crate::application::ports::ChargeMailer;
use crate::application::usecases::charge::enter::{EnterChargesRequest, EnterChargesUseCase};
use crate::application::usecases::charge::send_notices::{
    SendChargeNoticesRequest, SendChargeNoticesUseCase,
};
use crate::application::usecases::statement_import::clean_up::CleanUpStatementImportsUseCase;
use crate::context::FinanceContext;
use crate::infra::database::PostgresStatementImportRepository;

const INTERVAL: Duration = Duration::from_secs(300);

pub fn charge_notices(
    context: &FinanceContext,
    mailer: Arc<dyn ChargeMailer>,
) -> SendChargeNoticesUseCase {
    SendChargeNoticesUseCase::new(context.charge_desk(), mailer)
}

pub async fn send_charge_notices(context: FinanceContext, mailer: Arc<dyn ChargeMailer>) {
    let notices = charge_notices(&context, mailer);
    loop {
        if let Err(error) = run_once(&notices).await {
            tracing::error!(%error, "charge notices were not read, will retry");
        }
        sleep(INTERVAL).await;
    }
}

async fn run_once(notices: &SendChargeNoticesUseCase) -> Result<(), UseCaseError> {
    if let Err(error) = notices.clean_up(clock::now()).await {
        tracing::error!(%error, "old charge e-mails were not cleared, will retry");
    }
    for workspace_id in notices.workspaces().await? {
        let request = SendChargeNoticesRequest {
            workspace_id,
            now: clock::now(),
        };
        if let Err(error) = notices.handle(request).await {
            tracing::error!(%workspace_id, %error, "charge notices stopped, will retry");
        }
    }
    Ok(())
}

pub fn charge_entering(context: &FinanceContext) -> EnterChargesUseCase {
    EnterChargesUseCase::new(context.charge_desk())
}

pub async fn enter_charges(context: FinanceContext) {
    let entering = charge_entering(&context);
    loop {
        if let Err(error) = enter_once(&entering).await {
            tracing::error!(%error, "charges to enter were not read, will retry");
        }
        sleep(INTERVAL).await;
    }
}

async fn enter_once(entering: &EnterChargesUseCase) -> Result<(), UseCaseError> {
    let today = clock::business_date(clock::now());
    for workspace_id in entering.workspaces(today).await? {
        let request = EnterChargesRequest {
            workspace_id,
            today,
        };
        if let Err(error) = entering.handle(request).await {
            tracing::error!(%workspace_id, %error, "charges stopped entering, will retry");
        }
    }
    Ok(())
}

pub async fn clean_up(context: FinanceContext) {
    let cleanup = CleanUpStatementImportsUseCase::new(Arc::new(
        PostgresStatementImportRepository::new(context.pool),
    ));
    loop {
        if let Err(error) = cleanup.handle(clock::now()).await {
            tracing::error!(%error, "expired statement previews were not deleted, will retry");
        }
        sleep(INTERVAL).await;
    }
}
