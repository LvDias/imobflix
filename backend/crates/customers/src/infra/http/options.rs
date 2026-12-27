use serde::{Deserialize, Deserializer, Serialize};
use time::Date;
use utoipa::ToSchema;

use crate::application::repositories::traits::{
    CommissionAnswer, ContestAnswer, CustomerRequestAnswer, CustomerRequestKind, HoldState,
};
use crate::application::usecases::departure::customers::DepartureGroup;
use crate::application::usecases::departure::preview::HoldEnd;
use crate::application::usecases::follow_up::complete::VisitOutcome;
use crate::enterprise::entities::{
    ContestReason, DataBlock, ErasureStatus, HoldReason, OwnerNoticeKind, RequestStatus, StayReason,
};
use crate::enterprise::value_objects::{
    ContactProfile, ContactType, DocumentKind, FunnelKind, LabelColor, LeadIntent, LeadSource,
    LegalBasis, LossReason, MaritalStatus, MissingDealField, MissingPartyField, Ownership,
    PartyRole, PropertyUse, ProposalSide, RecordKind, SearchPurpose, SearchedCategory, SimpleStage,
    StageKind, TemplateKind,
};

macro_rules! option_dtos {
    ($($dto:ident = $option:ident { $($variant:ident),+ $(,)? })+) => {
        $(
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
        )+
    };
}

option_dtos! {
    OwnershipDto = Ownership { Broker, Agency }
    RequestStatusDto = RequestStatus { Open, Accepted, Refused, Cancelled }
    ErasureStatusDto = ErasureStatus { Open, Applied, Cancelled, Fallen }
    OwnerNoticeKindDto = OwnerNoticeKind {
        ContactEdited, ContactMerged, ContactAssigned, ContactExported, DealEdited, DealMoved,
        DealClosed, DealLost, DealReopened, RequestOpened, RequestAccepted, RequestRefused,
        RequestCancelled,
        ErasureRequested,
        ErasureContested,
        ErasureAttached,
        ErasureCancelled,
        ErasureApplied,
        ErasureFallen,
        ErasureTermEnding,
        ErasureQuestion,
        ErasureRetained,
        ErasureItems,
        CustomerRequest,
        PropertyEdited,
        PropertyStatusChanged
    }
    DataBlockDto = DataBlock { Name, Whatsapp, Email, Document, Rg, Address, BirthDate, MaritalStatus, Profession }
    ContactTypeDto = ContactType { Person, Company }
    ContactProfileDto = ContactProfile { Buyer, Seller, Investor }
    MaritalStatusDto = MaritalStatus { Single, Married, StableUnion, Divorced, Separated, Widowed }
    LegalBasisDto = LegalBasis { Consent, PreContract, LegitimateInterest }
    LabelColorDto = LabelColor { Gray, Red, Orange, Mustard, Green, Blue, Purple, Pink }
    FunnelKindDto = FunnelKind { Sale, Rent }
    StageKindDto = StageKind { New, Open, Documentation, Closed, Lost }
    SimpleStageDto = SimpleStage { Received, InContact, Visit, Proposal, Documentation, Closed, NotAdvanced }
    LeadIntentDto = LeadIntent { Buy, Sell }
    LeadSourceDto = LeadSource { Organic, Ad, Repurchase, Action, AgencyList, Capture, Site, Other }
    PartyRoleDto = PartyRole { Buyer, CoBuyer, Seller }
    DocumentKindDto = DocumentKind {
        Identity, Cpf, ProofOfAddress, ProofOfIncome, MaritalStatus, Contract, Other
    }
    PropertyUseDto = PropertyUse { Residential, Commercial }
    RecordKindDto = RecordKind { Call, Message, Visit, Proposal, Note }
    ProposalSideDto = ProposalSide { Buyer, Owner }
    TemplateKindDto = TemplateKind { Contract, Authorization }
    VisitOutcomeDto = VisitOutcome { Happened, Missed, Cancelled }
    LossReasonDto = LossReason { Price, CreditDenied, BoughtElsewhere, GaveUp, NoAnswer, Other }
    MissingDealFieldDto = MissingDealField { PropertyTitle, ValueCents, Fee, ClosedOn, Buyer }
    MissingPartyFieldDto = MissingPartyField { Document, Rg, Address, Restricted }
    DepartureGroupDto = DepartureGroup { Goes, Stays }
    HoldReasonDto = HoldReason { Proposal, Documentation }
    HoldEndDto = HoldEnd { Withdrawn, Lost, Removed }
    ContestReasonDto = ContestReason { Lost, LeftDocumentation }
    HoldStateDto = HoldState { InProgress, Closed, Returned, Ended }
    CommissionAnswerDto = CommissionAnswer { Accepted, Disagreed }
    ContestAnswerDto = ContestAnswer { Kept, Accepted, Refused }
    CustomerRequestKindDto = CustomerRequestKind { Correction, Erasure }
    CustomerRequestAnswerDto = CustomerRequestAnswer { Done, Contested, Expired, Cancelled }
    SearchPurposeDto = SearchPurpose { Sale, Rent }
    SearchedCategoryDto = SearchedCategory {
        Apartment, Studio, Flat, Loft, Penthouse, House, Townhouse, CondominiumHouse, Office, Store,
        FloorSlab, CommercialPoint, Lot, Land, Smallholding, CountryPlace, Farm,
    }
    StayReasonDto = StayReason { RecordedByTheAgency, ClosedDeal, Contract, NamesSomeoneElse }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChosenOwnershipDto {
    Me,
    Agency,
}

impl From<ChosenOwnershipDto> for Ownership {
    fn from(chosen: ChosenOwnershipDto) -> Self {
        match chosen {
            ChosenOwnershipDto::Me => Self::Broker,
            ChosenOwnershipDto::Agency => Self::Agency,
        }
    }
}

time::serde::format_description!(pub iso_date, Date, "[year]-[month]-[day]");

pub fn sent_date<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<Date>>, D::Error> {
    iso_date::option::deserialize(deserializer).map(Some)
}

pub fn sent<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

pub fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}
