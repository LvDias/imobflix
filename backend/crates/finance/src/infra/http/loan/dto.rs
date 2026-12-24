use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::loan::list::{ListLoansResponse, ListedLoan};
use crate::application::usecases::loan::pay::PayLoanRequest;
use crate::enterprise::entities::{Loan, LoanData, LoanPayment};
use crate::enterprise::value_objects::{Amount, BillingDay, MonthlyRate};
use crate::infra::http::dto::business_date;

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Amounts in cents. outstanding is the present value of the remaining installments at monthly_rate (percentage points, as text), or their sum without a rate. next_due_on has no meaning once remaining_installments is 0. due_day is the day of every month, which a shorter month brings forward to its last day"
)]
pub struct LoanDto {
    id: Uuid,
    version: i32,
    name: String,
    installment: i64,
    total_installments: u16,
    paid_installments: u16,
    remaining_installments: u16,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    next_due_on: Date,
    due_day: u8,
    #[schema(example = "1.2")]
    monthly_rate: Option<String>,
    outstanding: i64,
    external_reference: Option<String>,
}

impl LoanDto {
    fn new(loan: &Loan, outstanding: i64) -> Self {
        let due_day = loan.data().due_day().get();
        let data = loan.data().clone();
        Self {
            id: loan.id(),
            version: loan.version(),
            name: data.name,
            installment: data.installment.cents(),
            total_installments: data.total_installments,
            paid_installments: data.paid_installments,
            remaining_installments: loan.remaining(),
            next_due_on: data.next_due_on,
            due_day,
            monthly_rate: data.monthly_rate.map(|rate| rate.to_string()),
            outstanding,
            external_reference: data.external_reference,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct LoanResponse {
    data: LoanDto,
}

impl From<&Loan> for LoanResponse {
    fn from(loan: &Loan) -> Self {
        Self {
            data: LoanDto::new(loan, loan.outstanding()),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct LoanListResponse {
    data: Vec<LoanDto>,
    total: i64,
}

impl From<ListLoansResponse> for LoanListResponse {
    fn from(response: ListLoansResponse) -> Self {
        Self {
            data: response
                .data
                .iter()
                .map(|ListedLoan { loan, outstanding }| LoanDto::new(loan, *outstanding))
                .collect(),
            total: response.total,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct LoanPaymentDto {
    id: Uuid,
    #[schema(example = 13)]
    number: u16,
    entry_id: Uuid,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    amount: i64,
}

impl From<LoanPayment> for LoanPaymentDto {
    fn from(payment: LoanPayment) -> Self {
        Self {
            id: payment.id,
            number: payment.number,
            entry_id: payment.entry_id,
            date: payment.date,
            amount: payment.amount.cents(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct LoanPaymentsResponse {
    data: Vec<LoanPaymentDto>,
}

impl From<Vec<LoanPayment>> for LoanPaymentsResponse {
    fn from(payments: Vec<LoanPayment>) -> Self {
        Self {
            data: payments.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "due_day is the day of every month, asked when next_due_on is the last day of a month shorter than 31 days. Left out, it is the day of next_due_on, or the one already saved when that date does not change"
)]
pub struct LoanFields {
    #[schema(max_length = 60)]
    name: String,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    installment: i64,
    #[schema(minimum = 1, maximum = 600)]
    total_installments: u16,
    #[schema(minimum = 0, maximum = 600)]
    paid_installments: u16,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    next_due_on: Date,
    #[schema(minimum = 1, maximum = 31)]
    due_day: Option<i64>,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true, example = "1.2")]
    monthly_rate: Option<String>,
}

impl LoanFields {
    fn data(self, external_reference: Option<String>) -> Result<LoanData, UseCaseError> {
        let rate = self.monthly_rate.as_deref();
        Ok(LoanData {
            name: self.name,
            installment: Amount::new("installment", self.installment)?,
            total_installments: self.total_installments,
            paid_installments: self.paid_installments,
            next_due_on: self.next_due_on,
            due_day: self
                .due_day
                .map(|day| BillingDay::new("due_day", day))
                .transpose()?,
            monthly_rate: rate
                .map(|rate| MonthlyRate::parse("monthly_rate", rate))
                .transpose()?,
            external_reference,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct RegisterLoanBody {
    pub action_id: Uuid,
    #[serde(flatten)]
    fields: LoanFields,
    #[schema(max_length = 100)]
    external_reference: Option<String>,
}

impl RegisterLoanBody {
    pub fn data(self) -> Result<LoanData, UseCaseError> {
        self.fields.data(self.external_reference)
    }
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateLoanBody {
    pub version: i32,
    #[serde(flatten)]
    fields: LoanFields,
}

impl UpdateLoanBody {
    pub fn data(self) -> Result<LoanData, UseCaseError> {
        self.fields.data(None)
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "number is the installment on the screen, paid_installments + 1: it keeps a second click from paying the next one. category is of the group expense"
)]
pub struct PayLoanBody {
    #[schema(example = 13)]
    number: u16,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    amount: i64,
    #[serde(with = "business_date")]
    #[schema(value_type = String, format = Date)]
    date: Date,
    category: Uuid,
}

impl PayLoanBody {
    pub fn request(self, book_id: Uuid, loan_id: Uuid) -> Result<PayLoanRequest, UseCaseError> {
        Ok(PayLoanRequest {
            book_id,
            loan_id,
            number: self.number,
            category_id: self.category,
            date: self.date,
            amount: Amount::new("amount", self.amount)?,
        })
    }
}
