use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, PageRequest, UseCaseError};
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::account_balance::MoveDetails;
use crate::application::usecases::account_balance::check::{BalanceCheck, ExplainingEntry};
use crate::application::usecases::account_balance::list::AccountWithBalance;
use crate::application::usecases::account_balance::list_moves::{
    ListAccountMovesRequest, ListAccountMovesResponse,
};
use crate::application::usecases::account_balance::register_move::RegisterAccountMoveRequest;
use crate::enterprise::entities::AccountBalance;
use crate::enterprise::value_objects::{Amount, CandidateReason};
use crate::infra::http::dto::business_date;
use crate::infra::http::entry_dto::{EntryDto, EntryReferenceDto};

#[derive(Deserialize, ToSchema)]
pub struct SetAccountBalanceBody {
    pub amount: i64,
    pub version: Option<i32>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemoveAccountBalanceQuery {
    pub version: i32,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CheckAccountBalanceQuery {
    #[serde(with = "business_date")]
    #[param(value_type = String, format = Date)]
    pub date: Date,
    pub amount: i64,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListAccountMovesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

impl ListAccountMovesQuery {
    pub fn request(self, book_id: Uuid) -> Result<ListAccountMovesRequest, UseCaseError> {
        Ok(ListAccountMovesRequest {
            book_id,
            page: PageRequest::new(self.page, self.per_page)?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct RegisterAccountMoveBody {
    action_id: Uuid,
    sender: Uuid,
    receiver: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    amount: i64,
}

impl RegisterAccountMoveBody {
    pub fn request(
        self,
        book_id: Uuid,
        today: Date,
    ) -> Result<RegisterAccountMoveRequest, UseCaseError> {
        Ok(RegisterAccountMoveRequest {
            book_id,
            action_id: self.action_id,
            from_account_id: self.sender,
            to_account_id: self.receiver,
            date: self.date,
            amount: Amount::new("amount", self.amount)?,
            today,
        })
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "What the person read in the bank at the end of that day, in cents. It may be negative"
)]
pub struct AccountBalanceDto {
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    amount: i64,
    version: i32,
}

impl From<AccountBalance> for AccountBalanceDto {
    fn from(balance: AccountBalance) -> Self {
        Self {
            date: balance.data().date,
            amount: balance.data().amount_cents,
            version: balance.version(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct AccountBalanceResponse {
    pub data: AccountBalanceDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "current is today's balance in cents, null while no balance was typed. changed_before counts what is on or before the day of the newest typed balance, was recorded, changed or removed after it was typed, and current does not count: entries whose account, amount, day or status changed, payments of invoices and movements between accounts. balances has the newest 12, the first one being where current starts"
)]
pub struct AccountWithBalanceDto {
    account: EntryReferenceDto,
    current: Option<i64>,
    changed_before: i64,
    balances: Vec<AccountBalanceDto>,
}

impl From<AccountWithBalance> for AccountWithBalanceDto {
    fn from(found: AccountWithBalance) -> Self {
        Self {
            account: EntryReferenceDto {
                id: found.account.id(),
                name: found.account.data().name.clone(),
            },
            current: found.now.as_ref().map(|now| now.cents),
            changed_before: found.now.map_or(0, |now| now.changed_before),
            balances: found.balances.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct AccountWithBalanceListResponse {
    pub data: Vec<AccountWithBalanceDto>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum ExplainingReasonDto {
    WithoutAccount,
    Pending,
    SameAmount,
    ChangedBefore,
}

impl From<CandidateReason> for ExplainingReasonDto {
    fn from(reason: CandidateReason) -> Self {
        match reason {
            CandidateReason::WithoutAccount => Self::WithoutAccount,
            CandidateReason::Pending => Self::Pending,
            CandidateReason::SameAmount => Self::SameAmount,
            CandidateReason::ChangedBefore => Self::ChangedBefore,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct ExplainingEntryDto {
    reason: ExplainingReasonDto,
    matches_difference: bool,
    is_removed: bool,
    entry: EntryDto,
}

impl From<ExplainingEntry> for ExplainingEntryDto {
    fn from(found: ExplainingEntry) -> Self {
        Self {
            reason: found.reason.into(),
            matches_difference: found.matches_difference,
            is_removed: found.is_removed,
            entry: found.entry.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "In cents. base is the newest balance typed before date; expected is base plus entries_in and moves_in, minus entries_out, moves_out and invoices, which have no sign; difference is stated minus expected. entries, up to 50 and empty without a difference, may explain it: without_account was settled in the period with no account; pending waits, in this account or in none; same_amount was counted and is exactly what is left over; changed_before is on or before the day of base and was recorded, changed or removed after base was typed"
)]
pub struct AccountBalanceCheckDto {
    base: AccountBalanceDto,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    stated: i64,
    expected: i64,
    difference: i64,
    entries_in: i64,
    entries_out: i64,
    invoices: i64,
    moves_in: i64,
    moves_out: i64,
    entries: Vec<ExplainingEntryDto>,
    entries_total: i64,
}

impl From<BalanceCheck> for AccountBalanceCheckDto {
    fn from(check: BalanceCheck) -> Self {
        Self {
            base: check.base.into(),
            date: check.date,
            stated: check.stated,
            expected: check.expected,
            difference: check.stated - check.expected,
            entries_in: check.movement.entries_in,
            entries_out: check.movement.entries_out,
            invoices: check.movement.invoices,
            moves_in: check.movement.moves_in,
            moves_out: check.movement.moves_out,
            entries: check.entries.into_iter().map(Into::into).collect(),
            entries_total: check.entries_total,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct AccountBalanceCheckResponse {
    pub data: AccountBalanceCheckDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Money moved between two accounts of the same book. It is not an entry, and changes no total of the book"
)]
pub struct AccountMoveDto {
    id: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    amount: i64,
    sender: EntryReferenceDto,
    receiver: EntryReferenceDto,
}

impl From<MoveDetails> for AccountMoveDto {
    fn from(details: MoveDetails) -> Self {
        let data = details.record.data();
        Self {
            id: details.record.id(),
            date: data.date,
            amount: data.amount.cents(),
            sender: EntryReferenceDto {
                id: data.from_account_id,
                name: details.sender,
            },
            receiver: EntryReferenceDto {
                id: data.to_account_id,
                name: details.receiver,
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct AccountMoveResponse {
    pub data: AccountMoveDto,
}

#[derive(Serialize, ToSchema)]
pub struct AccountMoveListResponse {
    data: Vec<AccountMoveDto>,
    meta: PageMeta,
}

impl From<ListAccountMovesResponse> for AccountMoveListResponse {
    fn from(response: ListAccountMovesResponse) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            meta: response.meta,
        }
    }
}
