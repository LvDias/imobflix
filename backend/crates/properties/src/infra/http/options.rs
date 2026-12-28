use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

use crate::application::repositories::traits::{
    AuthorizationFilter, DevelopmentSort, PropertySort,
};
use crate::application::usecases::property::list::SideFilter;
use crate::enterprise::entities::{
    DevelopmentMissing, Missing, MonthSituation, PriceListState, RentalNoticeKind, RentalState,
    Standing, UnitSituation,
};
use crate::enterprise::value_objects::{
    AdChannel, AreaUnit, AuthorizationEventKind, AuthorizationField, Availability, BelongsTo,
    Category, ChargePayer, ChargedMonth, DeductionReason, DevelopmentEventKind,
    DevelopmentFileKind, DevelopmentSection, DocumentKind, FollowedStage, Guarantee, MonthFeeKind,
    MonthRecordKind, PhotoStatus, PriceKind, Purpose, RentReceiver, RentalEventKind, RentalFeeBase,
    RentalField, RentalFileKind, RentalGuarantee, RentalKind, RentalRole, Section,
    SideRequestStatus, Status, TaxPeriod, UnitEventKind, Works,
};

macro_rules! option_dtos {
    ($($(#[$meta:meta])* impl $convert:ident $dto:ident = $option:ident { $($variant:ident),+ $(,)? })+) => {
        $(
            $(#[$meta])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
            #[serde(rename_all = "snake_case")]
            pub enum $dto {
                $($variant),+
            }

            option_dtos!(@$convert $dto $option { $($variant),+ });
        )+
    };
    (@both $dto:ident $option:ident { $($variant:ident),+ }) => {
        option_dtos!(@shown $dto $option { $($variant),+ });
        option_dtos!(@chosen $dto $option { $($variant),+ });
    };
    (@shown $dto:ident $option:ident { $($variant:ident),+ }) => {
        impl From<$option> for $dto {
            fn from(option: $option) -> Self {
                match option {
                    $($option::$variant => Self::$variant),+
                }
            }
        }
    };
    (@chosen $dto:ident $option:ident { $($variant:ident),+ }) => {
        impl From<$dto> for $option {
            fn from(dto: $dto) -> Self {
                match dto {
                    $($dto::$variant => Self::$variant),+
                }
            }
        }
    };
}

option_dtos! {
    impl both PropertyPurposeDto = Purpose { Sale, Rent, SaleAndRent }
    impl both PropertyStatusDto = Status { Available, Reserved, Sold, Rented, OffMarket }
    impl both PropertyCategoryDto = Category { Apartment, Studio, Flat, Loft, Penthouse, House, Townhouse, CondominiumHouse, Office, Store, FloorSlab, CommercialPoint, Lot, Land, Smallholding, CountryPlace, Farm }
    impl both PropertyBelongsToDto = BelongsTo { Agency, Captor }
    impl both PropertyTaxPeriodDto = TaxPeriod { Monthly, Yearly }
    impl both PropertyGuaranteeDto = Guarantee { Deposit, Guarantor, RentInsurance, CapitalizationBond, InvestmentFundShares }
    impl both PropertyAdChannelDto = AdChannel { Portal, Instagram, Whatsapp }
    impl both PropertyPriceKindDto = PriceKind { Sale, Rent }
    impl shown PropertyAreaUnitDto = AreaUnit { SquareMeter, Hectare }
    impl shown PropertyMissingDto = Missing { Price, Area, Bedrooms, Address, Description }
    impl shown PropertySectionDto = Section { PurposeAndTitle, Prices, Features, Location, Description, PrivateNotes, Owners,
    RegistryNumber, Captor, Side, Referral }
    impl shown FollowedStageDto = FollowedStage { Received, InContact, Visit, Proposal, Documentation, Closed, NotAdvanced }
    impl both PropertySideRequestStatusDto = SideRequestStatus { Open, Accepted, Refused, Cancelled }
    impl both PropertyDocumentKindDto = DocumentKind { RegistryRecord, PropertyTax, FloorPlan, Other }
    impl both DevelopmentFileKindDto = DevelopmentFileKind { Book, PriceList, Specifications, Other }
    impl shown PropertyAuthorizationStandingDto = Standing { Scheduled, InForce, Expiring, Expired, Ended, Replaced }
    impl shown PropertyAuthorizationFieldDto = AuthorizationField { Signers, GivenTo, Purpose, Exclusivity, Start, End, Fee }
    impl shown PropertyAuthorizationEventKindDto = AuthorizationEventKind { Registered, Corrected, FileSent, FileReplaced, Ended }
    impl both PropertyRentalFileKindDto = RentalFileKind { Contract, Inspection }
    impl both PropertyRentalKindDto = RentalKind { Residential, Commercial, Vacation }
    /// `none`: the parties agreed on no guarantee. One that was not informed is null.
    impl both PropertyRentalGuaranteeDto = RentalGuarantee { None, Deposit, Guarantor, RentInsurance, CapitalizationBond, InvestmentFundShares }
    /// By calendar days in `America/Sao_Paulo`. With `end_passed` the rental is still in force, until somebody answers.
    impl shown PropertyRentalStateDto = RentalState { StartsLater, InForce, EndPassed, Ended }
    impl shown PropertyRentalRoleDto = RentalRole { Landlord, Tenant, Guarantor }
    /// Who receives the rent from the tenant: the broker, who passes it on, or the landlord, directly.
    impl both PropertyRentReceiverDto = RentReceiver { Broker, Landlord }
    impl both PropertyRentalFeeBaseDto = RentalFeeBase { Rent, RentAndCharges }
    impl shown PropertyRentalNoticeKindDto = RentalNoticeKind { Adjustment, GuaranteeEnd, End, Renewal }
    impl shown PropertyRentalEventKindDto = RentalEventKind { Registered, Corrected, Adjusted, AdjustmentUndone, Renewed, WentOnWithoutEnd, Ended, EndingUndone }
    impl shown PropertyRentalFieldDto = RentalField { Kind, Landlords, LandlordShares, Tenants, Guarantors, Start, End, Rent, CondominiumFee, PropertyTax, DueDay, Guarantee, GuaranteeEnd, AdjustmentIndex, NextAdjustment, Management, Brokerage, EndedOn }
    /// Which month each due date charges: the one that ended, due in the next one, or the one that is running.
    impl both PropertyRentalChargedMonthDto = ChargedMonth { Previous, Current }
    /// `tenant`: paid directly, and out of the month. `with_rent`: part of what the tenant owes for the month.
    impl both PropertyRentalChargePayerDto = ChargePayer { Tenant, WithRent }
    impl shown PropertyRentalMonthSituationDto = MonthSituation { Due, Late, Paid, Dismissed }
    impl shown PropertyRentalMonthRecordKindDto = MonthRecordKind { Receipt, Return, Deduction, Transfer, Fee }
    impl both PropertyRentalDeductionReasonDto = DeductionReason { CondominiumFee, PropertyTax, Repair, Brokerage, Other }
    impl both PropertyRentalMonthFeeKindDto = MonthFeeKind { Administration, Brokerage }
    impl shown PropertyPhotoStatusDto = PhotoStatus { Preparing, Ready, Failed }
    impl chosen PropertyAuthorizationFilterDto = AuthorizationFilter { InForce, Expiring, Missing }
    impl chosen PropertySideFilterDto = SideFilter { Agency, Captors, Mine }
    /// `planned`: Na planta. `under_construction`: Em obras. `ready`: Pronto.
    impl both DevelopmentWorksDto = Works { Planned, UnderConstruction, Ready }
    impl both FloorPlanAvailabilityDto = Availability { Available, FewUnits, Unavailable }
    /// `address`: the zip code or the number.
    impl shown DevelopmentMissingDto = DevelopmentMissing { FloorPlans, PriceList, Registration, Works, Delivery, Address, Photos, Description }
    impl shown DevelopmentHistoryKindDto = DevelopmentEventKind { Registered, Updated, Removed, Restored, FloorPlanAdded, FloorPlanChanged, FloorPlanRemoved, PriceListAdded, PriceListCorrected, PriceListRemoved }
    impl shown UnitHistoryKindDto = UnitEventKind { Added, Changed, Checked, Reserved, Renewed, Released, Replaced, Sold, SaleUndone, Removed, Restored }
    /// `expired`: the end passed, and nobody answered. `deal_ended`: the deal is not open any more, or left without this
    /// unit. Neither stops a new reservation.
    impl shown UnitSituationDto = UnitSituation { Available, Reserved, Expired, DealEnded, Sold }
    impl shown DevelopmentSectionDto = DevelopmentSection { Data, Location, Description, PrivateNotes }
    /// By calendar days in `America/Sao_Paulo`. `in_force` and `expired` are of the last one that started; the ones before it
    /// are `earlier` and never come back.
    impl shown PriceListStateDto = PriceListState { Waiting, InForce, Expired, Earlier }
    impl chosen DevelopmentSortDto = DevelopmentSort { Updated, PriceAsc, DeliveryAsc }
    impl chosen PropertySortDto = PropertySort { Updated, PriceAsc, PriceDesc, AreaAsc, AreaDesc }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PropertyStatusFilterDto {
    Available,
    Reserved,
    Sold,
    Rented,
    OffMarket,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PropertyArrivalFilterDto {
    Pending,
}

impl PropertyStatusFilterDto {
    pub fn statuses(self) -> Vec<Status> {
        match self {
            Self::Available => vec![Status::Available],
            Self::Reserved => vec![Status::Reserved],
            Self::Sold => vec![Status::Sold],
            Self::Rented => vec![Status::Rented],
            Self::OffMarket => vec![Status::OffMarket],
            Self::All => Status::ALL.to_vec(),
        }
    }
}

pub fn sent<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}
