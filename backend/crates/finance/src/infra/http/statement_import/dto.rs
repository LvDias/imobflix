use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::entry_details::EntryDetails;
use crate::application::usecases::statement_import::StatementPreview;
use crate::application::usecases::statement_import::confirm::{
    ChosenLine, ConfirmStatementImportRequest, ConfirmedStatement, OtherAmount, SeenInstallment,
};
use crate::application::usecases::statement_import::register::{
    RegisterStatementImportRequest, RegisteredStatement,
};
use crate::enterprise::entities::{
    AmountColumns, CsvColumns, CsvSuggestion, CsvTable, PaidInvoice, RecordedMove, StatementLine,
    clean, read_cents, read_date,
};
use crate::enterprise::value_objects::SimilarKind;
use crate::enterprise::value_objects::text::DESCRIPTION_MAX;
use crate::infra::http::dto::{
    EntryStatusDto, LineSituationDto, SimilarKindDto, StatementFormatDto, business_date,
};
use crate::infra::http::entry_dto::EntryReferenceDto;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RegisterStatementImportQuery {
    account: Uuid,
    date_column: Option<usize>,
    description_column: Option<usize>,
    amount_column: Option<usize>,
    credit_column: Option<usize>,
    debit_column: Option<usize>,
    #[serde(default)]
    has_header: bool,
}

impl RegisterStatementImportQuery {
    pub fn request(
        self,
        book_id: Uuid,
        bytes: Vec<u8>,
        now: OffsetDateTime,
    ) -> Result<RegisterStatementImportRequest, UseCaseError> {
        Ok(RegisterStatementImportRequest {
            book_id,
            account_id: self.account,
            columns: self.columns()?,
            bytes,
            now,
        })
    }

    fn columns(&self) -> Result<Option<CsvColumns>, UseCaseError> {
        let chosen = [
            self.date_column,
            self.description_column,
            self.amount_column,
            self.credit_column,
            self.debit_column,
        ];
        if chosen.iter().all(Option::is_none) {
            return Ok(None);
        }
        let needed = |field: &str, column: Option<usize>| {
            column.ok_or_else(|| UseCaseError::validation(field, "Escolha a coluna."))
        };
        let amount = match (self.amount_column, self.credit_column, self.debit_column) {
            (Some(column), None, None) => AmountColumns::Signed(column),
            (Some(_), _, _) => {
                return Err(UseCaseError::validation(
                    "amount_column",
                    "Escolha uma coluna de valor ou as duas de entradas e saídas.",
                ));
            }
            (None, None, None) => {
                return Err(UseCaseError::validation(
                    "amount_column",
                    "Escolha a coluna.",
                ));
            }
            (None, credit, debit) => AmountColumns::Split {
                credit: needed("credit_column", credit)?,
                debit: needed("debit_column", debit)?,
            },
        };
        Ok(Some(CsvColumns {
            has_header: self.has_header,
            date: needed("date_column", self.date_column)?,
            description: needed("description_column", self.description_column)?,
            amount,
        }))
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "date and amount say how the system reads this text in a column of that kind, null when it cannot; amount is in cents, with the sign"
)]
struct CsvCellDto {
    text: String,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    date: Option<Date>,
    amount: Option<i64>,
}

impl From<&String> for CsvCellDto {
    fn from(text: &String) -> Self {
        Self {
            text: clean(text, DESCRIPTION_MAX),
            date: read_date(text).ok(),
            amount: read_cents(text).ok(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "Columns recognized by the names in the first line, null when not")]
struct CsvSuggestionDto {
    has_header: bool,
    date_column: Option<usize>,
    description_column: Option<usize>,
    amount_column: Option<usize>,
    credit_column: Option<usize>,
    debit_column: Option<usize>,
}

impl From<CsvSuggestion> for CsvSuggestionDto {
    fn from(suggestion: CsvSuggestion) -> Self {
        Self {
            has_header: suggestion.has_header,
            date_column: suggestion.date,
            description_column: suggestion.description,
            amount_column: suggestion.amount,
            credit_column: suggestion.credit,
            debit_column: suggestion.debit,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "rows has the first 5 lines of the file, the header included")]
struct StatementColumnsDto {
    rows: Vec<Vec<CsvCellDto>>,
    suggestion: CsvSuggestionDto,
}

impl From<CsvTable> for StatementColumnsDto {
    fn from(table: CsvTable) -> Self {
        Self {
            rows: table
                .sample()
                .iter()
                .map(|row| row.iter().map(Into::into).collect())
                .collect(),
            suggestion: table.suggestion().into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum DirectionDto {
    In,
    Out,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "when can_settle is true and the line is this entry, confirm the line with its id in settles_entry_id. awaited_commission is not received yet. awaited_share is what a partner still has to receive, and is settled in its commission. charge and loan are a payment already recorded. invoice is no entry: id is the one of the payment, description the name of the card, and its purchases already count. account_move is no entry either: money between two accounts of the book, with the name of the other account in description"
)]
struct SimilarEntryDto {
    id: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    description: String,
    amount: i64,
    kind: SimilarKindDto,
    /// settled: the money moved on date. pending: it did not move yet, date is only the planned day. Never cancelled. An invoice or a movement is always settled.
    status: EntryStatusDto,
    /// Pending and with no record of its own: false for what is of a transfer, an invoice, a charge or a loan.
    can_settle: bool,
}

impl From<&EntryDetails> for SimilarEntryDto {
    fn from(details: &EntryDetails) -> Self {
        let data = details.entry.data();
        Self {
            id: details.entry.id(),
            date: data.date,
            description: data.description.clone(),
            amount: data.amount.cents(),
            kind: SimilarKind::of(&details.entry).into(),
            status: data.status.into(),
            can_settle: details.entry.is_awaited(),
        }
    }
}

impl From<&PaidInvoice> for SimilarEntryDto {
    fn from(invoice: &PaidInvoice) -> Self {
        Self {
            id: invoice.payment_id,
            date: invoice.paid_on,
            description: invoice.card.clone(),
            amount: invoice.total,
            kind: SimilarKindDto::Invoice,
            status: EntryStatusDto::Settled,
            can_settle: false,
        }
    }
}

impl From<&RecordedMove> for SimilarEntryDto {
    fn from(moved: &RecordedMove) -> Self {
        Self {
            id: moved.id,
            date: moved.date,
            description: moved.other_account.clone(),
            amount: moved.cents.abs(),
            kind: SimilarKindDto::AccountMove,
            status: EntryStatusDto::Settled,
            can_settle: false,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "amount is in cents, always positive: direction says if the money comes in. reason explains an error, and similar is the entry of the book, the payment of an invoice or the movement between two accounts that looks the same"
)]
struct StatementLineDto {
    number: usize,
    #[serde(with = "business_date::option")]
    #[schema(value_type = Option<String>, format = Date)]
    date: Option<Date>,
    description: String,
    amount: Option<i64>,
    direction: Option<DirectionDto>,
    situation: LineSituationDto,
    reason: Option<String>,
    similar: Option<SimilarEntryDto>,
}

#[derive(Serialize, ToSchema)]
struct StatementImportDto {
    id: Uuid,
    format: StatementFormatDto,
    account: EntryReferenceDto,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
    lines: Vec<StatementLineDto>,
}

impl From<StatementPreview> for StatementImportDto {
    fn from(preview: StatementPreview) -> Self {
        let StatementPreview {
            statement,
            account,
            checked,
            similar,
            invoices,
            moves,
        } = preview;
        let line = |line: StatementLine, situation, similar| StatementLineDto {
            number: line.number,
            date: line.date,
            description: line.description,
            amount: line.cents.map(i64::abs),
            direction: line.cents.map(|cents| match cents > 0 {
                true => DirectionDto::In,
                false => DirectionDto::Out,
            }),
            situation,
            reason: line.problem,
            similar,
        };
        Self {
            id: statement.id,
            format: statement.format.into(),
            account: EntryReferenceDto {
                id: statement.account_id,
                name: account,
            },
            expires_at: statement.expires_at,
            lines: statement
                .lines
                .into_iter()
                .zip(checked)
                .map(|(read, checked)| {
                    let similar = checked.similar.and_then(|id| {
                        let invoice = || invoices.iter().find(|invoice| invoice.payment_id == id);
                        let entry = similar.get(&id).map(SimilarEntryDto::from);
                        let moved = || moves.iter().find(|moved| moved.id == id);
                        entry
                            .or_else(|| invoice().map(SimilarEntryDto::from))
                            .or_else(|| moved().map(SimilarEntryDto::from))
                    });
                    line(read, checked.situation.into(), similar)
                })
                .collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct StatementImportResponse {
    data: StatementImportDto,
}

impl From<StatementPreview> for StatementImportResponse {
    fn from(preview: StatementPreview) -> Self {
        Self {
            data: preview.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Exactly one of the two is filled. import is the preview, kept for 24 hours. columns is a CSV file sent without columns: nothing was kept, send it again with them"
)]
struct RegisteredStatementDto {
    import: Option<StatementImportDto>,
    columns: Option<StatementColumnsDto>,
}

#[derive(Serialize, ToSchema)]
pub struct RegisteredStatementResponse {
    data: RegisteredStatementDto,
}

impl From<RegisteredStatement> for RegisteredStatementResponse {
    fn from(registered: RegisteredStatement) -> Self {
        let (import, columns) = match registered {
            RegisteredStatement::Preview(preview) => (Some((*preview).into()), None),
            RegisteredStatement::ColumnsToChoose(table) => (None, Some(table.into())),
        };
        Self {
            data: RegisteredStatementDto { import, columns },
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "expected_amount is the one the person saw, in cents: if it is no longer the same, nothing is saved. The installment takes the amount, the date and the account of the line"
)]
struct SeenInstallmentBody {
    entry_id: Uuid,
    expected_amount: i64,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "situation is the one on the screen: if it is no longer the same, nothing is saved. category is of Receita, Resgate or Aporte for money in, and of Gasto, Investimento or Retirada for money out. settles_entry_id is the id of the entry shown in similar with can_settle: it is settled with the date and the account of the statement, no entry is created, and category has to be empty, because the entry has its own. settles_with_other_amount is for a line that came with another amount: an installment that the person chose in GET entries with awaited_in, also without category, and never together with settles_entry_id"
)]
struct ChosenLineBody {
    number: usize,
    situation: LineSituationDto,
    category: Option<Uuid>,
    settles_entry_id: Option<Uuid>,
    settles_with_other_amount: Option<SeenInstallmentBody>,
}

#[derive(Deserialize, ToSchema)]
pub struct ConfirmStatementImportBody {
    lines: Vec<ChosenLineBody>,
}

impl ConfirmStatementImportBody {
    pub fn request(
        self,
        book_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
    ) -> ConfirmStatementImportRequest {
        ConfirmStatementImportRequest {
            book_id,
            id,
            lines: self
                .lines
                .into_iter()
                .map(|line| ChosenLine {
                    number: line.number,
                    situation: line.situation.into(),
                    category_id: line.category,
                    settles: line.settles_entry_id,
                    settles_other: line.settles_with_other_amount.map(|seen| SeenInstallment {
                        entry_id: seen.entry_id,
                        expected: seen.expected_amount,
                    }),
                })
                .collect(),
            now,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "An installment settled with another amount, in cents. If it goes back to Aguardando, the expected amount does not come back by itself"
)]
struct OtherAmountDto {
    entry_id: Uuid,
    description: String,
    expected_amount: i64,
    amount: i64,
}

impl From<OtherAmount> for OtherAmountDto {
    fn from(other: OtherAmount) -> Self {
        Self {
            entry_id: other.entry_id,
            description: other.description,
            expected_amount: other.expected,
            amount: other.amount,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "entries is how many were created, settled_entries how many that were Aguardando were settled, and newest_on the date of the newest of them all. other_amounts has the settled ones whose amount changed"
)]
struct ConfirmedStatementDto {
    entries: usize,
    settled_entries: usize,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    newest_on: Date,
    other_amounts: Vec<OtherAmountDto>,
}

#[derive(Serialize, ToSchema)]
pub struct ConfirmedStatementResponse {
    data: ConfirmedStatementDto,
}

impl From<ConfirmedStatement> for ConfirmedStatementResponse {
    fn from(confirmed: ConfirmedStatement) -> Self {
        Self {
            data: ConfirmedStatementDto {
                entries: confirmed.entries,
                settled_entries: confirmed.settled,
                newest_on: confirmed.newest_on,
                other_amounts: confirmed
                    .other_amounts
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            },
        }
    }
}
