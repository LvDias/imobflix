use shared_kernel::UseCaseError;
use time::OffsetDateTime;

use super::{RateLimit, WorkspaceKind};

#[derive(Debug, Clone, Copy)]
pub struct OwnedAccount {
    pub kind: WorkspaceKind,
    pub created_at: OffsetDateTime,
    pub is_active: bool,
    pub is_suspended: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct AccountLimits {
    pub agencies_per_day: RateLimit,
    pub agencies_in_total: usize,
}

impl AccountLimits {
    pub fn admit(
        &self,
        kind: WorkspaceKind,
        owned: &[OwnedAccount],
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        if owned.iter().any(|account| account.is_suspended) {
            return Err(UseCaseError::AccountSuspended);
        }
        let mut same_kind = owned.iter().filter(|account| account.kind == kind);
        if kind == WorkspaceKind::Individual {
            return if same_kind.any(|account| account.is_active) {
                Err(second_individual())
            } else {
                Ok(())
            };
        }
        let created: Vec<OffsetDateTime> = same_kind.map(|account| account.created_at).collect();
        if created.len() >= self.agencies_in_total {
            return Err(UseCaseError::Refused(
                "Você chegou ao limite de imobiliárias. Fale com o suporte.".into(),
            ));
        }
        self.agencies_per_day.admit(&created, now).map(|_| ())
    }
}

pub fn second_individual() -> UseCaseError {
    UseCaseError::Conflict("user already owns an individual account".into())
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    const LIMITS: AccountLimits = AccountLimits {
        agencies_per_day: RateLimit::daily("agencies_per_day", 3),
        agencies_in_total: 10,
    };
    const NOW: OffsetDateTime = datetime!(2027-01-10 15:00 UTC);

    fn agencies(created_at: OffsetDateTime, count: usize) -> Vec<OwnedAccount> {
        let agency = OwnedAccount {
            kind: WorkspaceKind::Agency,
            created_at,
            is_active: false,
            is_suspended: false,
        };
        vec![agency; count]
    }

    #[test]
    fn three_agencies_a_day_until_midnight_in_sao_paulo() {
        let yesterday = datetime!(2027-01-10 02:59 UTC);
        let today = datetime!(2027-01-10 03:00 UTC);
        let admit = |owned: Vec<OwnedAccount>| LIMITS.admit(WorkspaceKind::Agency, &owned, NOW);

        assert!(admit(agencies(today, 2)).is_ok());
        assert!(matches!(
            admit(agencies(today, 3)),
            Err(UseCaseError::DailyLimitReached { .. })
        ));
        assert!(admit(agencies(yesterday, 9)).is_ok());
    }

    #[test]
    fn ten_agencies_in_total_counting_the_closed_ones() {
        let old = datetime!(2026-01-10 15:00 UTC);
        let refused = LIMITS.admit(WorkspaceKind::Agency, &agencies(old, 10), NOW);
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        let refused = LIMITS.admit(WorkspaceKind::Agency, &agencies(NOW, 10), NOW);
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        assert!(
            LIMITS
                .admit(WorkspaceKind::Individual, &agencies(NOW, 10), NOW)
                .is_ok()
        );
    }

    #[test]
    fn one_active_individual_account() {
        let individual = |is_active| OwnedAccount {
            kind: WorkspaceKind::Individual,
            created_at: NOW,
            is_active,
            is_suspended: false,
        };
        let admit = |kind, owned| LIMITS.admit(kind, &[owned], NOW);

        let second = admit(WorkspaceKind::Individual, individual(true));
        assert!(matches!(second, Err(UseCaseError::Conflict(_))));
        assert!(admit(WorkspaceKind::Individual, individual(false)).is_ok());
        assert!(admit(WorkspaceKind::Agency, individual(true)).is_ok());
    }

    #[test]
    fn who_owns_a_suspended_account_creates_no_other_of_any_kind() {
        let suspended = OwnedAccount {
            kind: WorkspaceKind::Individual,
            created_at: NOW,
            is_active: true,
            is_suspended: true,
        };
        for kind in [WorkspaceKind::Individual, WorkspaceKind::Agency] {
            let refused = LIMITS.admit(kind, &[suspended], NOW);
            assert!(matches!(refused, Err(UseCaseError::AccountSuspended)));
        }
    }
}
