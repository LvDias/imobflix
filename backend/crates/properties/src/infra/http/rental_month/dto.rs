use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, UseCaseError};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::ports::OwnerContact;
use crate::application::repositories::traits::{MonthHistoryContent, MonthHistoryLine};
use crate::application::usecases::rental_month::change::ChangeMonthRequest;
use crate::application::usecases::rental_month::get::MonthView;
use crate::application::usecases::rental_month::get_control::MonthControlView;
use crate::application::usecases::rental_month::list::ListMonthsResponse;
use crate::application::usecases::rental_month::list_changes::ListMonthChangesResponse;
use crate::application::usecases::rental_month::list_of_account::{
    AccountMonth, AccountMonthsFilter, ListAccountMonthsResponse,
};
use crate::application::usecases::rental_month::set_control::SetMonthControlRequest;
use crate::application::usecases::rental_month::sum_account::SumAccountMonthsResponse;
use crate::enterprise::entities::{
    MonthAction, MonthAmounts, MonthChange, MonthControl, MonthMove, MonthPart, MonthPick,
    MonthRefusal, MonthSheet, MonthSituation, Receipt, RentalMonth, days_late,
};
use crate::infra::http::authorization::dto::date;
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
    /// The ones that payers_from and, in the correction of the rental, amounts_from take, the oldest first.
    #[schema(example = json!(["2027-01", "2027-02"]))]
    months_to_change_from: Vec<String>,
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

impl From<MonthControlView> for PropertyRentalMonthControlResponse {
    fn from(view: MonthControlView) -> Self {
        let record = view.rental.record();
        let terms = &record.terms;
        let control = view.ledger.as_ref().map(|ledger| &ledger.control);
        let paid_cents = view
            .ledger
            .as_ref()
            .map_or(0, |ledger| ledger.brokerage_paid_cents);
        let [earliest, latest] = view.bounds.map(|month| month.to_string());
        let [has_condominium_fee, has_property_tax] =
            [terms.condominium_fee_cents, terms.property_tax_cents].map(|cents| cents.is_some());
        // The choice of an amount that left the contract would be refused back.
        let condominium_fee = control.and_then(|control| control.condominium_fee);
        let property_tax = control.and_then(|control| control.property_tax);
        Self {
            data: PropertyRentalMonthControlDto {
                rental_version: record.version,
                is_on: control.is_some(),
                is_managed: terms.management.is_some(),
                has_removed_party: record.anonymized_parties > 0,
                can_change: view.can_change,
                rent_receiver: terms
                    .management
                    .as_ref()
                    .map(|one| one.rent_receiver.into()),
                first_month: view.first_month.to_string(),
                earliest_month: earliest,
                latest_month: latest,
                charged_month: control.map(|control| control.charged_month.into()),
                is_charged_month_fixed: view.ledger.is_some_and(|ledger| ledger.has_records),
                has_condominium_fee,
                months_to_change_from: view
                    .months_to_change_from
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
                condominium_fee: condominium_fee
                    .filter(|_| has_condominium_fee)
                    .map(Into::into),
                has_property_tax,
                property_tax: property_tax.filter(|_| has_property_tax).map(Into::into),
                brokerage_missing_cents: terms
                    .brokerage_cents
                    .map(|total| (total - paid_cents).max(0)),
            },
        }
    }
}

pub fn chosen_month(
    field: &str,
    value: Option<String>,
) -> Result<Option<RentalMonth>, UseCaseError> {
    let parsed = |value: String| {
        RentalMonth::parse(&value).ok_or_else(|| UseCaseError::validation(field, "Informe o mês."))
    };
    value.map(parsed).transpose()
}

/// Before and after: the total that the tenant owes, and the fee.
#[derive(Serialize, ToSchema)]
struct PropertyRentalMonthMoveDto {
    #[schema(example = "2027-01")]
    month: String,
    old_total_cents: i64,
    new_total_cents: i64,
    old_fee_cents: i64,
    new_fee_cents: i64,
}

#[derive(Serialize, ToSchema)]
struct PropertyRentalMonthMovesDto {
    /// The oldest first. Only months without a record, and only the ones that change.
    months: Vec<PropertyRentalMonthMoveDto>,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalMonthMovesResponse {
    data: PropertyRentalMonthMovesDto,
}

impl From<Vec<MonthMove>> for PropertyRentalMonthMovesResponse {
    fn from(moves: Vec<MonthMove>) -> Self {
        let months = moves.into_iter().map(|one| PropertyRentalMonthMoveDto {
            month: one.month.to_string(),
            old_total_cents: one.before.total_cents(),
            new_total_cents: one.after.total_cents(),
            old_fee_cents: one.before.fee_cents,
            new_fee_cents: one.after.fee_cents,
        });
        Self {
            data: PropertyRentalMonthMovesDto {
                months: months.collect(),
            },
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Every choice, also the ones that do not change. first_month: never before the month of the start, at most 120 months before the current one, and never after the oldest month already stored. condominium_fee and property_tax are required when the contract has the amount, and refused without it. payers_from is the month that a change in them counts from, one of months_to_change_from, and the current one when empty: the months before it stay as they are"
)]
pub struct SetPropertyRentalMonthControlBody {
    rental_version: i64,
    #[schema(example = "2027-01")]
    first_month: String,
    charged_month: PropertyRentalChargedMonthDto,
    condominium_fee: Option<PropertyRentalChargePayerDto>,
    property_tax: Option<PropertyRentalChargePayerDto>,
    #[schema(example = "2027-02")]
    payers_from: Option<String>,
}

impl SetPropertyRentalMonthControlBody {
    pub fn into_request(
        self,
        (property_id, rental_id): (Uuid, Uuid),
    ) -> Result<SetMonthControlRequest, UseCaseError> {
        let first_month = RentalMonth::parse(&self.first_month)
            .ok_or_else(|| UseCaseError::validation("first_month", "Informe o mês."))?;
        Ok(SetMonthControlRequest {
            payers_from: chosen_month("payers_from", self.payers_from)?,
            property_id,
            rental_id,
            rental_version: self.rental_version,
            control: MonthControl {
                first_month,
                charged_month: self.charged_month.into(),
                condominium_fee: self.condominium_fee.map(Into::into),
                property_tax: self.property_tax.map(Into::into),
                earlier: vec![],
            },
        })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "month is the calendar month in which the property was used. version is 0 while nothing was recorded in it. total_cents is what the tenant owes. missing_cents is 0 in a dismissed month. days_late counts from the due date and is 0 until it is late: one due on a weekend waits for the Monday. late_cents is what this month puts in the late_cents of the summary, and 0 until it is late: with the receiver landlord only the fee not received yet, and while is_to_check only what the contract still asks. to_transfer_cents, transfer_on and advanced_cents only with the receiver broker, and transfer_on only with something to transfer and a day in the contract. fee_to_receive_cents only with the receiver landlord: the part already earned and not received yet. excess_cents is what was paid above the month and not returned yet. is_to_check: the rental ended and the contract asks less than the amounts of this month, until somebody uses the ones of the contract or changes them; it is then late only while something is missing also by the contract, and the other amounts here are still the ones of the month"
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
    late_cents: i64,
    missing_cents: i64,
    excess_cents: i64,
    to_transfer_cents: i64,
    #[schema(format = Date)]
    transfer_on: Option<String>,
    advanced_cents: i64,
    fee_to_receive_cents: i64,
    is_to_check: bool,
}

impl PropertyRentalMonthDto {
    fn new(sheet: &MonthSheet, today: Date) -> Self {
        let (account, balance) = (&sheet.account, sheet.account.balance());
        let situation = sheet.situation(today);
        let is_late = situation == MonthSituation::Late;
        let transfer_on = account.next_transfer_on(sheet.due_on, sheet.transfer_day);
        Self {
            month: sheet.month.to_string(),
            version: sheet.version,
            situation: situation.into(),
            rent_receiver: account.rent_receiver.into(),
            total_cents: account.amounts.total_cents(),
            due_on: sheet.due_on.to_string(),
            days_late: if is_late {
                days_late(sheet.due_on, today)
            } else {
                0
            },
            late_cents: sheet.late_cents(today),
            missing_cents: balance.missing_cents,
            excess_cents: balance.excess_cents,
            to_transfer_cents: balance.to_transfer_cents,
            transfer_on: transfer_on.map(|day| day.to_string()),
            advanced_cents: balance.advanced_cents,
            fee_to_receive_cents: balance.fee_to_receive_cents,
            is_to_check: sheet.is_to_check(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalMonthListResponse {
    data: Vec<PropertyRentalMonthDto>,
    meta: PageMeta,
}

impl From<ListMonthsResponse> for PropertyRentalMonthListResponse {
    fn from(listed: ListMonthsResponse) -> Self {
        let dto = |sheet: &MonthSheet| PropertyRentalMonthDto::new(sheet, listed.today);
        Self {
            data: listed.data.iter().map(dto).collect(),
            meta: listed.meta,
        }
    }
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

impl From<&MonthAmounts> for PropertyRentalMonthAmountsDto {
    fn from(amounts: &MonthAmounts) -> Self {
        Self {
            rent_cents: amounts.rent_cents,
            condominium_fee_cents: amounts.condominium_fee_cents,
            property_tax_cents: amounts.property_tax_cents,
            fee_cents: amounts.fee_cents,
        }
    }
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

impl PropertyRentalMonthByContractDto {
    fn new(month: &MonthAmounts, contract: &MonthAmounts) -> Self {
        let differing = [
            (
                PropertyRentalMonthAmountDto::Rent,
                month.rent_cents != contract.rent_cents,
            ),
            (
                PropertyRentalMonthAmountDto::CondominiumFee,
                month.condominium_fee_cents != contract.condominium_fee_cents,
            ),
            (
                PropertyRentalMonthAmountDto::PropertyTax,
                month.property_tax_cents != contract.property_tax_cents,
            ),
            (
                PropertyRentalMonthAmountDto::Fee,
                month.fee_cents != contract.fee_cents,
            ),
        ];
        Self {
            amounts: contract.into(),
            total_cents: contract.total_cents(),
            differing: differing
                .into_iter()
                .filter_map(|(amount, differs)| differs.then_some(amount))
                .collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Every landlord of the rental of today, and whoever left it and received a transfer of this month, with is_landlord false: nothing more is transferred to them. proposed_cents only for a landlord of today of a rental with the percentages, while they are turned on: what to transfer now, and all of them add up to to_transfer_cents. It is only to propose, and any other amount is taken"
)]
struct PropertyRentalMonthLandlordDto {
    contact_id: Uuid,
    name: String,
    is_landlord: bool,
    transferred_cents: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    proposed_cents: Option<i64>,
}

/// The `contact_type` of the customer.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum PropertyContactTypeDto {
    Person,
    Company,
}

#[derive(Serialize, ToSchema)]
struct PropertyRentalMonthLateTenantDto {
    contact_id: Uuid,
    contact_type: PropertyContactTypeDto,
    name: String,
    whatsapp: String,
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

impl From<MonthAction> for PropertyRentalMonthActionDto {
    fn from(action: MonthAction) -> Self {
        match action {
            MonthAction::Receipt => Self::Receipt,
            MonthAction::Return => Self::Return,
            MonthAction::Transfer => Self::Transfer,
            MonthAction::Deduction => Self::Deduction,
            MonthAction::Fee => Self::Fee,
            MonthAction::ChangeAmounts => Self::ChangeAmounts,
            MonthAction::UseContractAmounts => Self::UseContractAmounts,
            MonthAction::Dismiss => Self::Dismiss,
            MonthAction::UndoDismissal => Self::UndoDismissal,
            MonthAction::RemoveRecord => Self::RemoveRecord,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "parts: only while the rent is the one of the contract and the month is not whole, or has an adjustment. received_cents is all that the tenant paid, without late_charges_cents and without taking off returned_cents. earned_fee_cents follows what was paid until now. received_fee_cents only of the administration. contract_fee_cents is the fee that the contract gives over the amounts that the month has now, to propose when they change. by_contract is null while the contract gives the same amounts. landlords is empty with the receiver landlord, and nobody who was anonymized is in it. have_shares_changed, left out when false: the percentages of the landlords changed after a transfer of this month, so nothing is proposed for each one. late_tenants is who to write to about the rent, only while the month is late and the receiver is the broker, and null otherwise or when there is nobody: a tenant that the person may not open is left out, without saying so. brokerage is null when nothing of it is missing. actions has only remove_record, or nothing, after somebody of the rental or the only owner of the property was anonymized"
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
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    have_shares_changed: bool,
    #[schema(required)]
    late_tenants: Option<Vec<PropertyRentalMonthLateTenantDto>>,
    #[schema(required)]
    brokerage: Option<PropertyRentalMonthBrokerageDto>,
    actions: Vec<PropertyRentalMonthActionDto>,
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalMonthResponse {
    data: PropertyRentalMonthDetailDto,
}

impl From<MonthView> for PropertyRentalMonthResponse {
    fn from(view: MonthView) -> Self {
        let (sheet, rental, ledger) = (&view.sheet, &view.rental, &view.ledger);
        let (account, amounts) = (&sheet.account, &sheet.account.amounts);
        let (records, balance) = (&account.records, account.balance());
        let received = records.receipts.iter();
        let part = |part: MonthPart| PropertyRentalMonthPartDto {
            days: part.days,
            days_of_month: sheet.month.days_count(),
            rent_cents: part.rent_cents,
        };
        let landlord_ids = &rental.record().terms.landlord_ids;
        let landlord = |contact: OwnerContact| PropertyRentalMonthLandlordDto {
            is_landlord: landlord_ids.contains(&contact.id),
            transferred_cents: records
                .transfers
                .iter()
                .filter_map(|(id, cents)| (*id == contact.id).then_some(cents))
                .sum(),
            proposed_cents: view.proposed.get(&contact.id).copied(),
            contact_id: contact.id,
            name: contact.name,
        };
        let late_tenant = |contact: OwnerContact| PropertyRentalMonthLateTenantDto {
            contact_id: contact.id,
            contact_type: match contact.is_company {
                true => PropertyContactTypeDto::Company,
                false => PropertyContactTypeDto::Person,
            },
            name: contact.name,
            whatsapp: contact.whatsapp,
        };
        let late_tenants: Vec<_> = view.late_tenants.into_iter().map(late_tenant).collect();
        let by_contract = sheet.by_contract(rental, &ledger.control);
        let brokerage = ledger.brokerage(rental, account);
        Self {
            data: PropertyRentalMonthDetailDto {
                summary: PropertyRentalMonthDto::new(sheet, view.today),
                rental_version: rental.record().version,
                amounts: amounts.into(),
                contract_fee_cents: amounts.fee_by_contract(rental, &ledger.control, sheet.month),
                parts: sheet
                    .parts(rental, &ledger.control)
                    .into_iter()
                    .map(part)
                    .collect(),
                received_cents: received.clone().map(|one| one.amount_cents).sum(),
                late_charges_cents: received.map(|one| one.late_charges_cents).sum(),
                returned_cents: records.returned_cents,
                earned_fee_cents: balance.earned_fee_cents,
                received_fee_cents: records.administration_fee_cents,
                deducted_cents: records.deducted_cents,
                transferred_cents: records.transferred_cents,
                by_contract: by_contract
                    .map(|contract| PropertyRentalMonthByContractDto::new(amounts, &contract)),
                landlords: view.landlords.into_iter().map(landlord).collect(),
                have_shares_changed: view.have_shares_changed,
                late_tenants: (!late_tenants.is_empty()).then_some(late_tenants),
                brokerage: brokerage
                    .filter(|[missing_cents, _]| *missing_cents > 0)
                    .map(
                        |[missing_cents, fits_cents]| PropertyRentalMonthBrokerageDto {
                            missing_cents,
                            fits_cents,
                        },
                    ),
                actions: view.actions.into_iter().map(Into::into).collect(),
            },
        }
    }
}

/// What a line of the history of the month says.
#[derive(Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
enum PropertyRentalMonthChangeContentDto {
    /// `landlord_name` only with the kind transfer, null when it was removed or the person was anonymized. `reason` only with deduction and `fee_kind` only with fee.
    Record {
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
    description = "changed_by is who recorded or changed it, null when the person left the account, or when it was before the property arrived"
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

impl From<ListMonthChangesResponse> for PropertyRentalMonthChangeListResponse {
    fn from(listed: ListMonthChangesResponse) -> Self {
        let content = |content: MonthHistoryContent| match content {
            MonthHistoryContent::Record {
                kind,
                happened_on,
                amount_cents,
                late_charges_cents,
                contact_id,
                reason,
                fee_kind,
                is_removed,
            } => PropertyRentalMonthChangeContentDto::Record {
                kind: kind.into(),
                on: happened_on.to_string(),
                amount_cents,
                late_charges_cents,
                landlord_name: contact_id.and_then(|id| listed.landlords.get(&id).cloned()),
                reason: reason.map(Into::into),
                fee_kind: fee_kind.map(Into::into),
                is_removed,
            },
            MonthHistoryContent::AmountsChanged([before, after]) => {
                PropertyRentalMonthChangeContentDto::AmountsChanged {
                    before: (&before).into(),
                    after: (&after).into(),
                }
            }
            MonthHistoryContent::Dismissed => PropertyRentalMonthChangeContentDto::Dismissed,
            MonthHistoryContent::DismissalUndone => {
                PropertyRentalMonthChangeContentDto::DismissalUndone
            }
        };
        let dto = |line: MonthHistoryLine| PropertyRentalMonthChangeDto {
            id: line.id,
            content: content(line.content),
            changed_by: (line.member_id)
                .and_then(|id| listed.authors.get(&id))
                .map(|name| PropertyAuthorDto { name: name.clone() }),
            changed_at: line.occurred_at,
        };
        Self {
            data: listed.data.into_iter().map(dto).collect(),
            meta: listed.meta,
        }
    }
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

impl RecordPropertyRentalMonthBody {
    pub fn into_request(self, ids: MonthIds) -> Result<ChangeMonthRequest, UseCaseError> {
        let change = match self.record {
            PropertyRentalMonthRecordBody::Receipt {
                on,
                amount_cents,
                late_charges_cents,
            } => MonthChange::Receipt(Receipt {
                id: Uuid::now_v7(),
                received_on: date("on", &on)?,
                amount_cents,
                late_charges_cents,
            }),
            PropertyRentalMonthRecordBody::Return { on, amount_cents } => MonthChange::Return {
                returned_on: date("on", &on)?,
                amount_cents,
            },
            PropertyRentalMonthRecordBody::Transfer {
                on,
                amount_cents,
                contact_id,
                confirms_advance,
            } => MonthChange::Transfer {
                transferred_on: date("on", &on)?,
                amount_cents,
                contact_id,
                confirms_advance,
            },
            PropertyRentalMonthRecordBody::Deduction {
                on,
                amount_cents,
                reason,
                confirms_advance,
            } => MonthChange::Deduction {
                deducted_on: date("on", &on)?,
                amount_cents,
                reason: reason.into(),
                confirms_advance,
            },
            PropertyRentalMonthRecordBody::Fee {
                on,
                amount_cents,
                fee_kind,
            } => MonthChange::Fee {
                received_on: date("on", &on)?,
                amount_cents,
                kind: fee_kind.into(),
            },
        };
        let versions = (self.rental_version, self.month_version);
        Ok(request(ids, versions, Some(self.action_id), change))
    }
}

pub type MonthIds = (Uuid, Uuid, RentalMonth);

fn request(
    (property_id, rental_id, month): MonthIds,
    (rental_version, month_version): (i64, i64),
    action_id: Option<Uuid>,
    change: MonthChange,
) -> ChangeMonthRequest {
    ChangeMonthRequest {
        property_id,
        rental_id,
        month,
        rental_version,
        month_version,
        action_id,
        change,
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PropertyRentalMonthVersionsQuery {
    rental_version: i64,
    month_version: i64,
}

impl PropertyRentalMonthVersionsQuery {
    pub fn into_request(self, ids: MonthIds, change: MonthChange) -> ChangeMonthRequest {
        request(ids, (self.rental_version, self.month_version), None, change)
    }
}

#[derive(Deserialize, ToSchema)]
pub struct DismissPropertyRentalMonthBody {
    rental_version: i64,
    month_version: i64,
}

impl DismissPropertyRentalMonthBody {
    pub fn into_request(self, ids: MonthIds) -> ChangeMonthRequest {
        let versions = (self.rental_version, self.month_version);
        request(ids, versions, None, MonthChange::Dismissal)
    }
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

impl ChangePropertyRentalMonthAmountsBody {
    pub fn into_request(self, ids: MonthIds) -> ChangeMonthRequest {
        let change = MonthChange::Amounts {
            amounts: MonthAmounts {
                rent_cents: self.rent_cents,
                condominium_fee_cents: self.condominium_fee_cents,
                property_tax_cents: self.property_tax_cents,
                fee_cents: self.fee_cents,
            },
            confirms_excess: self.confirms_excess,
        };
        let versions = (self.rental_version, self.month_version);
        request(ids, versions, Some(self.action_id), change)
    }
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

impl UsePropertyRentalContractAmountsBody {
    pub fn into_request(self, ids: MonthIds) -> ChangeMonthRequest {
        let change = MonthChange::ContractAmounts(MonthAmounts {
            rent_cents: self.rent_cents,
            condominium_fee_cents: self.condominium_fee_cents,
            property_tax_cents: self.property_tax_cents,
            fee_cents: self.fee_cents,
        });
        let versions = (self.rental_version, self.month_version);
        request(ids, versions, Some(self.action_id), change)
    }
}

/// Only `all` is of the month of `due_month`: the others are of every month. `fee_to_receive`: the tenant paid the landlord, and the fee already earned was not all received. `to_check`: `is_to_check` is true.
#[derive(Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PropertyRentalMonthFilterDto {
    #[default]
    All,
    Late,
    ToTransfer,
    FeeToReceive,
    ToCheck,
}

impl PropertyRentalMonthFilterDto {
    pub fn with(self, due_month: Option<RentalMonth>) -> AccountMonthsFilter {
        match self {
            Self::All => AccountMonthsFilter::DueIn(due_month),
            Self::Late => AccountMonthsFilter::Every(MonthPick::Late),
            Self::ToTransfer => AccountMonthsFilter::Every(MonthPick::ToTransfer),
            Self::FeeToReceive => AccountMonthsFilter::Every(MonthPick::FeeToReceive),
            Self::ToCheck => AccountMonthsFilter::Every(MonthPick::ToCheck),
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListAccountRentalMonthsQuery {
    /// The month in which they are due, as 2027-02. The current one without it.
    pub due_month: Option<String>,
    #[serde(default)]
    #[param(inline)]
    pub filter: PropertyRentalMonthFilterDto,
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
pub enum PropertyRentalMonthNoticeKindDto {
    Late,
    Transfer,
}

impl From<PropertyRentalMonthNoticeKindDto> for AccountMonthsFilter {
    fn from(kind: PropertyRentalMonthNoticeKindDto) -> Self {
        Self::Every(match kind {
            PropertyRentalMonthNoticeKindDto::Late => MonthPick::LateNotice,
            PropertyRentalMonthNoticeKindDto::Transfer => MonthPick::TransferNotice,
        })
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListPropertyRentalMonthNoticesQuery {
    /// `transfer` from the day of the transfer on, and never without one in the contract.
    #[param(inline)]
    pub kind: PropertyRentalMonthNoticeKindDto,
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

impl From<ListAccountMonthsResponse> for AccountRentalMonthListResponse {
    fn from(listed: ListAccountMonthsResponse) -> Self {
        let dto = |one: AccountMonth| AccountRentalMonthDto {
            property_id: one.property.id,
            code: one.property.code,
            title: one.property.title,
            rental_id: one.rental_id,
            month: PropertyRentalMonthDto::new(&one.sheet, listed.today),
        };
        Self {
            data: listed.data.into_iter().map(dto).collect(),
            meta: listed.meta,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct AccountRentalMonthCountsDto {
    all: i64,
    late: i64,
    to_transfer: i64,
    fee_to_receive: i64,
    to_check: i64,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "to_receive_cents is of due_month, and the others of every month. Of a rental with the receiver landlord, to_receive_cents and late_cents have only the fee. to_transfer_cents is the money received and not transferred yet, never reduced by advanced_cents, and null when no rental passes through the broker. excess_cents was paid by tenants above their months, only where the rent passes through the broker. fee_to_receive_cents is the fee already earned and not received, only where the tenant pays the landlord, and null when no rental is like that; part of it may be of a late month, so it is never added to late_cents. Of a month with is_to_check, to_receive_cents and late_cents count only what is missing by the contract. counts: how many months each filter has. last_due_month is the last one that has months"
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
    #[schema(required)]
    fee_to_receive_cents: Option<i64>,
    counts: AccountRentalMonthCountsDto,
}

#[derive(Serialize, ToSchema)]
pub struct AccountRentalMonthSummaryResponse {
    data: AccountRentalMonthSummaryDto,
}

impl From<SumAccountMonthsResponse> for AccountRentalMonthSummaryResponse {
    fn from(summed: SumAccountMonthsResponse) -> Self {
        let sums = summed.sums;
        Self {
            data: AccountRentalMonthSummaryDto {
                due_month: summed.due_month.to_string(),
                last_due_month: sums.last_due_month.to_string(),
                to_receive_cents: sums.to_receive_cents,
                late_cents: sums.late_cents,
                to_transfer_cents: sums.to_transfer_cents,
                advanced_cents: sums.advanced_cents,
                excess_cents: sums.excess_cents,
                fee_to_receive_cents: sums.fee_to_receive_cents,
                counts: AccountRentalMonthCountsDto {
                    all: sums.due_count,
                    late: sums.late_count,
                    to_transfer: sums.to_transfer_count,
                    fee_to_receive: sums.fee_to_receive_count,
                    to_check: sums.to_check_count,
                },
            },
        }
    }
}

/// `month_changed`: the contract or the month is not the one of the page; read it again. `person_erased`: somebody of the rental was anonymized, and only removing a record still works. `receipt_returned`: the excess would be less than what was already returned. `has_records`: the month, or the rental, has a record not removed.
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

impl From<MonthRefusal> for PropertyRentalMonthErrorBody {
    fn from(refusal: MonthRefusal) -> Self {
        let refused = |message: &str| UseCaseError::Refused(message.into());
        let (reason, error) = match refusal {
            MonthRefusal::MonthChanged => (
                PropertyRentalMonthRefusalDto::MonthChanged,
                UseCaseError::Conflict("property rental month".into()),
            ),
            MonthRefusal::PersonErased => (
                PropertyRentalMonthRefusalDto::PersonErased,
                refused("Uma pessoa desta locação foi anonimizada, e nada mais é registrado nela."),
            ),
            MonthRefusal::ReceiptReturned => (
                PropertyRentalMonthRefusalDto::ReceiptReturned,
                refused(
                    "Parte deste valor já foi devolvida ao inquilino. Remova a devolução antes.",
                ),
            ),
            MonthRefusal::MonthHasRecords => (
                PropertyRentalMonthRefusalDto::HasRecords,
                refused("Este mês já tem registros. Remova os registros antes de dispensar."),
            ),
            MonthRefusal::HasRecords => (
                PropertyRentalMonthRefusalDto::HasRecords,
                refused(
                    "Já há registros nesta locação, então o mês que o vencimento cobra não muda mais.",
                ),
            ),
        };
        let error = error.body().error;
        Self {
            error: PropertyRentalMonthErrorDetail {
                code: error.code,
                message: error.message,
                field: error.field,
                reason,
            },
        }
    }
}
