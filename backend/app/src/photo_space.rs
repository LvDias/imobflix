use std::sync::Arc;

use async_trait::async_trait;
use auth::{Email, EmailGateway, EmailMessage, RateLimit, RateLimiter};
use properties::{Disk, DiskSpace, SpaceAlert, SpaceWarning};
use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

const GB: u64 = 1_000_000_000;

/// The disk under the containers, which also has the volumes of the files and of the database.
pub struct ServerDisk;

impl Disk for ServerDisk {
    fn space(&self) -> Result<DiskSpace, UseCaseError> {
        let disk = rustix::fs::statvfs("/")
            .map_err(|error| UseCaseError::Internal(format!("disk space: {error}")))?;
        Ok(DiskSpace {
            total_bytes: disk.f_blocks.saturating_mul(disk.f_frsize),
            free_bytes: disk.f_bavail.saturating_mul(disk.f_frsize),
        })
    }
}

pub struct EmailSpaceAlert {
    pub to: Option<Email>,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub rate_limiter: Arc<RateLimiter>,
}

#[async_trait]
impl SpaceAlert for EmailSpaceAlert {
    async fn send(&self, warning: SpaceWarning) -> Result<(), UseCaseError> {
        let Some(to) = &self.to else {
            tracing::error!("the space of the server is ending and there is no alert address");
            return Ok(());
        };
        let (limit, subject, text) = match warning {
            SpaceWarning::Photos {
                used_bytes,
                total_bytes,
            } => (
                "app.photo_space_alerts",
                "Imobflix: o espaço das fotos de imóveis está acabando",
                format!(
                    "As fotos de imóveis ocupam {} GB dos {} GB reservados para elas.\n\n\
                     O envio de fotos para quando elas chegam ao total. Nenhuma foto é apagada.\n\n\
                     Se houver disco, aumente PROPERTY_PHOTOS_TOTAL_GB. Se não, aumente o disco antes.\n",
                    gigabytes(used_bytes.unsigned_abs()),
                    gigabytes(total_bytes.unsigned_abs()),
                ),
            ),
            SpaceWarning::Disk(disk) => (
                "app.disk_space_alerts",
                "Imobflix: o disco do servidor está enchendo",
                format!(
                    "O disco do servidor tem {} GB livres de {} GB.\n\n\
                     Com menos de 20% livres, ninguém envia arquivo. O arquivo de um pedido de \
                     apagar dados ainda entra até sobrarem 10%. Nada é apagado.\n\n\
                     Aumente o disco ou libere espaço nele.\n",
                    gigabytes(disk.free_bytes),
                    gigabytes(disk.total_bytes),
                ),
            ),
        };
        let once_a_day = RateLimit::daily(limit, 1);
        let reserved = self
            .rate_limiter
            .reserve(&[(once_a_day, "server")], clock::now())
            .await;
        let alert = match reserved {
            Err(UseCaseError::DailyLimitReached { .. }) => return Ok(()),
            reserved => reserved?,
        };
        let message = EmailMessage {
            id: Uuid::now_v7(),
            to: to.address().to_string(),
            subject: subject.into(),
            text,
        };
        if let Err(error) = self.email_gateway.send(&message).await {
            self.rate_limiter.release(alert).await?;
            return Err(error);
        }
        Ok(())
    }
}

fn gigabytes(bytes: u64) -> String {
    format!("{},{}", bytes / GB, bytes % GB / (GB / 10))
}
