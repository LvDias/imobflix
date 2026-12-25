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
            tracing::error!("the space of the files is ending and there is no alert address");
            return Ok(());
        };
        let once_a_day = RateLimit::daily("app.photo_space_alerts", 1);
        let reserved = self
            .rate_limiter
            .reserve(&[(once_a_day, "server")], clock::now())
            .await;
        let alert = match reserved {
            Err(UseCaseError::DailyLimitReached { .. }) => return Ok(()),
            reserved => reserved?,
        };
        let disk = warning.disk;
        let message = EmailMessage {
            id: Uuid::now_v7(),
            to: to.address().to_string(),
            subject: "Imobflix: o espaço dos arquivos está acabando".into(),
            text: format!(
                "As fotos de imóveis ocupam {} GB dos {} GB reservados para elas, \
                 e o disco do servidor tem {} GB livres de {} GB.\n\n\
                 O envio de fotos para quando elas chegam ao total reservado. Com menos de 20% do \
                 disco livres, para o envio de qualquer arquivo. Nada é apagado.\n\n\
                 Se houver disco, aumente PROPERTY_PHOTOS_TOTAL_GB. Se não, aumente o disco antes.\n",
                gigabytes(warning.used_bytes.unsigned_abs()),
                gigabytes(warning.total_bytes.unsigned_abs()),
                gigabytes(disk.free_bytes),
                gigabytes(disk.total_bytes)
            ),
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
