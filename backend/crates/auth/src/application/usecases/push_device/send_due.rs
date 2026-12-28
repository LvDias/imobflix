use std::sync::Arc;

use futures_util::{StreamExt, stream};
use shared_kernel::{Channel, UseCaseError, clock};
use time::{Duration, OffsetDateTime};

use super::context;
use crate::application::gateways::{PushGateway, PushOutcome, PushSubscription};
use crate::application::ports::{AppointmentHours, Secrets};
use crate::application::repositories::traits::{PushDevice, PushDeviceRepository};

const AHEAD: Duration = Duration::minutes(10);
/// So that a push service that is slow to answer does not hold everybody.
const AT_ONCE: usize = 8;

pub struct SendDuePushNoticesUseCase {
    pub devices: Arc<dyn PushDeviceRepository>,
    pub appointments: Arc<dyn AppointmentHours>,
    pub gateway: Arc<dyn PushGateway>,
    pub secrets: Arc<dyn Secrets>,
}

impl SendDuePushNoticesUseCase {
    pub async fn handle(&self) -> Result<(), UseCaseError> {
        self.devices.delete_of_ended_sessions(clock::now()).await?;
        let devices = self.devices.list_live(clock::now()).await?;
        stream::iter(devices)
            .for_each_concurrent(AT_ONCE, |device| async move {
                if let Err(error) = self.tell(&device).await {
                    tracing::error!(session_id = %device.session_id, %error, "a device was not told, will retry");
                }
            })
            .await;
        Ok(())
    }

    async fn tell(&self, device: &PushDevice) -> Result<(), UseCaseError> {
        let actor = device.member.actor(Channel::Web);
        let now = clock::now();
        for hour in self.appointments.between(&actor, now, now + AHEAD).await? {
            self.tell_hour(device, hour).await?;
        }
        Ok(())
    }

    async fn tell_hour(
        &self,
        device: &PushDevice,
        hour: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let id = device.session_id;
        let content = self.secrets.decrypt(&context(id), &device.subscription)?;
        let subscription: PushSubscription = serde_json::from_str(&content)
            .map_err(|_| UseCaseError::Internal("push subscription was not read".into()))?;
        let now = clock::now();
        if hour <= now || !self.devices.claim(device, hour, now).await? {
            return Ok(());
        }
        // It shows on a locked screen: never who, what or where.
        let at = clock::business_time(hour);
        let text = format!(
            "Você tem um compromisso às {:02}:{:02}",
            at.hour(),
            at.minute()
        );
        match self.gateway.send(&subscription, &text, hour - now).await {
            PushOutcome::Sent | PushOutcome::Refused => Ok(()),
            PushOutcome::Later => self.devices.release(id, hour).await,
            PushOutcome::Gone => self.devices.delete(id).await,
        }
    }
}
