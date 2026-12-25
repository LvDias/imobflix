use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::application::gateways::{
    EmailGateway, EmailMessage, WHATSAPP_OUTCOME_UNKNOWN, WhatsAppGateway,
};
use crate::application::limits::AuthLimits;
use crate::application::phone_code_budget::PhoneCodeBudget;
use crate::application::ports::{HashPurpose, Secrets};
use crate::application::rate_limiter::{RateLimiter, Reservation};
use crate::application::repositories::traits::{SignUpRepository, UserRepository};
use crate::application::usecases::questions_to;
use crate::enterprise::entities::{CodeState, ResendBlock, VerificationCode};
use crate::enterprise::value_objects::{ContactAddress, ContactChannel, Email, Phone, RateLimit};

const CODE_LIFETIME: Duration = Duration::minutes(10);
const SPENDING_ALERTS: RateLimit = RateLimit::daily("phone_code_spending_alerts", 1);
const EVERY_PHONE: &str = "all";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CodeFlow {
    SignUp,
    ContactChange,
}

#[derive(Clone)]
pub struct CodeDelivery {
    pub flow: CodeFlow,
    pub sign_up_repository: Arc<dyn SignUpRepository>,
    pub user_repository: Arc<dyn UserRepository>,
    pub secrets: Arc<dyn Secrets>,
    pub rate_limiter: Arc<RateLimiter>,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub whatsapp_gateway: Arc<dyn WhatsAppGateway>,
    pub limits: AuthLimits,
    pub budget: PhoneCodeBudget,
    pub web_url: String,
    pub support_email: Option<Email>,
}

pub struct IssuedCode {
    pub code: VerificationCode,
    plain: String,
}

pub struct CheckedCode {
    pub code: VerificationCode,
    pub refusal: UseCaseError,
}

#[cfg(test)]
impl IssuedCode {
    pub fn into_parts(self) -> (VerificationCode, String) {
        (self.code, self.plain)
    }
}

impl CodeDelivery {
    pub fn max_attempts(&self) -> i32 {
        self.limits.wrong_attempts_per_code.into()
    }

    pub async fn admit<const ADDRESSES: usize>(
        &self,
        ip_limits: &[RateLimit],
        ip: &str,
        addresses: [&ContactAddress; ADDRESSES],
        now: OffsetDateTime,
    ) -> Result<[Reservation; ADDRESSES], UseCaseError> {
        let ip_limits: Vec<_> = ip_limits.iter().map(|limit| (*limit, ip)).collect();
        let by_ip = self.rate_limiter.reserve(&ip_limits, now).await?;
        let mut admitted = Vec::with_capacity(ADDRESSES);
        for address in addresses {
            let limits = [
                self.limits.code_interval_per_address,
                self.limits.codes_per_address,
            ]
            .map(|limit| (limit, address.unique_value()));
            match self.rate_limiter.reserve(&limits, now).await {
                Ok(reservation) => admitted.push(reservation),
                Err(refusal) => {
                    for reservation in admitted.into_iter().chain([by_ip]) {
                        self.rate_limiter.release(reservation).await?;
                    }
                    return Err(refusal);
                }
            }
        }
        admitted
            .try_into()
            .map_err(|_| UseCaseError::Internal("a reservation is missing".into()))
    }

    pub async fn release_on_error<T, const ADDRESSES: usize>(
        &self,
        reservations: [Reservation; ADDRESSES],
        result: Result<T, UseCaseError>,
    ) -> Result<(T, [Reservation; ADDRESSES]), UseCaseError> {
        let error = match result {
            Ok(value) => return Ok((value, reservations)),
            Err(error) => error,
        };
        for reservation in reservations {
            if self.rate_limiter.release(reservation).await.is_err() {
                tracing::error!("a code reservation was not released");
            }
        }
        Err(error)
    }

    pub fn issue(
        &self,
        user_id: Uuid,
        address: &ContactAddress,
    ) -> Result<IssuedCode, UseCaseError> {
        let id = Uuid::now_v7();
        let plain = self.secrets.generate_code()?;
        let hash = self
            .secrets
            .hash(self.purpose(address), &bound_value(id, address, &plain));
        Ok(IssuedCode {
            code: VerificationCode::new(id, user_id, address.channel(), hash),
            plain,
        })
    }

    pub fn matches(&self, code: &VerificationCode, address: &ContactAddress, typed: &str) -> bool {
        self.secrets.verify(
            self.purpose(address),
            &bound_value(code.id(), address, typed),
            code.code_hash(),
        )
    }

    pub async fn check(
        &self,
        user_id: Uuid,
        address: &ContactAddress,
        typed: &str,
        now: OffsetDateTime,
    ) -> Result<CheckedCode, UseCaseError> {
        let max_attempts = self.max_attempts();
        let code = self
            .sign_up_repository
            .find_code(user_id, address.channel())
            .await?
            .ok_or(UseCaseError::CodeExpired)?;
        match code.state(now, max_attempts) {
            CodeState::Usable => {}
            CodeState::NotSent | CodeState::Expired => return Err(UseCaseError::CodeExpired),
            CodeState::Blocked => return Err(UseCaseError::CodeBlocked),
            CodeState::Consumed => return Err(UseCaseError::CodeInvalid),
        }
        let attempts = self
            .sign_up_repository
            .count_attempt(code.id(), max_attempts)
            .await?
            .ok_or(UseCaseError::CodeBlocked)?;
        let refusal = if attempts >= max_attempts {
            UseCaseError::CodeBlocked
        } else {
            UseCaseError::CodeInvalid
        };
        if self.matches(&code, address, typed) {
            Ok(CheckedCode { code, refusal })
        } else {
            Err(refusal)
        }
    }

    pub async fn send(
        &self,
        issued: IssuedCode,
        address: &ContactAddress,
        reservation: Reservation,
        reserved_at: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let sent = match address {
            ContactAddress::Email(email) => self.send_email(email, &issued.plain).await,
            ContactAddress::Phone(phone) => self.send_phone(phone, &issued.plain).await,
        };
        let code = &issued.code;
        let Err(failure) = sent else {
            return self
                .sign_up_repository
                .mark_sent(
                    code.id(),
                    clock::now() + CODE_LIFETIME,
                    self.limits
                        .code_interval_per_address
                        .expires_at(reserved_at),
                )
                .await;
        };
        self.rate_limiter.release(reservation).await?;
        self.remember_refusal(code.user_id(), code.channel(), &failure)
            .await?;
        Err(failure)
    }

    pub async fn remember_refusal(
        &self,
        user_id: Uuid,
        channel: ContactChannel,
        refusal: &UseCaseError,
    ) -> Result<(), UseCaseError> {
        let Some(seconds) = refusal.retry_after_seconds() else {
            return Ok(());
        };
        self.sign_up_repository
            .delay_resend(
                user_id,
                channel,
                clock::now() + Duration::seconds(seconds),
                ResendBlock::from_refusal(refusal),
            )
            .await
    }

    fn purpose(&self, address: &ContactAddress) -> HashPurpose<'static> {
        HashPurpose::Code(match (self.flow, address) {
            (CodeFlow::SignUp, ContactAddress::Email(_)) => "sign_up_email",
            (CodeFlow::SignUp, ContactAddress::Phone(_)) => "sign_up_phone",
            (CodeFlow::ContactChange, ContactAddress::Email(_)) => "contact_change_email",
            (CodeFlow::ContactChange, ContactAddress::Phone(_)) => "contact_change_phone",
        })
    }

    async fn send_email(&self, email: &Email, code: &str) -> Result<(), UseCaseError> {
        let has_login = self
            .user_repository
            .find_by_verified_email(email)
            .await?
            .is_some();
        let web_url = &self.web_url;
        let (subject, text) = match (has_login, self.flow) {
            (true, CodeFlow::SignUp) => (
                "Você já tem cadastro no Imobflix",
                format!(
                    "Este e-mail já tem cadastro no Imobflix, por isso não enviamos um código.\n\n\
                     Se foi você que tentou se cadastrar, entre em:\n{web_url}/entrar\n\n\
                     Se não lembra da senha, crie outra em:\n{web_url}/recuperar-senha\n\n\
                     Se não foi você, ignore este e-mail. Nada mudou no seu cadastro. \
                     O Imobflix nunca pede sua senha ou código por e-mail.\n"
                ),
            ),
            (true, CodeFlow::ContactChange) => (
                "Este e-mail já está em uso no Imobflix",
                format!(
                    "Alguém pediu para usar este e-mail em outro cadastro do Imobflix. \
                     Não foi possível, porque ele já tem cadastro, e por isso não enviamos um código.\n\n\
                     Se foi você, escolha outro e-mail ou entre com este em:\n{web_url}/entrar\n\n\
                     Se não foi você, ignore este e-mail. Nada mudou no seu cadastro. \
                     O Imobflix nunca pede sua senha ou código por e-mail.\n"
                ),
            ),
            (false, CodeFlow::ContactChange) => (
                "Código para confirmar seu novo e-mail no Imobflix",
                format!(
                    "Seu código é {code}.\n\n\
                     Digite na página Segurança, onde você pediu a troca. Ele vale por 10 minutos. \
                     Depois disso, você passa a entrar com este e-mail.\n\n\
                     Não passe este código para ninguém. Ninguém do Imobflix vai pedir o código a você.\n\n\
                     Se não foi você, ignore este e-mail. Sem o código, nada muda.\n"
                ),
            ),
            (false, CodeFlow::SignUp) => (
                "Código para confirmar seu e-mail no Imobflix",
                format!(
                    "Seu código é {code}.\n\n\
                     Digite na tela do cadastro. Ele vale por 10 minutos. \
                     Se você pediu mais de um, use o mais recente.\n\n\
                     Não passe este código para ninguém. Ninguém do Imobflix vai pedir o código a você.\n\n\
                     Se não foi você que fez o cadastro, ignore este e-mail. Sem o código, nada acontece.\n"
                ),
            ),
        };
        self.email_gateway
            .send(&EmailMessage {
                id: Uuid::now_v7(),
                takes_replies: false,
                to: email.address().to_string(),
                subject: subject.to_string(),
                text: text + &questions_to(self.support_email.as_ref()),
            })
            .await
    }

    async fn send_phone(&self, phone: &Phone, code: &str) -> Result<(), UseCaseError> {
        let now = clock::now();
        let spending = match self
            .rate_limiter
            .reserve(&[(self.budget.daily_sends(), EVERY_PHONE)], now)
            .await
        {
            Ok(spending) => spending,
            Err(UseCaseError::DailyLimitReached { retry_after }) => {
                self.alert_ceiling_reached(now).await;
                return Err(UseCaseError::SendingUnavailable { retry_after });
            }
            Err(error) => return Err(error),
        };
        match self.whatsapp_gateway.send_code(phone, code).await {
            Err(UseCaseError::ExternalService(detail)) if detail == WHATSAPP_OUTCOME_UNKNOWN => {
                tracing::warn!(error = %detail, "a phone code may have been sent");
                Ok(())
            }
            Err(failure) => {
                self.rate_limiter.release(spending).await?;
                Err(failure)
            }
            Ok(()) => Ok(()),
        }
    }

    async fn alert_ceiling_reached(&self, now: OffsetDateTime) {
        let Some(to) = &self.budget.alert_email else {
            tracing::error!("phone code spending ceiling reached and there is no alert address");
            return;
        };
        let Ok(alert) = self
            .rate_limiter
            .reserve(&[(SPENDING_ALERTS, EVERY_PHONE)], now)
            .await
        else {
            return;
        };
        let cents = self.budget.daily_ceiling_cents;
        let message = EmailMessage {
            id: Uuid::now_v7(),
            takes_replies: false,
            to: to.address().to_string(),
            subject: "Códigos por WhatsApp parados até 0h".to_string(),
            text: format!(
                "O envio de códigos por WhatsApp chegou ao teto de R$ {},{:02} de hoje e está parado até a meia-noite. \
                 Até lá, ninguém novo termina o cadastro nem troca de celular.\n\n\
                 Se o movimento for normal, aumente o teto. \
                 Se não for, veja nos registros se alguém está abusando do cadastro.\n",
                cents / 100,
                cents % 100
            ),
        };
        if self.email_gateway.send(&message).await.is_err() {
            tracing::error!("phone code spending alert was not sent");
            if self.rate_limiter.release(alert).await.is_err() {
                tracing::error!("phone code spending alert was not released");
            }
        }
    }
}

fn bound_value(code_id: Uuid, address: &ContactAddress, code: &str) -> String {
    format!("{code_id}:{}:{code}", address.unique_value())
}
