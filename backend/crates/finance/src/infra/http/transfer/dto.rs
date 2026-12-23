use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::transfer::pair::PairEntriesRequest;
use crate::application::usecases::transfer::register::RegisterTransferRequest;
use crate::application::usecases::transfer::register_missing_side::RegisterMissingSideRequest;
use crate::application::usecases::transfer::register_personal_money::RegisterPersonalMoneyRequest;
use crate::application::usecases::transfer::update::{ChangedSide, UpdateTransferRequest};
use crate::application::usecases::transfer::{
    EntryToPair, NewSide, SideFields, TransferDetails, TransferSide,
};
use crate::enterprise::value_objects::Amount;
use crate::infra::http::dto::{EntryStatusDto, business_date};
use crate::infra::http::entry_dto::{EntryDto, EntryReferenceDto};

#[derive(Serialize, ToSchema)]
pub struct TransferSideDto {
    book: EntryReferenceDto,
    entry: EntryDto,
}

impl From<TransferSide> for TransferSideDto {
    fn from(side: TransferSide) -> Self {
        Self {
            book: EntryReferenceDto {
                id: side.book.id(),
                name: side.book.name().into(),
            },
            entry: side.entry.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "sender is the book the money left, receiver the one it entered. expense is only in what was paid with personal money: the expense of the company, in the book of receiver; there sender is null while nobody said which personal book paid. Date and status are the same in every entry, except after pairing two that already existed, and an entry of a card stays pending until its invoice is paid: a form shows the date and status of receiver. version is a text of the whole transfer, to be sent back as it came"
)]
pub struct TransferDto {
    id: Uuid,
    version: String,
    sender: Option<TransferSideDto>,
    receiver: TransferSideDto,
    expense: Option<TransferSideDto>,
}

#[derive(Serialize, ToSchema)]
pub struct TransferResponse {
    data: TransferDto,
}

impl From<TransferDetails> for TransferResponse {
    fn from(details: TransferDetails) -> Self {
        Self {
            data: TransferDto {
                id: details.id,
                version: details.version,
                sender: details.sender.map(Into::into),
                receiver: details.receiver.into(),
                expense: details.expense.map(Into::into),
            },
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct NewTransferSideBody {
    book: Uuid,
    category: Uuid,
    subcategory: Option<Uuid>,
    account: Option<Uuid>,
}

impl From<NewTransferSideBody> for NewSide {
    fn from(body: NewTransferSideBody) -> Self {
        Self {
            book_id: body.book,
            fields: SideFields {
                category_id: body.category,
                subcategory_id: body.subcategory,
                account_id: body.account,
            },
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "amount is in cents. The category of sender is of expense or withdrawal; the one of receiver, of income or contribution. An error in a side comes in the field sender.category, receiver.account and so on"
)]
pub struct RegisterTransferBody {
    action_id: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
    status: EntryStatusDto,
    #[schema(max_length = 200)]
    description: String,
    sender: NewTransferSideBody,
    receiver: NewTransferSideBody,
}

impl TryFrom<RegisterTransferBody> for RegisterTransferRequest {
    type Error = UseCaseError;

    fn try_from(body: RegisterTransferBody) -> Result<Self, Self::Error> {
        Ok(Self {
            action_id: body.action_id,
            date: body.date,
            amount: Amount::new("amount", body.amount)?,
            status: body.status.into(),
            description: body.description,
            sender: body.sender.into(),
            receiver: body.receiver.into(),
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct CompanyCategoryBody {
    category: Uuid,
    subcategory: Option<Uuid>,
}

impl From<CompanyCategoryBody> for SideFields {
    fn from(body: CompanyCategoryBody) -> Self {
        Self {
            category_id: body.category,
            subcategory_id: body.subcategory,
            account_id: None,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "book is of the company. expense has a category of expense and receiver one of contribution, both in it. sender is the personal book the money left, with a category of expense or withdrawal, or null. The note goes to the expense of the company"
)]
pub struct RegisterPersonalMoneyBody {
    action_id: Uuid,
    book: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
    status: EntryStatusDto,
    #[schema(max_length = 200)]
    description: String,
    #[schema(max_length = 2000)]
    note: Option<String>,
    expense: CompanyCategoryBody,
    receiver: CompanyCategoryBody,
    sender: Option<NewTransferSideBody>,
}

impl TryFrom<RegisterPersonalMoneyBody> for RegisterPersonalMoneyRequest {
    type Error = UseCaseError;

    fn try_from(body: RegisterPersonalMoneyBody) -> Result<Self, Self::Error> {
        Ok(Self {
            action_id: body.action_id,
            book_id: body.book,
            date: body.date,
            amount: Amount::new("amount", body.amount)?,
            status: body.status.into(),
            description: body.description,
            note: body.note,
            expense: body.expense.into(),
            receiver: body.receiver.into(),
            sender: body.sender.map(Into::into),
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ChangedTransferSideBody {
    #[schema(max_length = 200)]
    description: String,
    category: Uuid,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    subcategory: Option<Uuid>,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    account: Option<Uuid>,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true, max_length = 2000)]
    note: Option<String>,
}

impl From<ChangedTransferSideBody> for ChangedSide {
    fn from(body: ChangedTransferSideBody) -> Self {
        Self {
            description: body.description,
            fields: SideFields {
                category_id: body.category,
                subcategory_id: body.subcategory,
                account_id: body.account,
            },
            note: body.note,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The whole form: a field that is empty goes as null, and leaving it out is refused. date, amount and status go to every entry, but one of a card stays pending until its invoice is paid; sender and expense are null exactly when they are null in the transfer. The books never change"
)]
pub struct UpdateTransferBody {
    version: String,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
    status: EntryStatusDto,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    sender: Option<ChangedTransferSideBody>,
    receiver: ChangedTransferSideBody,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    expense: Option<ChangedTransferSideBody>,
}

impl UpdateTransferBody {
    pub fn request(self, id: Uuid) -> Result<UpdateTransferRequest, UseCaseError> {
        Ok(UpdateTransferRequest {
            id,
            version: self.version,
            date: self.date,
            amount: Amount::new("amount", self.amount)?,
            status: self.status.into(),
            sender: self.sender.map(Into::into),
            receiver: self.receiver.into(),
            expense: self.expense.map(Into::into),
        })
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TransferVersionQuery {
    pub version: String,
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "version is the one of the entry the person was looking at")]
pub struct EntryToPairBody {
    book: Uuid,
    id: Uuid,
    version: i32,
}

impl From<EntryToPairBody> for EntryToPair {
    fn from(body: EntryToPairBody) -> Self {
        Self {
            book_id: body.book,
            id: body.id,
            version: body.version,
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct PairEntriesBody {
    entry: EntryToPairBody,
    counterpart: EntryToPairBody,
}

impl From<PairEntriesBody> for PairEntriesRequest {
    fn from(body: PairEntriesBody) -> Self {
        Self {
            entries: [body.entry.into(), body.counterpart.into()],
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "entry is the one without a pair. The new one, in the book of side, takes its date, amount and status"
)]
pub struct RegisterMissingSideBody {
    action_id: Uuid,
    entry: EntryToPairBody,
    side: NewTransferSideBody,
    #[schema(max_length = 200)]
    description: String,
}

impl From<RegisterMissingSideBody> for RegisterMissingSideRequest {
    fn from(body: RegisterMissingSideBody) -> Self {
        Self {
            action_id: body.action_id,
            entry: body.entry.into(),
            side: body.side.into(),
            description: body.description,
        }
    }
}
