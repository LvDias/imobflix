use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::enterprise::entities::UndoObstacle;
use crate::enterprise::value_objects::{
    BookKind, BudgetStatus, CommissionIssue, CommissionStatus, EntryGroup, EntryStatus, Frequency,
    LineSituation, MissingTarget, OpeningSource, OriginKind, PaymentMethod, RentalFeeKind,
    RentalFeeStatus, Risk, SimilarKind, StatementFormat,
};

macro_rules! option_dto {
    ($dto:ident, $option:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum $dto {
            $($variant),+
        }

        impl From<$option> for $dto {
            fn from(option: $option) -> Self {
                match option {
                    $($option::$variant => Self::$variant),+
                }
            }
        }

        impl From<$dto> for $option {
            fn from(dto: $dto) -> Self {
                match dto {
                    $($dto::$variant => Self::$variant),+
                }
            }
        }
    };
}

option_dto!(BookKindDto, BookKind { Business, Personal });
option_dto!(
    BudgetStatusDto,
    BudgetStatus {
        WithinLimit,
        Attention,
        Exceeded
    }
);
option_dto!(
    CommissionIssueDto,
    CommissionIssue {
        Received,
        PassedOn,
        Transfer
    }
);
option_dto!(
    CommissionStatusDto,
    CommissionStatus {
        ToReview,
        Discarded,
        Confirmed,
        Issue,
        Resolved,
        Reopened
    }
);
option_dto!(
    EntryGroupDto,
    EntryGroup {
        Income,
        Expense,
        Investment,
        Redemption,
        Contribution,
        Withdrawal
    }
);
option_dto!(
    MissingTargetDto,
    MissingTarget {
        NoCompleteMonth,
        NoRecentExpense
    }
);
option_dto!(
    RentalFeeKindDto,
    RentalFeeKind {
        Administration,
        Brokerage
    }
);
option_dto!(
    RentalFeeStatusDto,
    RentalFeeStatus {
        Cancelled,
        ToReview,
        Discarded,
        Confirmed,
        Issue
    }
);
option_dto!(RiskDto, Risk { High, Medium, Low });
option_dto!(
    PaymentMethodDto,
    PaymentMethod {
        Pix,
        Boleto,
        Transfer,
        CreditCard,
        DebitCard,
        Cash,
        Other,
    }
);
option_dto!(
    EntryStatusDto,
    EntryStatus {
        Settled,
        Pending,
        Cancelled
    }
);
option_dto!(
    FrequencyDto,
    Frequency {
        Once,
        Monthly,
        Yearly
    }
);
option_dto!(
    EntryOriginDto,
    OriginKind {
        Manual,
        Statement,
        Transfer,
        Charge,
        Loan,
        Commission,
        CommissionShare,
        RentalFee
    }
);

option_dto!(
    OpeningSourceDto,
    OpeningSource {
        Typed,
        Carried,
        Zero
    }
);

option_dto!(StatementFormatDto, StatementFormat { Ofx, Csv });
option_dto!(
    SimilarKindDto,
    SimilarKind {
        AwaitedCommission,
        AwaitedShare,
        Invoice,
        Charge,
        Loan,
        AccountMove,
        Other
    }
);
option_dto!(
    LineSituationDto,
    LineSituation {
        New,
        AlreadyImported,
        Similar,
        Error
    }
);

option_dto!(
    UndoObstacleDto,
    UndoObstacle {
        Removed,
        InTransfer,
        Changed,
        CommissionChanged
    }
);

time::serde::format_description!(pub business_date, Date, "[year]-[month]-[day]");

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::Date;
    use time::macros::date;

    use super::*;

    #[test]
    fn the_api_uses_the_same_words_as_the_database() {
        macro_rules! check {
            ($($dto:ident, $option:ident);+ $(;)?) => {
                $(for option in $option::ALL {
                    let dto = $dto::from(*option);
                    assert_eq!(serde_json::to_value(dto).unwrap(), option.as_str());
                    let read: $dto = serde_json::from_value(json!(option.as_str())).unwrap();
                    assert_eq!($option::from(read), *option);
                })+
            };
        }
        check!(
            BookKindDto, BookKind;
            BudgetStatusDto, BudgetStatus;
            CommissionIssueDto, CommissionIssue;
            CommissionStatusDto, CommissionStatus;
            EntryGroupDto, EntryGroup;
            MissingTargetDto, MissingTarget;
            RentalFeeKindDto, RentalFeeKind;
            RentalFeeStatusDto, RentalFeeStatus;
            RiskDto, Risk;
            PaymentMethodDto, PaymentMethod;
            EntryStatusDto, EntryStatus;
            FrequencyDto, Frequency;
            EntryOriginDto, OriginKind;
            OpeningSourceDto, OpeningSource;
            StatementFormatDto, StatementFormat;
            LineSituationDto, LineSituation;
            SimilarKindDto, SimilarKind;
        );
    }

    #[test]
    fn dates_travel_as_year_month_day() {
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct Body {
            #[serde(with = "business_date")]
            date: Date,
            #[serde(with = "business_date::option")]
            paid_until: Option<Date>,
        }
        let body = Body {
            date: date!(2026 - 01 - 05),
            paid_until: None,
        };
        let sent = json!({ "date": "2026-01-05", "paid_until": null });
        assert_eq!(serde_json::to_value(&body).unwrap(), sent);
        assert_eq!(serde_json::from_value::<Body>(sent).unwrap(), body);
        for invalid in ["2026-02-30", "05/01/2026", "2026-1-5"] {
            let sent = json!({ "date": invalid, "paid_until": null });
            assert!(serde_json::from_value::<Body>(sent).is_err(), "{invalid}");
        }
    }
}
