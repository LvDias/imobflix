use shared_kernel::UseCaseError;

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
        Capture = "capture",
        Site = "site",
        Other = "other",
    }
    LeadIntent { Buy = "buy", Sell = "sell" }
    FunnelKind { Sale = "sale", Rent = "rent" }
    StageKind {
        New = "new",
        Open = "open",
        Documentation = "documentation",
        Closed = "closed",
        Lost = "lost",
    }
    SimpleStage {
        Received = "received",
        InContact = "in_contact",
        Visit = "visit",
        Proposal = "proposal",
        Documentation = "documentation",
        Closed = "closed",
        NotAdvanced = "not_advanced",
    }
    PartyRole { Buyer = "buyer", CoBuyer = "co_buyer", Seller = "seller" }
    PropertyUse { Residential = "residential", Commercial = "commercial" }
    SearchPurpose { Sale = "sale", Rent = "rent" }
    // The kinds of property of `properties`. A test of the app compares the two lists.
    SearchedCategory {
        Apartment = "apartment",
        Studio = "studio",
        Flat = "flat",
        Loft = "loft",
        Penthouse = "penthouse",
        House = "house",
        Townhouse = "townhouse",
        CondominiumHouse = "condominium_house",
        Office = "office",
        Store = "store",
        FloorSlab = "floor_slab",
        CommercialPoint = "commercial_point",
        Lot = "lot",
        Land = "land",
        Smallholding = "smallholding",
        CountryPlace = "country_place",
        Farm = "farm",
    }
    DocumentKind {
        Identity = "identity",
        Cpf = "cpf",
        ProofOfAddress = "proof_of_address",
        ProofOfIncome = "proof_of_income",
        MaritalStatus = "marital_status",
        Contract = "contract",
        Other = "other",
    }
    RecordKind {
        Call = "call",
        Message = "message",
        Visit = "visit",
        Proposal = "proposal",
        Note = "note",
    }
    ProposalSide { Buyer = "buyer", Owner = "owner" }
    ProposalStatus {
        Open = "open",
        Accepted = "accepted",
        Refused = "refused",
        Withdrawn = "withdrawn",
        Countered = "countered",
    }
    LabelColor {
        Gray = "gray",
        Red = "red",
        Orange = "orange",
        Mustard = "mustard",
        Green = "green",
        Blue = "blue",
        Purple = "purple",
        Pink = "pink",
    }
    TemplateKind {
        Contract = "contract",
        Authorization = "authorization",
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

impl StageKind {
    pub fn is_open(self) -> bool {
        matches!(self, Self::New | Self::Open | Self::Documentation)
    }

    pub fn is_fixed(self) -> bool {
        matches!(self, Self::New | Self::Closed | Self::Lost)
    }
}

impl SimpleStage {
    /// The other three are of the stages that never change.
    pub fn is_chosen(self) -> bool {
        !matches!(self, Self::Received | Self::Closed | Self::NotAdvanced)
    }
}

impl LeadSource {
    pub fn chosen_by_person(source: Option<Self>) -> Result<Option<Self>, UseCaseError> {
        if source == Some(Self::Site) {
            return Err(UseCaseError::validation(
                "source",
                "A origem Site é só para quem vem do formulário do site.",
            ));
        }
        Ok(source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_site_form_uses_the_source_site() {
        for source in LeadSource::ALL {
            let chosen = LeadSource::chosen_by_person(Some(*source));
            assert_eq!(chosen.is_err(), *source == LeadSource::Site);
        }
        assert_eq!(LeadSource::chosen_by_person(None).unwrap(), None);
    }

    #[test]
    fn options_round_trip_and_refuse_unknown_values() {
        for source in LeadSource::ALL {
            assert_eq!(LeadSource::parse(source.as_str()), Some(*source));
        }
        assert_eq!(LeadSource::parse("Site"), None);
        assert_eq!(StageKind::parse(""), None);
    }
}
