use shared_kernel::UseCaseError;
use uuid::Uuid;

macro_rules! text_enum {
    ($name:ident { $($variant:ident = $value:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $value),+
                }
            }

            pub fn parse(value: &str) -> Result<Self, UseCaseError> {
                Self::ALL
                    .iter()
                    .copied()
                    .find(|option| option.as_str() == value)
                    .ok_or_else(|| {
                        UseCaseError::Internal(concat!("unknown ", stringify!($name)).into())
                    })
            }
        }
    };
}

pub(crate) use text_enum;

text_enum!(BookKind {
    Business = "business",
    Personal = "personal",
});

text_enum!(EntryGroup {
    Income = "income",
    Expense = "expense",
    Investment = "investment",
    Redemption = "redemption",
    Contribution = "contribution",
    Withdrawal = "withdrawal",
});

text_enum!(Risk {
    High = "high",
    Medium = "medium",
    Low = "low",
});

text_enum!(PaymentMethod {
    Pix = "pix",
    Boleto = "boleto",
    Transfer = "transfer",
    CreditCard = "credit_card",
    DebitCard = "debit_card",
    Cash = "cash",
    Other = "other",
});

text_enum!(EntryStatus {
    Settled = "settled",
    Pending = "pending",
    Cancelled = "cancelled",
});

text_enum!(Frequency {
    Once = "once",
    Monthly = "monthly",
    Yearly = "yearly",
});

text_enum!(OriginKind {
    Manual = "manual",
    Statement = "statement",
    Transfer = "transfer",
    Charge = "charge",
    Loan = "loan",
    Commission = "commission",
    CommissionShare = "commission_share",
    RentalFee = "rental_fee",
});

impl EntryGroup {
    pub fn brings_money_in(self) -> bool {
        matches!(self, Self::Income | Self::Redemption | Self::Contribution)
    }

    pub fn has_risk(self) -> bool {
        matches!(self, Self::Investment | Self::Redemption)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryOrigin {
    Manual,
    Statement,
    Transfer,
    Charge(Uuid),
    Loan(Uuid),
    Commission(Uuid),
    /// What the partner has to receive of a commission.
    CommissionShare(Uuid),
    /// What the broker earned with a rental, by the id of its review.
    RentalFee(Uuid),
}

impl EntryOrigin {
    pub fn restore(kind: OriginKind, id: Option<Uuid>) -> Result<Self, UseCaseError> {
        match (kind, id) {
            (OriginKind::Manual, None) => Ok(Self::Manual),
            (OriginKind::Statement, None) => Ok(Self::Statement),
            (OriginKind::Transfer, None) => Ok(Self::Transfer),
            (OriginKind::Charge, Some(id)) => Ok(Self::Charge(id)),
            (OriginKind::Loan, Some(id)) => Ok(Self::Loan(id)),
            (OriginKind::Commission, Some(id)) => Ok(Self::Commission(id)),
            (OriginKind::CommissionShare, Some(id)) => Ok(Self::CommissionShare(id)),
            (OriginKind::RentalFee, Some(id)) => Ok(Self::RentalFee(id)),
            _ => Err(UseCaseError::Internal("invalid entry origin".into())),
        }
    }

    pub fn kind(self) -> OriginKind {
        match self {
            Self::Manual => OriginKind::Manual,
            Self::Statement => OriginKind::Statement,
            Self::Transfer => OriginKind::Transfer,
            Self::Charge(_) => OriginKind::Charge,
            Self::Loan(_) => OriginKind::Loan,
            Self::Commission(_) => OriginKind::Commission,
            Self::CommissionShare(_) => OriginKind::CommissionShare,
            Self::RentalFee(_) => OriginKind::RentalFee,
        }
    }

    pub fn id(self) -> Option<Uuid> {
        match self {
            Self::Charge(id)
            | Self::Loan(id)
            | Self::Commission(id)
            | Self::CommissionShare(id)
            | Self::RentalFee(id) => Some(id),
            Self::Manual | Self::Statement | Self::Transfer => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_text_round_trips_and_an_unknown_one_is_not_echoed() {
        for status in EntryStatus::ALL {
            assert_eq!(EntryStatus::parse(status.as_str()).unwrap(), *status);
        }
        let error = EntryStatus::parse("segredo").unwrap_err().to_string();
        assert!(!error.contains("segredo"));
    }

    #[test]
    fn the_group_gives_the_direction() {
        let incoming: Vec<EntryGroup> = EntryGroup::ALL
            .iter()
            .copied()
            .filter(|group| group.brings_money_in())
            .collect();
        assert_eq!(
            incoming,
            [
                EntryGroup::Income,
                EntryGroup::Redemption,
                EntryGroup::Contribution
            ]
        );
    }

    #[test]
    fn an_origin_has_an_id_only_when_another_record_created_the_entry() {
        let id = Uuid::now_v7();
        for origin in [
            EntryOrigin::Manual,
            EntryOrigin::Statement,
            EntryOrigin::Transfer,
            EntryOrigin::Charge(id),
            EntryOrigin::Loan(id),
            EntryOrigin::Commission(id),
            EntryOrigin::CommissionShare(id),
            EntryOrigin::RentalFee(id),
        ] {
            assert_eq!(
                EntryOrigin::restore(origin.kind(), origin.id()).unwrap(),
                origin
            );
            let swapped = origin.id().is_none().then_some(id);
            assert!(EntryOrigin::restore(origin.kind(), swapped).is_err());
        }
    }
}
