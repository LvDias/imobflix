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
        let (subject, text) = match (has_login, self.flow) {
            (true, CodeFlow::SignUp) => (
                "Você já tem cadastro no Imobflix",
                "Alguém tentou fazer um cadastro no Imobflix com este e-mail, que já tem cadastro.\n\n\
                 Se foi você, entre com sua senha ou use \"Esqueci minha senha\" na tela de entrada.\n\n\
                 Se não foi você, ignore esta mensagem. Nada mudou no seu cadastro."
                    .to_string(),
            ),
            (true, CodeFlow::ContactChange) => (
                "Você já tem cadastro no Imobflix",
                "Alguém pediu para usar este e-mail em outro cadastro do Imobflix, mas ele já tem cadastro.\n\n\
                 Nada mudou no seu cadastro. Se não foi você, ignore esta mensagem."
                    .to_string(),
            ),
            (false, CodeFlow::ContactChange) => (
                "Seu código do Imobflix",
                format!(
                    "Seu código para confirmar o novo e-mail no Imobflix é {code}.\n\n\
                     Ele vale por 10 minutos. Não passe este código para ninguém.\n\n\
                     Se você não pediu esta troca, ignore esta mensagem."
                ),
            ),
            (false, CodeFlow::SignUp) => (
                "Seu código do Imobflix",
                format!(
                    "Seu código para confirmar o e-mail no Imobflix é {code}.\n\n\
                     Ele vale por 10 minutos. Não passe este código para ninguém.\n\n\
                     Se você não fez este cadastro, ignore esta mensagem."
                ),
            ),
        };
        self.email_gateway
            .send(&EmailMessage {
                id: Uuid::now_v7(),
                to: email.address().to_string(),
                subject: subject.to_string(),
                text,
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
            to: to.address().to_string(),
            subject: "Teto diário de códigos por WhatsApp atingido".to_string(),
            text: format!(
                "O envio de códigos por WhatsApp chegou ao teto de R$ {},{:02} de hoje e está parado até a meia-noite.",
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
