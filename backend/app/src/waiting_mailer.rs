use std::sync::Arc;

use async_trait::async_trait;
use auth::{EmailGateway, EmailMessage};
use aws_lc_rs::digest::{SHA256, digest};
use customers::{
    LossEmail, LostBy, RequestEmail, StuckBy, StuckProperty, WaitingEmail, WaitingMailer,
};
use shared_kernel::{UseCaseError, clock};
use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

pub struct EmailWaitingMailer {
    pub pool: PgPool,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub web_url: String,
    pub alert_email: Option<String>,
}

const NEVER_ASKS: &str = "\nO Imobflix nunca pede sua senha ou código por e-mail.\n";
/// With the kind: without it, who has another account goes to Início.
const NEW_ACCOUNT: &str = "/criar-conta?tipo=individual";

const MOST_PROPERTIES: usize = 20;

/// The provider sends an id only once, and for a day refuses it with another text: the text is part of it.
/// So is the address: who changed it while the e-mail waited has not received it.
pub fn id_of(message: &str) -> Uuid {
    let hash = digest(&SHA256, message.as_bytes());
    let mut id = [0; 16];
    id.copy_from_slice(&hash.as_ref()[..16]);
    Uuid::from_bytes(id)
}

fn written(day: Date) -> String {
    let month = u8::from(day.month());
    format!("{:02}/{month:02}/{}", day.day(), day.year())
}

fn who_waits(customers: i64) -> String {
    match customers {
        1 => "1 cliente que você trouxe espera".into(),
        many => format!("{many} clientes que você trouxe esperam"),
    }
}

/// A paragraph of its own. Never how many nor which.
fn properties_too(has_properties: bool) -> &'static str {
    match has_properties {
        true => "Os seus imóveis também esperam e chegam depois dos clientes.\n\n",
        false => "",
    }
}

impl EmailWaitingMailer {
    async fn address_of(&self, user_id: Uuid) -> Result<String, UseCaseError> {
        sqlx::query_scalar("SELECT email FROM auth.users WHERE id = $1 AND deleted_at IS NULL")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(UseCaseError::NotFound("user"))
    }
}

#[async_trait]
impl WaitingMailer for EmailWaitingMailer {
    async fn tell_who_left(
        &self,
        id: Uuid,
        user_id: Uuid,
        customers: i64,
        has_properties: bool,
        last_day: Option<Date>,
    ) -> Result<(), UseCaseError> {
        let to = self.address_of(user_id).await?;
        let account = match last_day {
            Some(day) => format!(
                "Para receber tudo, crie a sua conta individual até o fim do dia {}. Depois, os documentos e \
                 arquivos dos clientes podem ser apagados, e não dá para desfazer. A conta é grátis",
                written(day)
            ),
            None => "Para receber, crie a sua conta individual. É grátis".into(),
        };
        let text = format!(
            "Você saiu de uma imobiliária, e {} por você no Imobflix.\n\n\
             {}{account}:\n{}{NEW_ACCOUNT}\n{NEVER_ASKS}",
            who_waits(customers),
            properties_too(has_properties),
            self.web_url
        );
        let message = EmailMessage {
            id: id_of(&format!("{id} {to} {text}")),
            takes_replies: true,
            to,
            subject: "Sua saída da imobiliária: falta um passo".into(),
            text,
        };
        self.email_gateway.send(&message).await
    }

    async fn tell_of_request(&self, email: &RequestEmail) -> Result<(), UseCaseError> {
        let agency = email.agency_name.as_deref().unwrap_or("uma imobiliária");
        // A closed deal or a rental may still keep the data after that day.
        let (subject, answer) = match email.answer_until {
            Some(day) => (
                format!(
                    "Responda até {:02}/{:02}: pedido de um cliente",
                    day.day(),
                    u8::from(day.month())
                ),
                format!(
                    "Responda até o fim do dia {}. Sem resposta até lá, os dados do pedido são apagados \
                     quando nada mais obrigar a guardá-los, e não dá para desfazer.\n\nResponda em",
                    written(day)
                ),
            ),
            None => (
                "Pedido de um cliente que você trouxe".into(),
                "Veja em".into(),
            ),
        };
        let again = if email.contested_before {
            "\nA contestação que você fez antes de sair não vale para a sua cópia. Responda de novo.\n"
        } else {
            ""
        };
        let to = self.address_of(email.user_id).await?;
        let message = EmailMessage {
            id: id_of(&format!("{} {to}", email.id)),
            takes_replies: true,
            to,
            subject,
            text: format!(
                "Na sua saída de {agency}, há um pedido de um cliente. {answer}:\n\
                 {}/configuracoes/seguranca/saidas/{}\n\n\
                 Responder a este e-mail não vale como resposta ao pedido. Responda só pelo link.\n{again}{NEVER_ASKS}",
                self.web_url, email.departure_id
            ),
        };
        self.email_gateway.send(&message).await
    }

    async fn send(&self, email: &WaitingEmail) -> Result<(), UseCaseError> {
        let day = written(email.last_day);
        let waiting = who_waits(email.customers as i64);
        let to = self.address_of(email.user_id).await?;
        let text = format!(
            "Você saiu de uma imobiliária, e {waiting} por você no Imobflix.\n\n\
                 CPF ou CNPJ, RG, endereço, data de nascimento, estado civil, profissão e arquivos \
                 ficam guardados até o fim do dia {day}. Depois são apagados, e não dá para desfazer. \
                 Nome, contato, negócios e histórico continuam guardados.\n\n\
                 {}Para receber tudo, crie a sua conta individual até essa data. É grátis:\n{}{NEW_ACCOUNT}\n{NEVER_ASKS}",
            properties_too(email.has_properties),
            self.web_url
        );
        let message = EmailMessage {
            id: id_of(&format!("{} {to} {text}", email.id)),
            takes_replies: true,
            to,
            subject: format!("Sua saída: receba tudo até {day}"),
            text,
        };
        self.email_gateway.send(&message).await
    }

    async fn alert(&self, people: i64) -> Result<(), UseCaseError> {
        let to = self.alert_email.clone().ok_or_else(|| {
            UseCaseError::ExternalService("there is no address for alerts".into())
        })?;
        let message = EmailMessage {
            id: Uuid::now_v7(),
            takes_replies: false,
            to,
            subject: "Não enviado: aviso de clientes à espera".into(),
            text: format!(
                "O aviso de que há clientes esperando não saiu hoje. Pessoas sem aviso: {people}.\n\n\
                 Os documentos desses clientes têm prazo e são apagados mesmo sem o aviso, no máximo \
                 30 dias depois do fim. Procure \"was not reached\" nos registros da API para ver \
                 quem é e o motivo.\n"
            ),
        };
        self.email_gateway.send(&message).await
    }

    async fn alert_of_requests(&self, day: Date) -> Result<(), UseCaseError> {
        let to = self.alert_email.clone().ok_or_else(|| {
            UseCaseError::ExternalService("there is no address for alerts".into())
        })?;
        // The provider sends an id only once, and another alert may also have one id for each day.
        let mut id = *b"departed-ask\0\0\0\0";
        id[12..].copy_from_slice(&day.to_julian_day().to_be_bytes());
        let message = EmailMessage {
            id: Uuid::from_bytes(id),
            takes_replies: false,
            to,
            subject: "Não enviado: aviso de pedido de cliente".into(),
            text: "Há pedidos de clientes para corrigir ou apagar dados, e o corretor que saiu da \
                   imobiliária está sem aviso há 3 dias ou mais.\n\n\
                   Um pedido para apagar vale mesmo sem o aviso, depois do 15º dia. Procure \
                   \"was not told of a request\" nos registros da API para ver qual é e o motivo.\n"
                .into(),
        };
        self.email_gateway.send(&message).await
    }

    async fn alert_of_originals(&self, day: Date) -> Result<(), UseCaseError> {
        let to = self.alert_email.clone().ok_or_else(|| {
            UseCaseError::ExternalService("there is no address for alerts".into())
        })?;
        let mut id = *b"departed-cpy\0\0\0\0";
        id[12..].copy_from_slice(&day.to_julian_day().to_be_bytes());
        let message = EmailMessage {
            id: Uuid::from_bytes(id),
            takes_replies: false,
            to,
            subject: "Não apagado: dados de quem saiu".into(),
            text: "O prazo acabou, mas dados de um cliente ou de um imóvel que saiu com o corretor não foram \
                   apagados da imobiliária. Falta um arquivo da cópia, um arquivo não pôde ser lido ou houve um erro.\n\n\
                   O que falhou continua na imobiliária. O sistema tenta de novo sozinho, mas não deixe para depois: \
                   se o problema se repetir, os dados de outros clientes também podem não ser apagados no prazo.\n\n\
                   Procure \"the copy of the agency was kept\" nos registros da API para ver qual é e o motivo. \
                   Se falta um arquivo, siga \"A file that nobody can read\" ou, para um imóvel, \
                   \"A file of a property\", no guia restore-after-changes.md. Se foi um erro, mande o registro a \
                   quem cuida do sistema.\n"
                .into(),
        };
        self.email_gateway.send(&message).await
    }

    async fn alert_of_properties(
        &self,
        day: Date,
        stuck: &[StuckProperty],
    ) -> Result<(), UseCaseError> {
        let to = self.alert_email.clone().ok_or_else(|| {
            UseCaseError::ExternalService("there is no address for alerts".into())
        })?;
        let shown = &stuck[..stuck.len().min(MOST_PROPERTIES)];
        let list = |by| {
            let of = shown.iter().filter(|one| one.by == by);
            let lines = of.map(|one| {
                format!(
                    "Saída: {}\nImóvel: {}\n\n",
                    one.departure_id, one.property_id
                )
            });
            lines.collect::<String>()
        };
        let (by_file, by_system) = (list(StuckBy::File), list(StuckBy::System));
        let mut text = String::new();
        if !by_file.is_empty() {
            text += &format!(
                "Imóvel que saiu da imobiliária com o corretor espera, porque algum arquivo dele falta, mudou ou \
                 não pôde ser lido:\n\n{by_file}\
                 Veja qual arquivo é e o que fazer no guia restore-after-changes.md, em \"A file of a property\".\n\n"
            );
        }
        if !by_system.is_empty() {
            text += &format!(
                "Imóvel que saiu da imobiliária com o corretor está parado por um erro do sistema, que se \
                 repete:\n\n{by_system}\
                 Procure \"a property of who left\" nos registros da API para ver o motivo.\n\n"
            );
        }
        match stuck.len() - shown.len() {
            0 => {}
            1 => text += "E mais 1 imóvel.\n\n",
            more => text += &format!("E mais {more} imóveis.\n\n"),
        }
        text += "Nada foi apagado na imobiliária, e o corretor não recebe o que falta enquanto isso não for resolvido.\n";
        let subject = if shown.iter().any(|one| one.by == StuckBy::File) {
            "Falta arquivo de imóvel que saiu"
        } else {
            "Erro do sistema: imóvel que saiu parou"
        };
        let message = EmailMessage {
            id: id_of(&format!("departed-prp {day} {subject} {text}")),
            takes_replies: false,
            to,
            subject: subject.into(),
            text,
        };
        self.email_gateway.send(&message).await
    }

    async fn alert_of_loss(&self, email: &LossEmail) -> Result<(), UseCaseError> {
        let to = self.alert_email.clone().ok_or_else(|| {
            UseCaseError::ExternalService("there is no address for alerts".into())
        })?;
        let from = clock::business_time(email.holds_from);
        let day = written(from.date());
        let (hour, minute) = (from.hour(), from.minute());
        let ids: Vec<String> = email.loss_ids.iter().map(Uuid::to_string).collect();
        let (what, label, id) = match email.of {
            LostBy::Customer(id) => ("um cliente que saiu", "Cliente", id),
            LostBy::Property(id) => ("um imóvel que saiu", "Imóvel", id),
        };
        let message = EmailMessage {
            id: email.loss_ids.first().copied().unwrap_or_else(Uuid::now_v7),
            takes_replies: false,
            to,
            subject: "Decisão: seguir sem arquivo de quem saiu".into(),
            text: format!(
                "Alguém da operação decidiu seguir sem arquivos de {what} com o corretor.\n\n\
                 Saída: {}\n{label}: {id}\nDecisões: {}\n\n\
                 Vale a partir de {day}, {hour:02}:{minute:02}, no horário de São Paulo. Depois disso a cópia da \
                 imobiliária pode ser apagada, e não dá para desfazer. Se não foi você, desfaça antes como diz o \
                 guia restore-after-changes.md, no fim.\n",
                email.departure_id,
                ids.join(", ")
            ),
        };
        self.email_gateway.send(&message).await
    }
}
