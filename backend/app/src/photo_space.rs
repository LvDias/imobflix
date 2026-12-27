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

/// Tells who runs the server, at most once a day about each thing.
pub struct OperatorAlert {
    pub to: Option<Email>,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub rate_limiter: Arc<RateLimiter>,
}

#[async_trait]
impl SpaceAlert for OperatorAlert {
    async fn send(&self, warning: SpaceWarning) -> Result<(), UseCaseError> {
        let (limit, subject, text) = match warning {
            SpaceWarning::Photos {
                used_bytes,
                total_bytes,
            } => (
                "app.photo_space_alerts",
                "Espaço das fotos e imagens acabando",
                format!(
                    "As fotos de imóveis e as imagens de empreendimentos e plantas ocupam {} GB dos {} GB \
                     reservados para elas.\n\n\
                     O envio delas para quando chegam ao total. Nenhuma é apagada.\n\n\
                     Se houver disco, aumente PROPERTY_PHOTOS_TOTAL_GB. Se não, aumente o disco antes.\n",
                    gigabytes(used_bytes.unsigned_abs()),
                    gigabytes(total_bytes.unsigned_abs()),
                ),
            ),
            SpaceWarning::Disk(disk) => (
                "app.disk_space_alerts",
                "Disco do servidor enchendo",
                format!(
                    "O disco do servidor tem {} GB livres de {} GB.\n\n\
                     Com menos de 20% livres, ninguém envia arquivo. O arquivo de um pedido de \
                     apagar dados ainda entra até sobrarem 10%. Nada é apagado.\n\n\
                     Aumente o disco ou libere espaço nele, como diz \"The disk is filling up\", no guia gateways.md. \
                     O servidor é dividido com outros projetos: não use comandos que limpam tudo.\n",
                    gigabytes(disk.free_bytes),
                    gigabytes(disk.total_bytes),
                ),
            ),
        };
        self.send_once_a_day(limit, subject, text).await
    }
}

impl OperatorAlert {
    /// Never which file or whose.
    pub async fn files_not_erased(&self) -> Result<(), UseCaseError> {
        let subject = "Não apagados: arquivos que deviam sair";
        let text = "A limpeza não conseguiu apagar arquivos que já saíram do sistema, ou nem conseguiu ver o que há \
             na pasta. Ela tentou duas vezes, em horas diferentes.\n\n\
             Enquanto isso, o sistema diz que esses dados foram apagados, mas o arquivo continua no servidor.\n\n\
             Procure \"the cleanup could not erase a file\" nos registros da API para ver o motivo, e veja o que \
             fazer no guia gateways.md. A limpeza tenta de novo sozinha.\n";
        self.send_once_a_day("app.cleanup_alerts", subject, text.into())
            .await
    }

    /// Only the name: what a routine was doing may be about a customer.
    pub async fn routine_stopped(&self, name: &str) -> Result<(), UseCaseError> {
        let subject = "Uma rotina do sistema parou";
        let text = format!(
            "A rotina \"{name}\" parou por um defeito do sistema. Ela recomeça sozinha, e espera mais \
             a cada vez que para, até uma hora.\n\n\
             Se o defeito se repetir, o que essa rotina faz fica parado até o conserto.\n\n\
             Procure \"a routine stopped\" nos registros da API para ver se ela continua parando, ou se outra parou \
             hoje, e veja o que fazer no guia gateways.md. Só um aviso destes sai por dia.\n"
        );
        self.send_once_a_day("app.routine_alerts", subject, text)
            .await
    }

    pub async fn catalogue_stays_off(&self) -> Result<(), UseCaseError> {
        let subject = "O catálogo entre corretores ficou desligado";
        let text = "A API começou, mas não conseguiu encerrar antes os endereços que deixaram de valer enquanto ela \
             estava parada. Por segurança, o catálogo entre corretores fica desligado até a API começar de novo. O \
             resto do sistema funciona.\n\n\
             Procure \"requests not ended\" nos registros da API para ver o motivo e, depois do conserto, faça o \
             Deploy da API outra vez.\n";
        self.send_once_a_day("app.catalogue_alerts", subject, text.into())
            .await
    }

    pub async fn send_once_a_day(
        &self,
        limit: &'static str,
        subject: &str,
        text: String,
    ) -> Result<(), UseCaseError> {
        let Some(to) = &self.to else {
            tracing::error!(alert = limit, "there is no address to send this alert to");
            return Ok(());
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
            takes_replies: false,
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
