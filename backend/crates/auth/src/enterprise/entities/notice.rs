use shared_kernel::UseCaseError;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::User;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    PasswordChanged,
    EmailChanged,
    PhoneChanged,
    TwoFactorEnabled,
    TwoFactorDisabled,
    SecondStepBlocked,
    DataDownloaded,
    LeftAgency,
    RemovedFromAgency,
    /// For the owner and the admins.
    MemberLeft,
    CreciCheckEnded,
    AccountExportRequested,
}

impl NoticeKind {
    pub const ALL: [Self; 12] = [
        Self::PasswordChanged,
        Self::EmailChanged,
        Self::PhoneChanged,
        Self::TwoFactorEnabled,
        Self::TwoFactorDisabled,
        Self::SecondStepBlocked,
        Self::DataDownloaded,
        Self::LeftAgency,
        Self::RemovedFromAgency,
        Self::MemberLeft,
        Self::CreciCheckEnded,
        Self::AccountExportRequested,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::PasswordChanged => "password_changed",
            Self::EmailChanged => "email_changed",
            Self::PhoneChanged => "phone_changed",
            Self::TwoFactorEnabled => "two_factor_enabled",
            Self::TwoFactorDisabled => "two_factor_disabled",
            Self::SecondStepBlocked => "second_step_blocked",
            Self::DataDownloaded => "data_downloaded",
            Self::LeftAgency => "left_agency",
            Self::RemovedFromAgency => "removed_from_agency",
            Self::MemberLeft => "member_left",
            Self::CreciCheckEnded => "creci_check_ended",
            Self::AccountExportRequested => "account_export_requested",
        }
    }

    pub fn parse(value: &str) -> Result<Self, UseCaseError> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == value)
            .ok_or_else(|| UseCaseError::Internal(format!("unknown notice kind {value}")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndedMembership {
    pub departure_id: Uuid,
    pub member_id: Uuid,
    pub ended_by_member_id: Uuid,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Notice {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: NoticeKind,
    pub recipient: String,
    pub occurred_at: OffsetDateTime,
    /// Of the three kinds about a departure, and only of them.
    pub departure: Option<EndedMembership>,
}

impl Notice {
    pub const MAX_ATTEMPTS: i32 = 12;
    const MAX_RETRY_DELAY: Duration = Duration::HOUR;

    pub fn new(user: &User, kind: NoticeKind, now: OffsetDateTime) -> Self {
        Self {
            id: Uuid::now_v7(),
            user_id: user.id(),
            kind,
            recipient: user.email().address().to_string(),
            occurred_at: now,
            departure: None,
        }
    }

    pub fn retry_delay(attempts: i32) -> Duration {
        let minutes = 2_i64.pow(attempts.clamp(1, 7).unsigned_abs() - 1);
        Duration::minutes(minutes).min(Self::MAX_RETRY_DELAY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_doubles_from_one_minute_up_to_one_hour() {
        let minutes = [1, 2, 3, 6, 7, 8, Notice::MAX_ATTEMPTS + 1]
            .map(|attempts| Notice::retry_delay(attempts).whole_minutes());
        assert_eq!(minutes, [1, 2, 4, 32, 60, 60, 60]);
    }

    #[test]
    fn every_kind_is_read_back_from_its_name() {
        for kind in NoticeKind::ALL {
            assert_eq!(NoticeKind::parse(kind.as_str()).unwrap(), kind);
        }
        assert!(NoticeKind::parse("other").is_err());
    }
}
