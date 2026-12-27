use serde::Serialize;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use super::dto::{
    EntryGroupDto, EntryOriginDto, EntryStatusDto, FrequencyDto, PaymentMethodDto, business_date,
};
use crate::application::entry_details::EntryDetails;

#[derive(Serialize, ToSchema)]
pub struct EntryReferenceDto {
    pub id: Uuid,
    pub name: String,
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
    description = "amount is in cents, always positive: the group gives the direction. origin_id is the charge, loan, commission or rental fee that created the entry; commission_share is what the partner of that commission has to receive. is_linked: another action controls it, and only the category (of the same group), the subcategory and the note change here. has_hidden_side: a transfer with a book this person cannot open, whose description, note, external reference and transfer are hidden and which this person cannot change"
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
