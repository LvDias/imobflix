use shared_kernel::UseCaseError;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enterprise::value_objects::ContactChannel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeState {
    NotSent,
    Usable,
    Expired,
    Blocked,
    Consumed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResendBlock {
    DailyLimitReached,
    SendingUnavailable,
}

impl ResendBlock {
    pub fn from_refusal(refusal: &UseCaseError) -> Option<Self> {
        match refusal {
            UseCaseError::DailyLimitReached { .. } => Some(Self::DailyLimitReached),
            UseCaseError::SendingUnavailable { .. } => Some(Self::SendingUnavailable),
            _ => None,
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "daily_limit_reached" => Some(Self::DailyLimitReached),
            "sending_unavailable" => Some(Self::SendingUnavailable),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::DailyLimitReached => "daily_limit_reached",
            Self::SendingUnavailable => "sending_unavailable",
        }
    }
}

#[derive(Clone)]
pub struct VerificationCodeData {
    pub user_id: Uuid,
    pub channel: ContactChannel,
    pub code_hash: String,
    pub attempts: i32,
    pub expires_at: Option<OffsetDateTime>,
    pub is_consumed: bool,
    pub resend_at: Option<OffsetDateTime>,
    pub resend_block: Option<ResendBlock>,
}

#[derive(Clone)]
pub struct VerificationCode {
    id: Uuid,
    data: VerificationCodeData,
}

impl VerificationCode {
    pub fn new(id: Uuid, user_id: Uuid, channel: ContactChannel, code_hash: String) -> Self {
        Self::restore(
            id,
            VerificationCodeData {
                user_id,
                channel,
                code_hash,
                attempts: 0,
                expires_at: None,
                is_consumed: false,
                resend_at: None,
                resend_block: None,
            },
        )
    }

    pub fn restore(id: Uuid, data: VerificationCodeData) -> Self {
        Self { id, data }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn user_id(&self) -> Uuid {
        self.data.user_id
    }

    pub fn channel(&self) -> ContactChannel {
        self.data.channel
    }

    pub fn code_hash(&self) -> &str {
        &self.data.code_hash
    }

    pub fn expires_at(&self) -> Option<OffsetDateTime> {
        self.data.expires_at
    }

    pub fn resend_wait(
        &self,
        now: OffsetDateTime,
    ) -> Option<(OffsetDateTime, Option<ResendBlock>)> {
        self.data
            .resend_at
            .filter(|resend_at| *resend_at > now)
            .map(|resend_at| (resend_at, self.data.resend_block))
    }

    pub fn state(&self, now: OffsetDateTime, max_attempts: i32) -> CodeState {
        match self.data.expires_at {
            _ if self.data.is_consumed => CodeState::Consumed,
            None => CodeState::NotSent,
            Some(_) if self.data.attempts >= max_attempts => CodeState::Blocked,
            Some(expires_at) if expires_at <= now => CodeState::Expired,
            Some(_) => CodeState::Usable,
        }
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::Duration;

    use super::*;

    #[test]
    fn a_code_is_usable_only_between_sending_and_expiry_with_attempts_left() {
        let now = clock::now();
        let state = |attempts, expires_at, is_consumed| {
            VerificationCode::restore(
                Uuid::now_v7(),
                VerificationCodeData {
                    user_id: Uuid::now_v7(),
                    channel: ContactChannel::Email,
                    code_hash: String::new(),
                    attempts,
                    expires_at,
                    is_consumed,
                    resend_at: None,
                    resend_block: None,
                },
            )
            .state(now, 5)
        };
        let later = Some(now + Duration::SECOND);

        assert_eq!(state(0, None, false), CodeState::NotSent);
        assert_eq!(state(4, later, false), CodeState::Usable);
        assert_eq!(state(0, Some(now), false), CodeState::Expired);
        assert_eq!(state(5, later, false), CodeState::Blocked);
        assert_eq!(state(1, later, true), CodeState::Consumed);
    }
}
