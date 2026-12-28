use std::collections::BTreeMap;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, UseCaseError};
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::ports::OwnerContact;
use crate::application::repositories::traits::RentalChange;
use crate::application::usecases::rental::RentalView;
use crate::application::usecases::rental::correct::CorrectRentalRequest;
use crate::application::usecases::rental::get_situation::RentalSituation;
use crate::application::usecases::rental::list::ListRentalsResponse;
use crate::application::usecases::rental::list_changes::ListRentalChangesResponse;
use crate::application::usecases::rental::list_notices::ListRentalNoticesResponse;
use crate::application::usecases::rental::list_of_contact::ListRentalsOfContactResponse;
use crate::enterprise::entities::{
    Adjustment, AdjustmentForm, Ending, EndingForm, Management, NewRent, RentalFee, RentalNotice,
    RentalTerms,
};
use crate::enterprise::value_objects::rental_math::{
    Penalty, adjustment_percentage, fee_percentage, share_percentage,
};
use crate::infra::http::authorization::dto::date;
use crate::infra::http::options::{
    PropertyRentReceiverDto, PropertyRentalChargePayerDto, PropertyRentalEventKindDto,
    PropertyRentalFeeBaseDto, PropertyRentalFieldDto, PropertyRentalGuaranteeDto,
    PropertyRentalKindDto, PropertyRentalNoticeKindDto, PropertyRentalRoleDto,
    PropertyRentalStateDto,
};
use crate::infra::http::property::dto::PropertyAuthorDto;
use crate::infra::http::rental_month::dto::chosen_month;

fn text(date: Option<Date>) -> Option<String> {
    date.map(|date| date.to_string())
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
    description = "Only when the person manages the rental. At most one of fee_cents and fee_percentage, which has up to 2 decimal places. fee_base comes with the percentage, and rent_and_charges needs the condominium fee or the property tax of the rental. A fee above the rent is refused in fee. transfer_day, from 1 to 31, is optional with the receiver broker, and refused with landlord"
)]
struct PropertyRentalManagementTerms {
    rent_receiver: PropertyRentReceiverDto,
    fee_cents: Option<i64>,
    #[schema(example = "10")]
    fee_percentage: Option<String>,
    fee_base: Option<PropertyRentalFeeBaseDto>,
    transfer_day: Option<i16>,
}

impl PropertyRentalManagementTerms {
    fn management(self) -> Result<Management, UseCaseError> {
        let fee = match (self.fee_cents, self.fee_percentage, self.fee_base) {
            (Some(_), Some(_), _) => {
                return Err(UseCaseError::validation(
                    "fee",
                    "Informe um valor ou uma porcentagem.",
                ));
            }
            (Some(cents), None, None) => Some(RentalFee::Amount(cents)),
            (None, Some(percentage), Some(base)) => Some(RentalFee::Percentage(
                fee_percentage(&percentage)?,
                base.into(),
            )),
            (None, None, None) => None,
            (_, _, base) => {
                let message = match base {
                    None => "Escolha sobre o que é a porcentagem.",
                    Some(_) => "Só a taxa em porcentagem tem base.",
                };
                return Err(UseCaseError::validation("fee_base", message));
            }
        };
        Ok(Management {
            rent_receiver: self.rent_receiver.into(),
            fee,
            transfer_day: self.transfer_day,
        })
    }
}

impl From<&Management> for PropertyRentalManagementTerms {
    fn from(management: &Management) -> Self {
        let (fee_cents, fee_percentage, fee_base) = match management.fee {
            Some(RentalFee::Amount(cents)) => (Some(cents), None, None),
            Some(RentalFee::Percentage(percentage, base)) => (
                None,
                Some(percentage.normalize().to_string()),
                Some(base.into()),
            ),
            None => (None, None, None),
        };
        Self {
            rent_receiver: management.rent_receiver.into(),
            fee_cents,
            fee_percentage,
            fee_base,
            transfer_day: management.transfer_day,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "landlord_ids: from 1 to 10 owners of the property. tenant_ids: from 1 to 10 customers, none of them a landlord. guarantor_ids: from 1 to 10 customers with the guarantee guarantor, and none without it. One of ends_on and has_no_end has to be chosen; a vacation has an end, at most 90 days from the start, and no adjustment. due_day goes from 1 to 31, and a shorter month uses its last day. The charges are monthly. guarantee is null when it was not informed. next_adjustment_on and guarantee_ends_on are what gives a notice. Without management the person does not manage the rental. brokerage_cents is what the person receives for renting it, apart from the monthly fee. landlord_shares is the percentage of each one of landlord_ids in the transfers, in the same order, with up to 4 decimal places and together exactly 100, only with the receiver broker; empty takes them out, and without it the saved ones stay while the landlords are the same and the receiver is the broker, and otherwise they leave. In an agency, who appears without contact_id is sent back by their reference in the same place, and only where the property already names them. An owner enters by it only as a landlord"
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
    #[schema(example = json!(["60", "40"]))]
    landlord_shares: Option<Vec<String>>,
}

impl PropertyRentalTerms {
    pub fn terms(self) -> Result<RentalTerms, UseCaseError> {
        let optional =
            |field: &str, value: Option<String>| value.map(|value| date(field, &value)).transpose();
        if self.ends_on.is_some() == self.has_no_end {
            return Err(UseCaseError::validation(
                "ends_on",
                "Escolha a data do fim ou Prazo indeterminado.",
            ));
        }
        Ok(RentalTerms {
            kind: self.kind.into(),
            landlord_ids: self.landlord_ids,
            tenant_ids: self.tenant_ids,
            guarantor_ids: self.guarantor_ids,
            starts_on: date("starts_on", &self.starts_on)?,
            ends_on: optional("ends_on", self.ends_on)?,
            rent_cents: self.rent_cents,
            condominium_fee_cents: self.condominium_fee_cents,
            property_tax_cents: self.property_tax_cents,
            due_day: self.due_day,
            guarantee: self.guarantee.map(Into::into),
            guarantee_ends_on: optional("guarantee_ends_on", self.guarantee_ends_on)?,
            adjustment_index: self.adjustment_index,
            next_adjustment_on: optional("next_adjustment_on", self.next_adjustment_on)?,
            management: self
                .management
                .map(PropertyRentalManagementTerms::management)
                .transpose()?,
            brokerage_cents: self.brokerage_cents,
            landlord_shares: self
                .landlord_shares
                .map(|shares| {
                    let shares = shares.iter().map(|share| share_percentage(share));
                    shares.collect::<Result<Vec<_>, _>>()
                })
                .transpose()?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct RegisterPropertyRentalBody {
    /// The one of the property.
    pub property_version: i64,
    pub terms: PropertyRentalTerms,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "rent_cents can only change before the first adjustment: after it, send the rent_cents that was read, which is the one of today, also when the adjustment only starts later, or the last one of a rental that ended. ended_on only for a rental that ended, and changing it needs confirms_new_ended_on, because the 5 years of its parties move with it. condominium_fee_payer and property_tax_payer say who pays each amount that enters the contract: required for each one that it did not have, while the control of the months is on, and refused otherwise. amounts_from, only while the control is on, is the month that a change in rent_cents, condominium_fee_cents, property_tax_cents or the fee counts from, one of months_to_change_from of the control, and the current one when empty: the months before it stay as they are. None of them changes a month already stored"
)]
pub struct CorrectPropertyRentalBody {
    pub version: i64,
    pub terms: PropertyRentalTerms,
    #[schema(format = Date)]
    pub ended_on: Option<String>,
    #[serde(default)]
    pub confirms_new_ended_on: bool,
    pub condominium_fee_payer: Option<PropertyRentalChargePayerDto>,
    pub property_tax_payer: Option<PropertyRentalChargePayerDto>,
    #[schema(example = "2027-02")]
    pub amounts_from: Option<String>,
}

impl CorrectPropertyRentalBody {
    pub fn into_request(
        self,
        (property_id, id): (Uuid, Uuid),
    ) -> Result<CorrectRentalRequest, UseCaseError> {
        let ended_on = self.ended_on.map(|day| date("ended_on", &day));
        Ok(CorrectRentalRequest {
            property_id,
            id,
            version: self.version,
            terms: self.terms.terms()?,
            ended_on: ended_on.transpose()?,
            confirms_new_ended_on: self.confirms_new_ended_on,
            condominium_fee_payer: self.condominium_fee_payer.map(Into::into),
            property_tax_payer: self.property_tax_payer.map(Into::into),
            amounts_from: chosen_month("amounts_from", self.amounts_from)?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "One of percentage, with up to 4 decimal places and maybe negative, and agreed_rent_cents. from_rent_cents is the rent it started from on the page: the new one of last_adjustment, or rent_cents without any. The new rent is rounded to the cent, half up. starts_on may be a day to come, is never before the start of the rental, and is always after the last adjustment. next_adjustment_on may be empty, and then there is no notice"
)]
pub struct AdjustPropertyRentalBody {
    pub version: i64,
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

impl AdjustPropertyRentalBody {
    pub fn form(self) -> Result<AdjustmentForm, UseCaseError> {
        let new_rent = match (self.percentage, self.agreed_rent_cents) {
            (Some(percentage), None) => NewRent::Percentage(adjustment_percentage(&percentage)?),
            (None, Some(cents)) => NewRent::Agreed(cents),
            _ => {
                return Err(UseCaseError::validation(
                    "percentage",
                    "Informe a porcentagem ou o aluguel combinado.",
                ));
            }
        };
        let next = self.next_adjustment_on;
        Ok(AdjustmentForm {
            new_rent,
            starts_on: date("starts_on", &self.starts_on)?,
            next_adjustment_on: next
                .map(|next| date("next_adjustment_on", &next))
                .transpose()?,
            from_rent_cents: self.from_rent_cents,
            confirms_lower_rent: self.confirms_lower_rent,
            confirms_early_adjustment: self.confirms_early_adjustment,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "One of ends_on, which renews the rental from 60 days before its end, and has_no_end, only after the end passed. ends_on is after the current end; a vacation still has at most 90 days from the start. The rent does not change"
)]
pub struct ChangePropertyRentalEndBody {
    pub version: i64,
    #[schema(format = Date)]
    ends_on: Option<String>,
    #[serde(default)]
    has_no_end: bool,
}

impl ChangePropertyRentalEndBody {
    /// Empty to go on without an end.
    pub fn new_end(&self) -> Result<Option<Date>, UseCaseError> {
        if self.ends_on.is_some() == self.has_no_end {
            return Err(UseCaseError::validation(
                "ends_on",
                "Escolha o novo fim ou Segue sem prazo.",
            ));
        }
        let end = self.ends_on.as_ref();
        end.map(|end| date("ends_on", end)).transpose()
    }
}

#[derive(Deserialize, ToSchema)]
pub struct PreviewPropertyRentalPenaltyBody {
    #[schema(format = Date)]
    pub ended_on: String,
    /// The whole penalty of the contract.
    pub agreed_penalty_cents: i64,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "ended_on is today or earlier, and never before the start. agreed_penalty_cents is the whole penalty of the contract, only before the end of a rental that has one. The penalty in proportion is a calculation kept in the history, and not a charge"
)]
pub struct EndPropertyRentalBody {
    pub version: i64,
    #[schema(format = Date)]
    ended_on: String,
    #[schema(max_length = 500)]
    reason: Option<String>,
    agreed_penalty_cents: Option<i64>,
}

impl EndPropertyRentalBody {
    pub fn form(self) -> Result<EndingForm, UseCaseError> {
        Ok(EndingForm {
            ended_on: date("ended_on", &self.ended_on)?,
            reason: self.reason,
            agreed_penalty_cents: self.agreed_penalty_cents,
        })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "is_removed: the customer was taken out of the list of customers, and their page does not open. For the customer of another broker, whom who captures the property reads only by name and whatsapp, contact_id is null and reference comes: it is of this person, in this property, for this reader, and finds nobody anywhere else, and only then whatsapp comes too. share, in percentage, only of a landlord of a rental that has them, while they are turned on"
)]
struct PropertyRentalPartyDto {
    contact_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reference: Option<Uuid>,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    whatsapp: Option<String>,
    is_removed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "60")]
    share: Option<String>,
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

impl From<&Adjustment> for PropertyRentalAdjustmentDto {
    fn from(one: &Adjustment) -> Self {
        Self {
            id: one.id,
            old_rent_cents: one.old_rent_cents,
            new_rent_cents: one.new_rent_cents,
            percentage: one.percentage.map(|percentage| percentage.to_string()),
            starts_on: one.starts_on.to_string(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct PropertyRentalEndingDto {
    #[schema(format = Date)]
    ended_on: String,
    reason: Option<String>,
    agreed_penalty_cents: Option<i64>,
    penalty_cents: Option<i64>,
}

impl From<&Ending> for PropertyRentalEndingDto {
    fn from(ending: &Ending) -> Self {
        Self {
            ended_on: ending.ended_on.to_string(),
            reason: ending.reason.clone(),
            agreed_penalty_cents: ending.penalty.map(|[agreed, _]| agreed),
            penalty_cents: ending.penalty.map(|[_, in_proportion]| in_proportion),
        }
    }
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

impl From<RentalNotice> for PropertyRentalDateDto {
    fn from(notice: RentalNotice) -> Self {
        Self {
            kind: notice.kind.into(),
            date: notice.date.to_string(),
            until: text(notice.until),
            is_past: notice.is_past,
        }
    }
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

impl From<RentalView> for PropertyRentalDto {
    fn from(view: RentalView) -> Self {
        let (rental, today) = (&view.rental, view.today);
        let record = rental.record();
        let terms = &record.terms;
        let people = |ids: &[Uuid], shares: &BTreeMap<Uuid, Decimal>| {
            let ours = view
                .contacts
                .iter()
                .filter(|contact| ids.contains(&contact.id));
            let dto = |contact: &OwnerContact| PropertyRentalPartyDto {
                contact_id: contact.seen_id(),
                reference: contact.reference,
                name: contact.name.clone(),
                whatsapp: contact.unseen_whatsapp(),
                is_removed: contact.is_removed,
                share: shares
                    .get(&contact.id)
                    .map(|share| share.normalize().to_string()),
            };
            ours.map(dto).collect()
        };
        let rent_cents = rental.rent_on(today);
        let monthly_fee_cents = rental.fee_on(today);
        Self {
            id: record.id,
            version: record.version,
            state: rental.state(today).into(),
            kind: terms.kind.into(),
            landlords: people(&terms.landlord_ids, &view.shares),
            tenants: people(&terms.tenant_ids, &BTreeMap::new()),
            guarantors: people(&terms.guarantor_ids, &BTreeMap::new()),
            removed_parties: record.anonymized_parties,
            starts_on: terms.starts_on.to_string(),
            term_started_on: record.term_started_on.to_string(),
            ends_on: text(terms.ends_on),
            rent_cents,
            condominium_fee_cents: terms.condominium_fee_cents,
            property_tax_cents: terms.property_tax_cents,
            due_day: terms.due_day,
            guarantee: terms.guarantee.map(Into::into),
            guarantee_ends_on: text(terms.guarantee_ends_on),
            adjustment_index: terms.adjustment_index.clone(),
            next_adjustment_on: text(terms.next_adjustment_on),
            last_adjustment: record.adjustments.last().map(Into::into),
            management: terms
                .management
                .as_ref()
                .map(|management| PropertyRentalManagementDto {
                    terms: management.into(),
                    monthly_fee_cents,
                    rent_minus_fee_cents: monthly_fee_cents.map(|fee| rent_cents - fee),
                }),
            brokerage_cents: terms.brokerage_cents,
            ending: record.ending.as_ref().map(Into::into),
            notices: rental.notices(today).into_iter().map(Into::into).collect(),
            can_correct: view.steps.can_correct,
            can_adjust: view.steps.can_adjust,
            can_undo_adjustment: view.steps.can_undo_adjustment,
            can_renew: view.steps.can_renew,
            can_go_on_without_end: view.steps.can_go_on_without_end,
            can_end: view.steps.can_end,
            can_undo_ending: view.steps.can_undo_ending,
            can_remove: view.can_remove,
            created_at: record.created_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PropertyRentalResponse {
    data: PropertyRentalDto,
}

impl From<RentalView> for PropertyRentalResponse {
    fn from(view: RentalView) -> Self {
        Self { data: view.into() }
    }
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

impl From<ListRentalsResponse> for PropertyRentalListResponse {
    fn from(listed: ListRentalsResponse) -> Self {
        Self {
            data: listed.data.into_iter().map(Into::into).collect(),
            meta: listed.meta,
            can_register: listed.can_register,
        }
    }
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
pub struct PropertyRentalSituationResponse {
    data: PropertyRentalSituationDto,
}

impl From<Option<RentalSituation>> for PropertyRentalSituationResponse {
    fn from(situation: Option<RentalSituation>) -> Self {
        let data = PropertyRentalSituationDto {
            is_rented: situation.is_some(),
            starts_on: text(situation.map(|one| one.starts_on)),
            ends_on: text(situation.and_then(|one| one.ends_on)),
        };
        Self { data }
    }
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

impl From<Option<Penalty>> for PropertyRentalPenaltyResponse {
    fn from(penalty: Option<Penalty>) -> Self {
        let data = PropertyRentalPenaltyDto {
            has_penalty: penalty.is_some(),
            penalty_cents: penalty.map(|penalty| penalty.cents),
            months_left: penalty.map(Penalty::months_left),
            total_months: penalty.map(Penalty::total_months),
        };
        Self { data }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "fields only with corrected, and never with their values. adjustment with adjusted and adjustment_undone. ends_on with renewed, ended_on with ended, and with corrected when it changed, and penalty_cents with ended. changed_by is null when the person left the account, or when it was before the property arrived"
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

impl From<ListRentalChangesResponse> for PropertyRentalChangeListResponse {
    fn from(listed: ListRentalChangesResponse) -> Self {
        let dto = |(change, name): (RentalChange, Option<String>)| PropertyRentalChangeDto {
            kind: change.event.kind.into(),
            fields: change.event.fields.into_iter().map(Into::into).collect(),
            adjustment: change.adjustment.as_ref().map(Into::into),
            ends_on: text(change.ends_on),
            ended_on: text(change.ended_on),
            penalty_cents: change.penalty_cents,
            changed_by: name.map(|name| PropertyAuthorDto { name }),
            changed_at: change.occurred_at,
        };
        Self {
            data: listed.data.into_iter().map(dto).collect(),
            meta: listed.meta,
        }
    }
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

impl From<ListRentalNoticesResponse> for PropertyRentalNoticeListResponse {
    fn from(listed: ListRentalNoticesResponse) -> Self {
        let notices = listed.data.into_iter();
        let dto = notices.map(|one| PropertyRentalNoticeDto {
            property_id: one.property.id,
            code: one.property.code,
            title: one.property.title,
            rental_id: one.rental_id,
            rental_version: one.rental_version,
            notice: one.notice.into(),
        });
        Self {
            data: dto.collect(),
            meta: listed.meta,
        }
    }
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

impl ContactRentalListResponse {
    pub fn new(listed: ListRentalsOfContactResponse, contact_id: Uuid) -> Self {
        let dto = listed.data.into_iter().map(|(property, rental)| {
            let record = rental.record();
            let parties = record.terms.parties();
            let roles = parties.filter(|(_, id)| *id == contact_id);
            ContactRentalDto {
                property_id: property.id,
                code: property.code,
                title: property.title,
                is_property_removed: property.is_removed,
                rental_id: record.id,
                roles: roles.map(|(role, _)| role.into()).collect(),
                state: rental.state(listed.today).into(),
                starts_on: record.terms.starts_on.to_string(),
                ends_on: text(record.terms.ends_on),
                ended_on: text(record.ending.as_ref().map(|ending| ending.ended_on)),
            }
        });
        Self {
            data: dto.collect(),
            meta: listed.meta,
        }
    }
}
