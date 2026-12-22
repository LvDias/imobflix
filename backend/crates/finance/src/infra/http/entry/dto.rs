use serde::de::value::{Error, StrDeserializer};
use serde::de::{Error as _, IntoDeserializer};
use serde::{Deserialize, Deserializer, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError};
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::entry::list::{ListEntriesRequest, ListEntriesResponse};
use crate::application::usecases::entry::register::RegisterEntryRequest;
use crate::application::usecases::entry::remove::RemovalScope;
use crate::application::usecases::entry::settle::SettleEntryRequest;
use crate::application::usecases::entry::update::UpdateEntryRequest;
use crate::application::usecases::entry::{EntryDetails, EntryFields};
use crate::enterprise::value_objects::{Amount, EntryGroup, EntryStatus};
use crate::infra::http::dto::{
    EntryGroupDto, EntryOriginDto, EntryStatusDto, FrequencyDto, PaymentMethodDto, business_date,
};

#[derive(Serialize, ToSchema)]
struct EntryReferenceDto {
    id: Uuid,
    name: String,
}

#[derive(Serialize, ToSchema)]
struct EntryInstallmentDto {
    #[schema(example = 2)]
    number: u16,
    #[schema(example = 12)]
    count: u16,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "amount is in cents, always positive: the group gives the direction. origin_id is the charge, loan or commission that created the entry. is_linked: another action controls it, and only the category (of the same group), the subcategory and the note change here. has_hidden_side: a transfer with a book this person cannot open, whose description, note, external reference and transfer are hidden and which this person cannot change"
)]
pub struct EntryDto {
    id: Uuid,
    version: i32,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    description: String,
    group: EntryGroupDto,
    category: EntryReferenceDto,
    subcategory: Option<EntryReferenceDto>,
    payment_method: PaymentMethodDto,
    account: Option<EntryReferenceDto>,
    card: Option<EntryReferenceDto>,
    amount: i64,
    status: EntryStatusDto,
    frequency: FrequencyDto,
    note: Option<String>,
    external_reference: Option<String>,
    installment: Option<EntryInstallmentDto>,
    origin: EntryOriginDto,
    origin_id: Option<Uuid>,
    transfer_id: Option<Uuid>,
    invoice_payment_id: Option<Uuid>,
    is_linked: bool,
    has_hidden_side: bool,
}

impl From<EntryDetails> for EntryDto {
    fn from(details: EntryDetails) -> Self {
        let entry = details.entry;
        let data = entry.data().clone();
        let reference = |id: Option<Uuid>, name: Option<String>| {
            id.zip(name)
                .map(|(id, name)| EntryReferenceDto { id, name })
        };
        Self {
            id: entry.id(),
            version: entry.version(),
            date: data.date,
            description: data.description,
            group: entry.group().into(),
            category: EntryReferenceDto {
                id: data.category_id,
                name: details.category,
            },
            subcategory: reference(data.subcategory_id, details.subcategory),
            payment_method: data.payment_method.into(),
            account: reference(data.account_id, details.account),
            card: reference(data.card_id, details.card),
            amount: data.amount.cents(),
            status: data.status.into(),
            frequency: data.frequency.into(),
            note: data.note,
            external_reference: data.external_reference,
            installment: entry.installment().map(|part| EntryInstallmentDto {
                number: part.number,
                count: part.count,
            }),
            origin: data.origin.kind().into(),
            origin_id: data.origin.id(),
            transfer_id: data.transfer_id,
            invoice_payment_id: data.invoice_payment_id,
            is_linked: details.is_linked,
            has_hidden_side: details.has_hidden_side,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct EntryResponse {
    data: EntryDto,
}

impl From<EntryDetails> for EntryResponse {
    fn from(details: EntryDetails) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct EntriesResponse {
    data: Vec<EntryDto>,
}

impl From<Vec<EntryDetails>> for EntriesResponse {
    fn from(entries: Vec<EntryDetails>) -> Self {
        Self {
            data: entries.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "In cents, for the whole filter and not for the page. Cancelled entries are not in it"
)]
struct EntryTotalsDto {
    income: i64,
    expense: i64,
    investment: i64,
    redemption: i64,
    contribution: i64,
    withdrawal: i64,
}

#[derive(Serialize, ToSchema)]
pub struct EntryListResponse {
    data: Vec<EntryDto>,
    meta: PageMeta,
    totals: EntryTotalsDto,
}

impl From<ListEntriesResponse> for EntryListResponse {
    fn from(response: ListEntriesResponse) -> Self {
        let total = |group: EntryGroup| {
            let mut totals = response.counted_totals.iter();
            totals
                .find(|(found, _)| *found == group)
                .map_or(0, |(_, cents)| *cents)
        };
        Self {
            totals: EntryTotalsDto {
                income: total(EntryGroup::Income),
                expense: total(EntryGroup::Expense),
                investment: total(EntryGroup::Investment),
                redemption: total(EntryGroup::Redemption),
                contribution: total(EntryGroup::Contribution),
                withdrawal: total(EntryGroup::Withdrawal),
            },
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
        }
    }
}

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EntryStatusFilterDto {
    Settled,
    Pending,
    Cancelled,
    Counted,
}

fn comma_separated<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<EntryGroupDto>, D::Error> {
    String::deserialize(deserializer)?
        .split(',')
        .map(|group| {
            let group: StrDeserializer<'_, Error> = group.into_deserializer();
            EntryGroupDto::deserialize(group).map_err(|_| D::Error::custom("unknown group"))
        })
        .collect()
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListEntriesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    #[param(minimum = 1900, maximum = 2199)]
    year: Option<i32>,
    #[param(minimum = 1, maximum = 12)]
    month: Option<u8>,
    #[serde(default, deserialize_with = "comma_separated")]
    #[param(value_type = Option<String>, example = "income,expense")]
    group: Vec<EntryGroupDto>,
    #[param(inline)]
    status: Option<EntryStatusFilterDto>,
    category: Option<Uuid>,
    subcategory: Option<Uuid>,
    payment_method: Option<PaymentMethodDto>,
    account: Option<Uuid>,
    card: Option<Uuid>,
    commission: Option<Uuid>,
    #[param(max_length = 200)]
    text: Option<String>,
}

impl ListEntriesQuery {
    pub fn request(self, book_id: Uuid) -> Result<ListEntriesRequest, UseCaseError> {
        Ok(ListEntriesRequest {
            book_id,
            page: PageRequest::new(self.page, self.per_page)?,
            year: self.year,
            month: self.month,
            groups: self.group.into_iter().map(Into::into).collect(),
            statuses: match self.status {
                None => vec![],
                Some(EntryStatusFilterDto::Settled) => vec![EntryStatus::Settled],
                Some(EntryStatusFilterDto::Pending) => vec![EntryStatus::Pending],
                Some(EntryStatusFilterDto::Cancelled) => vec![EntryStatus::Cancelled],
                Some(EntryStatusFilterDto::Counted) => {
                    vec![EntryStatus::Settled, EntryStatus::Pending]
                }
            },
            category_id: self.category,
            subcategory_id: self.subcategory,
            payment_method: self.payment_method.map(Into::into),
            account_id: self.account,
            card_id: self.card,
            commission_id: self.commission,
            text: self.text,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "amount is in cents, and is the whole amount when there are installments. The group comes from the category"
)]
pub struct RegisterEntryBody {
    action_id: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    #[schema(max_length = 200)]
    description: String,
    category: Uuid,
    subcategory: Option<Uuid>,
    payment_method: PaymentMethodDto,
    account: Option<Uuid>,
    card: Option<Uuid>,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
    status: EntryStatusDto,
    frequency: FrequencyDto,
    #[schema(max_length = 2000)]
    note: Option<String>,
    #[schema(max_length = 100)]
    external_reference: Option<String>,
    #[schema(minimum = 2, maximum = 120)]
    installments: Option<u16>,
}

impl RegisterEntryBody {
    pub fn request(self, book_id: Uuid) -> Result<RegisterEntryRequest, UseCaseError> {
        Ok(RegisterEntryRequest {
            book_id,
            action_id: self.action_id,
            fields: EntryFields {
                date: self.date,
                description: self.description,
                category_id: self.category,
                subcategory_id: self.subcategory,
                payment_method: self.payment_method.into(),
                account_id: self.account,
                card_id: self.card,
                amount: Amount::new("amount", self.amount)?,
                status: self.status.into(),
                frequency: self.frequency.into(),
                note: self.note,
            },
            external_reference: self.external_reference,
            installments: self.installments,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The whole form: a field that is empty goes as null, and leaving it out is refused. version is the one the person was looking at"
)]
pub struct UpdateEntryBody {
    version: i32,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    #[schema(max_length = 200)]
    description: String,
    category: Uuid,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    subcategory: Option<Uuid>,
    payment_method: PaymentMethodDto,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    account: Option<Uuid>,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    card: Option<Uuid>,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
    status: EntryStatusDto,
    frequency: FrequencyDto,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true, max_length = 2000)]
    note: Option<String>,
}

impl UpdateEntryBody {
    pub fn request(self, book_id: Uuid, id: Uuid) -> Result<UpdateEntryRequest, UseCaseError> {
        Ok(UpdateEntryRequest {
            book_id,
            id,
            version: self.version,
            fields: EntryFields {
                date: self.date,
                description: self.description,
                category_id: self.category,
                subcategory_id: self.subcategory,
                payment_method: self.payment_method.into(),
                account_id: self.account,
                card_id: self.card,
                amount: Amount::new("amount", self.amount)?,
                status: self.status.into(),
                frequency: self.frequency.into(),
                note: self.note,
            },
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct SettleEntryBody {
    version: i32,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
}

impl SettleEntryBody {
    pub fn request(self, book_id: Uuid, id: Uuid) -> SettleEntryRequest {
        SettleEntryRequest {
            book_id,
            id,
            version: self.version,
            date: self.date,
        }
    }
}

#[derive(Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RemovalScopeDto {
    #[default]
    One,
    Following,
}

impl From<RemovalScopeDto> for RemovalScope {
    fn from(scope: RemovalScopeDto) -> Self {
        match scope {
            RemovalScopeDto::One => Self::One,
            RemovalScopeDto::Following => Self::Following,
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemoveEntryQuery {
    pub version: i32,
    #[serde(default)]
    #[param(inline, value_type = Option<RemovalScopeDto>)]
    pub scope: RemovalScopeDto,
}
