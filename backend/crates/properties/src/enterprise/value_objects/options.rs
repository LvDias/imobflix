macro_rules! options {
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

            /// Not every option is read back from its text.
            #[allow(dead_code)]
            pub fn parse(value: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|option| option.as_str() == value)
            }
        }
    };
}

/// The stage of a deal, as much as the captor of its property is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowedStage {
    Received,
    InContact,
    Visit,
    Proposal,
    Documentation,
    Closed,
    NotAdvanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaUnit {
    SquareMeter,
    Hectare,
}

// What became of the authorization that was in force when the property left an agency.
options!(ArrivedAuthorization {
    EndedWithDeparture = "ended_with_departure",
    GivenToCaptor = "given_to_captor",
});
options!(Purpose { Sale = "sale", Rent = "rent", SaleAndRent = "sale_and_rent" });
options!(Status {
    Available = "available",
    Reserved = "reserved",
    Sold = "sold",
    Rented = "rented",
    OffMarket = "off_market",
});
options!(Category {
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
});
options!(BelongsTo { Agency = "agency", Captor = "captor" });
options!(SideRequestStatus {
    Open = "open",
    Accepted = "accepted",
    Refused = "refused",
    Cancelled = "cancelled",
});
options!(AdChannel {
    Portal = "portal",
    Instagram = "instagram",
    Whatsapp = "whatsapp",
});
options!(TaxPeriod { Monthly = "monthly", Yearly = "yearly" });
options!(Guarantee {
    Deposit = "deposit",
    Guarantor = "guarantor",
    RentInsurance = "rent_insurance",
    CapitalizationBond = "capitalization_bond",
    InvestmentFundShares = "investment_fund_shares",
});
options!(PriceKind { Sale = "sale", Rent = "rent" });
// Why a property is out of the site of the broker, in the order to show.
options!(PropertyHold {
    Sold = "sold",
    Rented = "rented",
    OffMarket = "off_market",
    NoPhoto = "no_photo",
    NotChecked = "not_checked",
});
// Why one purpose of it is out, in the order to show. The other one may go on.
options!(PurposeHold {
    NoAuthorization = "no_authorization",
    AuthorizationForOtherPurpose = "authorization_for_other_purpose",
    AuthorizationNotStarted = "authorization_not_started",
    AuthorizationOver = "authorization_over",
    AuthorizationWithoutFile = "authorization_without_file",
    NoPrice = "no_price",
});
options!(HistoryKind {
    Registered = "registered",
    Updated = "updated",
    StatusChanged = "status_changed",
    Removed = "removed",
    Restored = "restored",
    Arrived = "arrived",
});
options!(Section {
    PurposeAndTitle = "purpose_and_title",
    Prices = "prices",
    Features = "features",
    Location = "location",
    Description = "description",
    PrivateNotes = "private_notes",
    Owners = "owners",
    RegistryNumber = "registry_number",
    Captor = "captor",
    Side = "side",
    Referral = "referral",
});

options!(DocumentKind {
    RegistryRecord = "registry_record",
    PropertyTax = "property_tax",
    FloorPlan = "floor_plan",
    Other = "other",
});
options!(DevelopmentFileKind {
    Book = "book",
    PriceList = "price_list",
    Specifications = "specifications",
    Other = "other",
});
options!(AuthorizationField {
    Signers = "signers",
    GivenTo = "given_to",
    Purpose = "purpose",
    Exclusivity = "exclusivity",
    Start = "start",
    End = "end",
    Fee = "fee",
});
options!(AuthorizationEventKind {
    Registered = "registered",
    Corrected = "corrected",
    FileSent = "file_sent",
    FileReplaced = "file_replaced",
    Ended = "ended",
});
options!(RentalKind {
    Residential = "residential",
    Commercial = "commercial",
    Vacation = "vacation",
});
options!(RentalGuarantee {
    None = "none",
    Deposit = "deposit",
    Guarantor = "guarantor",
    RentInsurance = "rent_insurance",
    CapitalizationBond = "capitalization_bond",
    InvestmentFundShares = "investment_fund_shares",
});
options!(RentalRole {
    Landlord = "landlord",
    Tenant = "tenant",
    Guarantor = "guarantor",
});
options!(RentalFileKind { Contract = "contract", Inspection = "inspection" });
options!(RentReceiver { Broker = "broker", Landlord = "landlord" });
options!(RentalFeeBase { Rent = "rent", RentAndCharges = "rent_and_charges" });
options!(RentalEventKind {
    Registered = "registered",
    Corrected = "corrected",
    Adjusted = "adjusted",
    AdjustmentUndone = "adjustment_undone",
    Renewed = "renewed",
    WentOnWithoutEnd = "went_on_without_end",
    Ended = "ended",
    EndingUndone = "ending_undone",
});
options!(RentalField {
    Kind = "kind",
    Landlords = "landlords",
    LandlordShares = "landlord_shares",
    Tenants = "tenants",
    Guarantors = "guarantors",
    Start = "start",
    End = "end",
    Rent = "rent",
    CondominiumFee = "condominium_fee",
    PropertyTax = "property_tax",
    DueDay = "due_day",
    Guarantee = "guarantee",
    GuaranteeEnd = "guarantee_end",
    AdjustmentIndex = "adjustment_index",
    NextAdjustment = "next_adjustment",
    Management = "management",
    Brokerage = "brokerage",
    EndedOn = "ended_on",
});
options!(Works {
    Planned = "planned",
    UnderConstruction = "under_construction",
    Ready = "ready",
});
options!(Availability {
    Available = "available",
    FewUnits = "few_units",
    Unavailable = "unavailable",
});
options!(DevelopmentEventKind {
    Registered = "registered",
    Updated = "updated",
    Removed = "removed",
    Restored = "restored",
    FloorPlanAdded = "floor_plan_added",
    FloorPlanChanged = "floor_plan_changed",
    FloorPlanRemoved = "floor_plan_removed",
    PriceListAdded = "price_list_added",
    PriceListCorrected = "price_list_corrected",
    PriceListRemoved = "price_list_removed",
});
options!(UnitEventKind {
    Added = "added",
    Changed = "changed",
    Checked = "checked",
    Reserved = "reserved",
    Renewed = "renewed",
    Released = "released",
    Replaced = "replaced",
    Sold = "sold",
    SaleUndone = "sale_undone",
    Removed = "removed",
    Restored = "restored",
});
options!(DevelopmentSection {
    Data = "data",
    Location = "location",
    Description = "description",
    PrivateNotes = "private_notes",
});
options!(ChargedMonth { Previous = "previous", Current = "current" });
options!(ChargePayer { Tenant = "tenant", WithRent = "with_rent" });
options!(MonthRecordKind {
    Receipt = "receipt",
    Return = "return",
    Deduction = "deduction",
    Transfer = "transfer",
    Fee = "fee",
});
options!(DeductionReason {
    CondominiumFee = "condominium_fee",
    PropertyTax = "property_tax",
    Repair = "repair",
    Brokerage = "brokerage",
    Other = "other",
});
options!(MonthFeeKind { Administration = "administration", Brokerage = "brokerage" });
options!(PhotoStatus { Preparing = "preparing", Ready = "ready", Failed = "failed" });

impl Purpose {
    pub fn has_sale(self) -> bool {
        self != Self::Rent
    }

    pub fn has_rent(self) -> bool {
        self != Self::Sale
    }

    pub fn has(self, kind: PriceKind) -> bool {
        match kind {
            PriceKind::Sale => self.has_sale(),
            PriceKind::Rent => self.has_rent(),
        }
    }
}

impl Status {
    /// The ones that the list opens with.
    pub const ON_OFFER: &[Self] = &[Self::Available, Self::Reserved];

    pub fn fits(self, purpose: Purpose) -> bool {
        match self {
            Self::Sold => purpose.has_sale(),
            Self::Rented => purpose.has_rent(),
            Self::Available | Self::Reserved | Self::OffMarket => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildingUse {
    Residential,
    Commercial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    Apartment,
    House,
    Commercial,
    Land,
    Rural,
}

impl Category {
    pub(super) fn family(self) -> Family {
        match self {
            Self::Apartment | Self::Studio | Self::Flat | Self::Loft | Self::Penthouse => {
                Family::Apartment
            }
            Self::House | Self::Townhouse | Self::CondominiumHouse => Family::House,
            Self::Office | Self::Store | Self::FloorSlab | Self::CommercialPoint => {
                Family::Commercial
            }
            Self::Lot | Self::Land => Family::Land,
            Self::Smallholding | Self::CountryPlace | Self::Farm => Family::Rural,
        }
    }

    /// Land may become either one.
    pub fn building_use(self) -> Option<BuildingUse> {
        match self.family() {
            Family::Apartment | Family::House => Some(BuildingUse::Residential),
            Family::Commercial => Some(BuildingUse::Commercial),
            Family::Land | Family::Rural => None,
        }
    }

    pub fn total_area_unit(self) -> AreaUnit {
        if self.family() == Family::Rural {
            AreaUnit::Hectare
        } else {
            AreaUnit::SquareMeter
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Apartment => "Apartamento",
            Self::Studio => "Studio",
            Self::Flat => "Flat",
            Self::Loft => "Loft",
            Self::Penthouse => "Cobertura",
            Self::House => "Casa",
            Self::Townhouse => "Sobrado",
            Self::CondominiumHouse => "Casa em condomínio",
            Self::Office => "Sala",
            Self::Store => "Loja",
            Self::FloorSlab => "Laje",
            Self::CommercialPoint => "Ponto comercial",
            Self::Lot => "Lote",
            Self::Land => "Terreno",
            Self::Smallholding => "Chácara",
            Self::CountryPlace => "Sítio",
            Self::Farm => "Fazenda",
        }
    }
}
