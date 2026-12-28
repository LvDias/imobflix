use shared_kernel::{Channel, SignedInUser, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonEventKind {
    SessionStarted,
    SessionEnded,
    AllSessionsEnded,
    SessionEndedTokenReused,
    PasswordChanged,
    PasswordRecovered,
    TwoFactorEnabled,
    TwoFactorDisabled,
    RecoveryCodeUsed,
    EmailChanged,
    PhoneChanged,
    ProfileChanged,
    BankDetailsChanged,
    ProfileRevealed,
    MarketingConsentGranted,
    MarketingConsentWithdrawn,
    DataDownloaded,
    MorningEmailTurnedOn,
    MorningEmailTurnedOff,
}

impl PersonEventKind {
    pub const ALL: [Self; 19] = [
        Self::SessionStarted,
        Self::SessionEnded,
        Self::AllSessionsEnded,
        Self::SessionEndedTokenReused,
        Self::PasswordChanged,
        Self::PasswordRecovered,
        Self::TwoFactorEnabled,
        Self::TwoFactorDisabled,
        Self::RecoveryCodeUsed,
        Self::EmailChanged,
        Self::PhoneChanged,
        Self::ProfileChanged,
        Self::BankDetailsChanged,
        Self::ProfileRevealed,
        Self::MarketingConsentGranted,
        Self::MarketingConsentWithdrawn,
        Self::DataDownloaded,
        Self::MorningEmailTurnedOn,
        Self::MorningEmailTurnedOff,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::SessionStarted => "session_started",
            Self::SessionEnded => "session_ended",
            Self::AllSessionsEnded => "all_sessions_ended",
            Self::SessionEndedTokenReused => "session_ended_token_reused",
            Self::PasswordChanged => "password_changed",
            Self::PasswordRecovered => "password_recovered",
            Self::TwoFactorEnabled => "two_factor_enabled",
            Self::TwoFactorDisabled => "two_factor_disabled",
            Self::RecoveryCodeUsed => "recovery_code_used",
            Self::EmailChanged => "email_changed",
            Self::PhoneChanged => "phone_changed",
            Self::ProfileChanged => "profile_changed",
            Self::BankDetailsChanged => "bank_details_changed",
            Self::ProfileRevealed => "profile_revealed",
            Self::MarketingConsentGranted => "marketing_consent_granted",
            Self::MarketingConsentWithdrawn => "marketing_consent_withdrawn",
            Self::DataDownloaded => "data_downloaded",
            Self::MorningEmailTurnedOn => "morning_email_turned_on",
            Self::MorningEmailTurnedOff => "morning_email_turned_off",
        }
    }

    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == value)
            .ok_or_else(|| UseCaseError::Internal(format!("unknown person event {value}")))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonEvent {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: PersonEventKind,
    pub session_id: Option<Uuid>,
    pub channel: Channel,
    pub occurred_at: OffsetDateTime,
}

impl PersonEvent {
    pub fn new(
        kind: PersonEventKind,
        user_id: Uuid,
        session_id: Option<Uuid>,
        now: OffsetDateTime,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            user_id,
            kind,
            session_id,
            channel: match kind {
                PersonEventKind::SessionEndedTokenReused => Channel::System,
                _ => Channel::Web,
            },
            occurred_at: now,
        }
    }

    pub fn by(signed_in: &SignedInUser, kind: PersonEventKind, now: OffsetDateTime) -> Self {
        Self::new(kind, signed_in.user_id, Some(signed_in.session_id), now)
    }
}
