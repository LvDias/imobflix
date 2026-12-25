use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::infra::http::options::{
    PropertyRentReceiverDto, PropertyRentalChargePayerDto, PropertyRentalChargedMonthDto,
    PropertyRentalDeductionReasonDto, PropertyRentalMonthFeeKindDto,
    PropertyRentalMonthRecordKindDto, PropertyRentalMonthSituationDto,
};
use crate::infra::http::property::dto::PropertyAuthorDto;

#[derive(Serialize, ToSchema)]
#[schema(
    description = "is_on: false until somebody turns it on. first_month is the chosen one or, while it is off, the one to propose; earliest_month and latest_month are the first and the last that may be chosen. charged_month is null while it is off, and with is_charged_month_fixed, which is true while the rental has any record not removed, it cannot change. condominium_fee and property_tax say who pays each one, null while nobody chose; each one is required when its has_ is true. is_managed: false once the person no longer manages the rental, when there are no new months. has_removed_party: somebody of the rental was anonymized, and nothing more is recorded. brokerage_missing_cents is what is missing of the brokerage in the whole rental, null without one in the contract. can_change: whether this person may send it now"
)]
struct PropertyRentalMonthControlDto {
    rental_version: i64,
    is_on: bool,
    is_managed: bool,
    has_removed_party: bool,
    can_change: bool,
    #[schema(required)]
    rent_receiver: Option<PropertyRentReceiverDto>,
    #[schema(example = "2027-01")]
    first_month: String,
    #[schema(example = "2027-01")]
    earliest_month: String,
    #[schema(example = "2027-01")]
    latest_month: String,
    #[schema(required)]
    charged_month: Option<PropertyRentalChargedMonthDto>,
    is_charged_month_fixed: bool,
    has_condominium_fee: bool,
    #[schema(required)]
    condominium_fee: Option<PropertyRentalChargePayerDto>,
    has_property_tax: bool,
    #[schema(required)]
    property_tax: Option<PropertyRentalChargePayerDto>,
    #[schema(required)]
    brokerage_missing_cents: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalMonthControlResponse {
    data: PropertyRentalMonthControlDto,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Every choice, also the ones that do not change. first_month: never before the month of the start, at most 120 months before the current one, and never after the oldest month already stored. condominium_fee and property_tax are required when the contract has the amount, and refused without it"
)]
pub struct SetPropertyRentalMonthControlBody {
    rental_version: i64,
    #[schema(example = "2027-01")]
    first_month: String,
    charged_month: PropertyRentalChargedMonthDto,
    condominium_fee: Option<PropertyRentalChargePayerDto>,
    property_tax: Option<PropertyRentalChargePayerDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "month is the calendar month in which the property was used. version is 0 while nothing was recorded in it. total_cents is what the tenant owes. missing_cents is 0 in a dismissed month. days_late counts from the due date and is 0 until it is late: one due on a weekend waits for the Monday. to_transfer_cents, transfer_on and advanced_cents only with the receiver broker, and transfer_on only with something to transfer and a day in the contract. fee_to_receive_cents only with the receiver landlord: the part already earned and not received yet. excess_cents is what was paid above the month and not returned yet"
)]
struct PropertyRentalMonthDto {
    #[schema(example = "2027-01")]
    month: String,
    version: i64,
    situation: PropertyRentalMonthSituationDto,
    rent_receiver: PropertyRentReceiverDto,
    total_cents: i64,
    #[schema(format = Date)]
    due_on: String,
    days_late: i64,
    missing_cents: i64,
    excess_cents: i64,
    to_transfer_cents: i64,
    #[schema(format = Date)]
    transfer_on: Option<String>,
    advanced_cents: i64,
    fee_to_receive_cents: i64,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalMonthListResponse {
    data: Vec<PropertyRentalMonthDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "condominium_fee_cents and property_tax_cents are null when they do not come with the rent"
)]
struct PropertyRentalMonthAmountsDto {
    rent_cents: i64,
    #[schema(required)]
    condominium_fee_cents: Option<i64>,
    #[schema(required)]
    property_tax_cents: Option<i64>,
    fee_cents: i64,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "rent_cents is the rent of a whole month in those days")]
struct PropertyRentalMonthPartDto {
    days: i64,
    days_of_month: i64,
    rent_cents: i64,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalMonthAmountDto {
    Rent,
    CondominiumFee,
    PropertyTax,
    Fee,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "What the month would be by the contract of today. differing: the amounts that are not the ones of the month, never empty. With rent_cents at 0 the month would not exist"
)]
struct PropertyRentalMonthByContractDto {
    amounts: PropertyRentalMonthAmountsDto,
    total_cents: i64,
    differing: Vec<PropertyRentalMonthAmountDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "A landlord of the rental of today, and what this month passed on to them")]
struct PropertyRentalMonthLandlordDto {
    contact_id: Uuid,
    name: String,
    transferred_cents: i64,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "missing_cents is of the whole rental, and fits_cents what may be recorded in this month"
)]
struct PropertyRentalMonthBrokerageDto {
    missing_cents: i64,
    fits_cents: i64,
}

/// What this person may do in the month now.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalMonthActionDto {
    Receipt,
    Return,
    Deduction,
    Transfer,
    Fee,
    ChangeAmounts,
    UseContractAmounts,
    Dismiss,
    UndoDismissal,
    RemoveRecord,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "parts: only while the rent is the one of the contract and the month is not whole, or has an adjustment. received_cents is all that the tenant paid, without late_charges_cents and without taking off returned_cents. earned_fee_cents follows what was paid until now. received_fee_cents only of the administration. contract_fee_cents is the fee that the contract gives over the amounts that the month has now, to propose when they change. by_contract is null while the contract gives the same amounts. landlords is empty with the receiver landlord. brokerage is null when nothing of it is missing"
)]
struct PropertyRentalMonthDetailDto {
    #[serde(flatten)]
    summary: PropertyRentalMonthDto,
    rental_version: i64,
    amounts: PropertyRentalMonthAmountsDto,
    contract_fee_cents: i64,
    parts: Vec<PropertyRentalMonthPartDto>,
    received_cents: i64,
    late_charges_cents: i64,
    returned_cents: i64,
    earned_fee_cents: i64,
    received_fee_cents: i64,
    deducted_cents: i64,
    transferred_cents: i64,
    #[schema(required)]
    by_contract: Option<PropertyRentalMonthByContractDto>,
    landlords: Vec<PropertyRentalMonthLandlordDto>,
    #[schema(required)]
    brokerage: Option<PropertyRentalMonthBrokerageDto>,
    actions: Vec<PropertyRentalMonthActionDto>,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalMonthResponse {
    data: PropertyRentalMonthDetailDto,
}

/// What a line of the history of the month says.
#[derive(Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
enum PropertyRentalMonthChangeContentDto {
    /// `landlord_name` only with the kind transfer, null when it was removed or the person was anonymized. `reason` only with deduction and `fee_kind` only with fee.
    Record {
        version: i64,
        kind: PropertyRentalMonthRecordKindDto,
        #[schema(format = Date)]
        on: String,
        amount_cents: i64,
        late_charges_cents: i64,
        landlord_name: Option<String>,
        reason: Option<PropertyRentalDeductionReasonDto>,
        fee_kind: Option<PropertyRentalMonthFeeKindDto>,
        is_removed: bool,
    },
    AmountsChanged {
        before: PropertyRentalMonthAmountsDto,
        after: PropertyRentalMonthAmountsDto,
    },
    Dismissed,
    DismissalUndone,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "changed_by is who recorded or changed it, null when the person left the account"
)]
struct PropertyRentalMonthChangeDto {
    id: Uuid,
    content: PropertyRentalMonthChangeContentDto,
    #[schema(required)]
    changed_by: Option<PropertyAuthorDto>,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalMonthChangeListResponse {
    data: Vec<PropertyRentalMonthChangeDto>,
    meta: PageMeta,
}

/// Every kind has the day, which is today or earlier, and an amount above zero. A field of another kind is refused.
#[derive(Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum PropertyRentalMonthRecordBody {
    /// Up to what is missing. Zero only with late charges, also in a month already paid.
    Receipt {
        #[schema(format = Date)]
        on: String,
        amount_cents: i64,
        #[serde(default)]
        late_charges_cents: i64,
    },
    /// To the tenant, up to what was paid in excess.
    Return {
        #[schema(format = Date)]
        on: String,
        amount_cents: i64,
    },
    /// Only with the receiver broker. Above what there is to transfer it needs `confirms_advance`. The brokerage never passes `fits_cents`.
    Deduction {
        #[schema(format = Date)]
        on: String,
        amount_cents: i64,
        reason: PropertyRentalDeductionReasonDto,
        #[serde(default)]
        confirms_advance: bool,
    },
    /// Only with the receiver broker, to a landlord of the rental of today. Above what there is to transfer it needs `confirms_advance`.
    Transfer {
        #[schema(format = Date)]
        on: String,
        amount_cents: i64,
        contact_id: Uuid,
        #[serde(default)]
        confirms_advance: bool,
    },
    /// Only with the receiver landlord, up to what there is to receive of its kind.
    Fee {
        #[schema(format = Date)]
        on: String,
        amount_cents: i64,
        fee_kind: PropertyRentalMonthFeeKindDto,
    },
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "month_version is 0 while nothing was recorded in the month. The same action_id again, from the same person and in the same month and kind, gives the month as it is and records nothing"
)]
pub struct RecordPropertyRentalMonthBody {
    action_id: Uuid,
    rental_version: i64,
    month_version: i64,
    record: PropertyRentalMonthRecordBody,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PropertyRentalMonthVersionsQuery {
    pub rental_version: i64,
    pub month_version: i64,
}

#[derive(Deserialize, ToSchema)]
pub struct DismissPropertyRentalMonthBody {
    rental_version: i64,
    month_version: i64,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Only of this month, and never the contract. rent_cents above zero, and fee_cents up to it. condominium_fee_cents and property_tax_cents only when the month has them. confirms_excess: required when the total goes below what was already paid"
)]
pub struct ChangePropertyRentalMonthAmountsBody {
    /// Repeating it gives the month as it is and changes nothing.
    action_id: Uuid,
    rental_version: i64,
    month_version: i64,
    rent_cents: i64,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    fee_cents: i64,
    #[serde(default)]
    confirms_excess: bool,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The four amounts of by_contract, as the page showed them. 409 when the contract gives others by now"
)]
pub struct UsePropertyRentalContractAmountsBody {
    /// Repeating it gives the month as it is and changes nothing.
    action_id: Uuid,
    rental_version: i64,
    month_version: i64,
    rent_cents: i64,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    fee_cents: i64,
}

/// `late` and `to_transfer` are of every month, and not only of the one of `due_month`.
#[derive(Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalMonthFilterDto {
    #[default]
    All,
    Late,
    ToTransfer,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListAccountRentalMonthsQuery {
    /// The month in which they are due, as 2027-02. The current one without it.
    pub due_month: Option<String>,
    #[serde(default)]
    #[param(inline)]
    filter: PropertyRentalMonthFilterDto,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AccountRentalMonthSummaryQuery {
    /// As 2027-02. The current one without it.
    pub due_month: Option<String>,
}

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalMonthNoticeKindDto {
    Late,
    Transfer,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListPropertyRentalMonthNoticesQuery {
    /// `transfer` from the day of the transfer on, and never without one in the contract.
    #[param(inline)]
    kind: PropertyRentalMonthNoticeKindDto,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "Never the name of a person")]
struct AccountRentalMonthDto {
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    title: String,
    rental_id: Uuid,
    month: PropertyRentalMonthDto,
}

#[derive(Serialize, ToSchema)]
pub struct AccountRentalMonthListResponse {
    data: Vec<AccountRentalMonthDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
struct AccountRentalMonthCountsDto {
    all: i64,
    late: i64,
    to_transfer: i64,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "to_receive_cents is of due_month, and the others of every month. Of a rental with the receiver landlord, to_receive_cents and late_cents have only the fee. to_transfer_cents is the money received and not transferred yet, never reduced by advanced_cents, and null when no rental passes through the broker. excess_cents was paid by tenants above their months. counts: how many months each filter has. last_due_month is the last one that has months"
)]
struct AccountRentalMonthSummaryDto {
    #[schema(example = "2027-02")]
    due_month: String,
    #[schema(example = "2027-03")]
    last_due_month: String,
    to_receive_cents: i64,
    late_cents: i64,
    #[schema(required)]
    to_transfer_cents: Option<i64>,
    advanced_cents: i64,
    excess_cents: i64,
    counts: AccountRentalMonthCountsDto,
}

#[derive(Serialize, ToSchema)]
pub struct AccountRentalMonthSummaryResponse {
    data: AccountRentalMonthSummaryDto,
}

/// `month_changed`: the contract or the month is not the one of the page; read it again. `person_erased`: somebody of the rental was anonymized. `receipt_returned`: the excess would be less than what was already returned. `has_records`: the month, or the rental, has a record not removed.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyRentalMonthRefusalDto {
    MonthChanged,
    PersonErased,
    ReceiptReturned,
    HasRecords,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "reason only says which of the refusals of a month it is; every other 409 has the usual shape, without it"
)]
struct PropertyRentalMonthErrorDetail {
    #[schema(example = "refused")]
    code: &'static str,
    message: String,
    field: Option<String>,
    #[schema(required = false)]
    reason: PropertyRentalMonthRefusalDto,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalMonthErrorBody {
    error: PropertyRentalMonthErrorDetail,
}
