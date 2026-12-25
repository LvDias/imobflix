use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::infra::http::property::dto::PropertyAuthorDto;

#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalKindDto {
    Residential,
    Commercial,
    Vacation,
}

/// `none`: the parties agreed on no guarantee. One that was not informed is null.
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalGuaranteeDto {
    None,
    Deposit,
    Guarantor,
    RentInsurance,
    CapitalizationBond,
    InvestmentFundShares,
}

/// By calendar days in `America/Sao_Paulo`. With `end_passed` the rental is still in force, until somebody answers.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalStateDto {
    StartsLater,
    InForce,
    EndPassed,
    Ended,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalRoleDto {
    Landlord,
    Tenant,
    Guarantor,
}

/// Who receives the rent from the tenant: the broker, who passes it on, or the landlord, directly.
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentReceiverDto {
    Broker,
    Landlord,
}

#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalFeeBaseDto {
    Rent,
    RentAndCharges,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalNoticeKindDto {
    Adjustment,
    GuaranteeEnd,
    End,
    Renewal,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalEventKindDto {
    Registered,
    Corrected,
    Adjusted,
    AdjustmentUndone,
    Renewed,
    WentOnWithoutEnd,
    Ended,
    EndingUndone,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalFieldDto {
    Kind,
    Landlords,
    Tenants,
    Guarantors,
    Start,
    End,
    Rent,
    CondominiumFee,
    PropertyTax,
    DueDay,
    Guarantee,
    GuaranteeEnd,
    AdjustmentIndex,
    NextAdjustment,
    Management,
    Brokerage,
    EndedOn,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RegisterPropertyRentalQuery {
    /// Repeating it gives the rental already registered.
    pub action_id: Uuid,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PropertyRentalVersionQuery {
    pub version: i64,
}

#[derive(Serialize, Deserialize, ToSchema)]
#[schema(
    description = "Only when the person manages the rental. At most one of fee_cents and fee_percentage, which has up to 2 decimal places. fee_base comes with the percentage, and rent_and_charges needs the condominium fee or the property tax of the rental. transfer_day, from 1 to 31, is optional with the receiver broker, and refused with landlord"
)]
struct PropertyRentalManagementTerms {
    rent_receiver: PropertyRentReceiverDto,
    fee_cents: Option<i64>,
    #[schema(example = "10")]
    fee_percentage: Option<String>,
    fee_base: Option<PropertyRentalFeeBaseDto>,
    transfer_day: Option<i16>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "landlord_ids: from 1 to 10 owners of the property. tenant_ids: from 1 to 10 customers, none of them a landlord. guarantor_ids: from 1 to 10 customers with the guarantee guarantor, and none without it. One of ends_on and has_no_end has to be chosen; a vacation has an end, at most 90 days from the start, and no adjustment. due_day goes from 1 to 31, and a shorter month uses its last day. The charges are monthly. guarantee is null when it was not informed. next_adjustment_on and guarantee_ends_on are what gives a notice. Without management the person does not manage the rental. brokerage_cents is what the person receives for renting it, apart from the monthly fee"
)]
pub struct PropertyRentalTerms {
    kind: PropertyRentalKindDto,
    landlord_ids: Vec<Uuid>,
    tenant_ids: Vec<Uuid>,
    #[serde(default)]
    guarantor_ids: Vec<Uuid>,
    #[schema(format = Date)]
    starts_on: String,
    #[schema(format = Date)]
    ends_on: Option<String>,
    #[serde(default)]
    has_no_end: bool,
    rent_cents: i64,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    due_day: i16,
    guarantee: Option<PropertyRentalGuaranteeDto>,
    #[schema(format = Date)]
    guarantee_ends_on: Option<String>,
    #[schema(max_length = 60)]
    adjustment_index: Option<String>,
    #[schema(format = Date)]
    next_adjustment_on: Option<String>,
    management: Option<PropertyRentalManagementTerms>,
    brokerage_cents: Option<i64>,
}

#[derive(Deserialize, ToSchema)]
pub struct RegisterPropertyRentalBody {
    /// The one of the property.
    property_version: i64,
    terms: PropertyRentalTerms,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "rent_cents can only change before the first adjustment. ended_on only for a rental that ended, and changing it needs confirms_new_ended_on, because the 5 years of its parties move with it"
)]
pub struct CorrectPropertyRentalBody {
    version: i64,
    terms: PropertyRentalTerms,
    #[schema(format = Date)]
    ended_on: Option<String>,
    #[serde(default)]
    confirms_new_ended_on: bool,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "One of percentage, with up to 4 decimal places and maybe negative, and agreed_rent_cents. from_rent_cents is the rent it started from on the page: the new one of last_adjustment, or rent_cents without any. The new rent is rounded to the cent, half up. starts_on may be a day to come, is never before the start of the rental, and is always after the last adjustment. next_adjustment_on may be empty, and then there is no notice"
)]
pub struct AdjustPropertyRentalBody {
    version: i64,
    #[schema(example = "4.82")]
    percentage: Option<String>,
    agreed_rent_cents: Option<i64>,
    #[schema(format = Date)]
    starts_on: String,
    #[schema(format = Date)]
    next_adjustment_on: Option<String>,
    from_rent_cents: i64,
    /// Needed when the new rent is lower.
    #[serde(default)]
    confirms_lower_rent: bool,
    /// Needed with a percentage less than one year after the start of the rental, or of the last adjustment.
    #[serde(default)]
    confirms_early_adjustment: bool,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "One of ends_on, which renews the rental from 60 days before its end, and has_no_end, only after the end passed. ends_on is after the current end; a vacation still has at most 90 days from the start. The rent does not change"
)]
pub struct ChangePropertyRentalEndBody {
    version: i64,
    #[schema(format = Date)]
    ends_on: Option<String>,
    #[serde(default)]
    has_no_end: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct PreviewPropertyRentalPenaltyBody {
    #[schema(format = Date)]
    ended_on: String,
    /// The whole penalty of the contract.
    agreed_penalty_cents: i64,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "ended_on is today or earlier, and never before the start. agreed_penalty_cents is the whole penalty of the contract, only before the end of a rental that has one. The penalty in proportion is a calculation kept in the history, and not a charge"
)]
pub struct EndPropertyRentalBody {
    version: i64,
    #[schema(format = Date)]
    ended_on: String,
    #[schema(max_length = 500)]
    reason: Option<String>,
    agreed_penalty_cents: Option<i64>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "is_removed: the customer was taken out of the list of customers, and their page does not open"
)]
struct PropertyRentalPartyDto {
    contact_id: Uuid,
    name: String,
    is_removed: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "terms is what was typed. monthly_fee_cents is the fee in money, and rent_minus_fee_cents the rent without it, null without a fee: both only to read, and never what the landlord receives, which depends on who pays the charges"
)]
struct PropertyRentalManagementDto {
    terms: PropertyRentalManagementTerms,
    monthly_fee_cents: Option<i64>,
    rent_minus_fee_cents: Option<i64>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "percentage is null when the rent was agreed")]
struct PropertyRentalAdjustmentDto {
    id: Uuid,
    old_rent_cents: i64,
    new_rent_cents: i64,
    percentage: Option<String>,
    #[schema(format = Date)]
    starts_on: String,
}

#[derive(Serialize, ToSchema)]
struct PropertyRentalEndingDto {
    #[schema(format = Date)]
    ended_on: String,
    reason: Option<String>,
    agreed_penalty_cents: Option<i64>,
    penalty_cents: Option<i64>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "until only comes with renewal: the last day for the tenant to ask for it in court. is_past: date has already gone by"
)]
struct PropertyRentalDateDto {
    kind: PropertyRentalNoticeKindDto,
    #[schema(format = Date)]
    date: String,
    #[schema(format = Date)]
    until: Option<String>,
    is_past: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "rent_cents is the one of today, and last_adjustment may only start later. removed_parties: how many people were anonymized. ends_on is null without an end, and term_started_on is the start, or the day after the previous end once renewed. notices are the ones that listPropertyRentalNotices gives for it. ending only comes with the state ended"
)]
struct PropertyRentalDto {
    id: Uuid,
    version: i64,
    state: PropertyRentalStateDto,
    kind: PropertyRentalKindDto,
    landlords: Vec<PropertyRentalPartyDto>,
    tenants: Vec<PropertyRentalPartyDto>,
    guarantors: Vec<PropertyRentalPartyDto>,
    removed_parties: i16,
    #[schema(format = Date)]
    starts_on: String,
    #[schema(format = Date)]
    term_started_on: String,
    #[schema(format = Date)]
    ends_on: Option<String>,
    rent_cents: i64,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    due_day: i16,
    guarantee: Option<PropertyRentalGuaranteeDto>,
    #[schema(format = Date)]
    guarantee_ends_on: Option<String>,
    adjustment_index: Option<String>,
    #[schema(format = Date)]
    next_adjustment_on: Option<String>,
    last_adjustment: Option<PropertyRentalAdjustmentDto>,
    management: Option<PropertyRentalManagementDto>,
    brokerage_cents: Option<i64>,
    ending: Option<PropertyRentalEndingDto>,
    notices: Vec<PropertyRentalDateDto>,
    can_correct: bool,
    can_adjust: bool,
    can_undo_adjustment: bool,
    can_renew: bool,
    can_go_on_without_end: bool,
    can_end: bool,
    can_undo_ending: bool,
    can_remove: bool,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalResponse {
    data: PropertyRentalDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "can_register: the person may register one now, which needs a property for rent, not removed, with an owner and without a rental in force"
)]
pub struct PropertyRentalListResponse {
    data: Vec<PropertyRentalDto>,
    meta: PageMeta,
    can_register: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Of the rental in force, which may still start: ends_on is null when it has no end. When is_rented is false there is none, and the rest is null"
)]
struct PropertyRentalSituationDto {
    is_rented: bool,
    #[schema(format = Date)]
    starts_on: Option<String>,
    #[schema(format = Date)]
    ends_on: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "has_penalty: false without an end, or from the end on, and then the rest is null. The months are decimal text with a dot, of the current term, with a part of a month counted in days over 30"
)]
struct PropertyRentalPenaltyDto {
    has_penalty: bool,
    penalty_cents: Option<i64>,
    #[schema(example = "18")]
    months_left: Option<String>,
    #[schema(example = "30")]
    total_months: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalPenaltyResponse {
    data: PropertyRentalPenaltyDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "fields only with corrected, and never with their values. adjustment with adjusted and adjustment_undone. ends_on with renewed, ended_on and penalty_cents with ended. changed_by is null when the person left the account"
)]
struct PropertyRentalChangeDto {
    kind: PropertyRentalEventKindDto,
    fields: Vec<PropertyRentalFieldDto>,
    adjustment: Option<PropertyRentalAdjustmentDto>,
    #[schema(format = Date)]
    ends_on: Option<String>,
    #[schema(format = Date)]
    ended_on: Option<String>,
    penalty_cents: Option<i64>,
    changed_by: Option<PropertyAuthorDto>,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalChangeListResponse {
    data: Vec<PropertyRentalChangeDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
struct PropertyRentalNoticeDto {
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    title: String,
    rental_id: Uuid,
    /// For the dismissal of the renewal.
    rental_version: i64,
    notice: PropertyRentalDateDto,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalNoticeListResponse {
    data: Vec<PropertyRentalNoticeDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "roles: the ones of this customer. Nothing about the other parties. ended_on is null while it is in force"
)]
struct ContactRentalDto {
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    title: String,
    is_property_removed: bool,
    rental_id: Uuid,
    roles: Vec<PropertyRentalRoleDto>,
    state: PropertyRentalStateDto,
    #[schema(format = Date)]
    starts_on: String,
    #[schema(format = Date)]
    ends_on: Option<String>,
    #[schema(format = Date)]
    ended_on: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ContactRentalListResponse {
    data: Vec<ContactRentalDto>,
    meta: PageMeta,
}
