macro_rules! options {
    ($($name:ident { $($variant:ident = $value:literal),+ $(,)? })+) => {
        $(
            #[derive(Debug, Clone, Copy, PartialEq, Eq)]
            pub enum $name {
                $($variant),+
            }

            impl $name {
                pub const ALL: &[$name] = &[$($name::$variant),+];

                pub fn as_str(self) -> &'static str {
                    match self {
                        $($name::$variant => $value),+
                    }
                }

                pub fn parse(value: &str) -> Option<Self> {
                    Self::ALL.iter().copied().find(|option| option.as_str() == value)
                }
            }
        )+
    };
}

options! {
    ContactType { Person = "person", Company = "company" }
    ContactProfile { Buyer = "buyer", Seller = "seller", Investor = "investor" }
    MaritalStatus {
        Single = "single",
        Married = "married",
        StableUnion = "stable_union",
        Divorced = "divorced",
        Separated = "separated",
        Widowed = "widowed",
    }
    LegalBasis {
        Consent = "consent",
        PreContract = "pre_contract",
        LegitimateInterest = "legitimate_interest",
    }
    LeadSource {
        Organic = "organic",
        Ad = "ad",
        Repurchase = "repurchase",
        Action = "action",
        AgencyList = "agency_list",
        Site = "site",
        Other = "other",
    }
    LeadIntent { Buy = "buy", Sell = "sell" }
    StageKind {
        New = "new",
        Open = "open",
        Documentation = "documentation",
        Closed = "closed",
        Lost = "lost",
    }
    PartyRole { Buyer = "buyer", CoBuyer = "co_buyer", Seller = "seller" }
    PropertyUse { Residential = "residential", Commercial = "commercial" }
    RecordKind {
        Call = "call",
        Message = "message",
        Visit = "visit",
        Proposal = "proposal",
        Note = "note",
    }
    LossReason {
        Price = "price",
        CreditDenied = "credit_denied",
        BoughtElsewhere = "bought_elsewhere",
        GaveUp = "gave_up",
        NoAnswer = "no_answer",
        Other = "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_round_trip_and_refuse_unknown_values() {
        for source in LeadSource::ALL {
            assert_eq!(LeadSource::parse(source.as_str()), Some(*source));
        }
        assert_eq!(LeadSource::parse("Site"), None);
        assert_eq!(StageKind::parse(""), None);
    }
}
