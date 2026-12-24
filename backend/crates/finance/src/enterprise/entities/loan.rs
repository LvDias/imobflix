use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use super::{BookCatalog, BookRecord, BookRecordData, Entry, EntryData};
use crate::enterprise::value_objects::{
    Amount, BillingDay, EntryGroup, EntryOrigin, EntryStatus, Frequency, Month, MonthlyRate,
    PaymentMethod, text,
};

pub type Loan = BookRecord<LoanData>;

#[derive(Clone, PartialEq, Eq)]
pub struct LoanData {
    pub name: String,
    pub installment: Amount,
    pub total_installments: u16,
    pub paid_installments: u16,
    pub next_due_on: Date,
    pub due_day: Option<BillingDay>,
    pub monthly_rate: Option<MonthlyRate>,
    pub external_reference: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoanPayment {
    pub id: Uuid,
    pub number: u16,
    pub entry_id: Uuid,
    pub date: Date,
    pub amount: Amount,
}

impl LoanData {
    pub const MAX_INSTALLMENTS: u16 = 600;

    pub fn due_day(&self) -> BillingDay {
        self.due_day
            .unwrap_or_else(|| BillingDay::of(self.next_due_on))
    }
}

impl BookRecordData for LoanData {
    fn validated(self) -> Result<Self, UseCaseError> {
        if !(1..=Self::MAX_INSTALLMENTS).contains(&self.total_installments) {
            return Err(UseCaseError::validation(
                "total_installments",
                "Informe de 1 a 600 parcelas.",
            ));
        }
        if self.paid_installments > self.total_installments {
            return Err(UseCaseError::validation(
                "paid_installments",
                "Não pode passar do total de parcelas.",
            ));
        }
        if !Month::YEARS.contains(&self.next_due_on.year()) {
            return Err(UseCaseError::validation(
                "next_due_on",
                "Informe uma data válida.",
            ));
        }
        let due_day = self.due_day();
        if Month::of(self.next_due_on).on(due_day) != self.next_due_on {
            return Err(UseCaseError::validation(
                "due_day",
                "O dia não combina com o vencimento da próxima parcela.",
            ));
        }
        Ok(Self {
            due_day: Some(due_day),
            name: text::required("name", &self.name, text::NAME_MAX)?,
            external_reference: text::optional(
                "external_reference",
                self.external_reference.as_deref(),
                text::EXTERNAL_REFERENCE_MAX,
            )?,
            ..self
        })
    }
}

impl Loan {
    pub fn remaining(&self) -> u16 {
        self.data()
            .total_installments
            .saturating_sub(self.data().paid_installments)
    }

    pub fn outstanding(&self) -> i64 {
        let installment = self.data().installment.cents();
        match self.data().monthly_rate {
            Some(rate) => rate.present_value(installment, self.remaining()),
            None => installment * i64::from(self.remaining()),
        }
    }

    pub fn paid(
        &self,
        catalog: &BookCatalog,
        number: u16,
        category_id: Uuid,
        date: Date,
        amount: Amount,
    ) -> Result<(Self, LoanPayment, Entry), UseCaseError> {
        let data = self.data();
        if number <= data.paid_installments {
            return Err(UseCaseError::Refused(
                "Esta parcela já foi registrada.".into(),
            ));
        }
        if self.remaining() == 0 || number > data.paid_installments + 1 {
            return Err(UseCaseError::Conflict("loan".into()));
        }
        let entry = Entry::new(
            catalog,
            EntryData {
                date,
                description: format!("{} ({number}/{})", data.name, data.total_installments),
                category_id,
                subcategory_id: None,
                payment_method: PaymentMethod::Other,
                account_id: None,
                card_id: None,
                amount,
                status: EntryStatus::Settled,
                frequency: Frequency::Monthly,
                note: None,
                external_reference: None,
                origin: EntryOrigin::Loan(self.id()),
                transfer_id: None,
                invoice_payment_id: None,
            },
        )?;
        if entry.group() != EntryGroup::Expense {
            return Err(UseCaseError::validation(
                "category",
                "Escolha uma categoria de gasto.",
            ));
        }
        let payment = LoanPayment {
            id: Uuid::now_v7(),
            number,
            entry_id: entry.id(),
            date,
            amount,
        };
        Ok((self.moved(number, 1), payment, entry))
    }

    pub fn payment_undone(&self, payment: &LoanPayment) -> Result<Self, UseCaseError> {
        if payment.number != self.data().paid_installments {
            return Err(UseCaseError::Refused(
                "O número de parcelas pagas foi alterado depois deste registro. Corrija-o no \
                 empréstimo antes de desfazer."
                    .into(),
            ));
        }
        Ok(self.moved(payment.number - 1, -1))
    }

    fn moved(&self, paid_installments: u16, months: i32) -> Self {
        let data = self.data();
        let next_due_on = Month::of(data.next_due_on).plus(months).on(data.due_day());
        Self::restore(
            self.id(),
            self.workspace_id(),
            self.book_id(),
            LoanData {
                paid_installments,
                next_due_on,
                ..data.clone()
            },
            self.version() + 1,
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::test_support::{Catalog, cents, loan_data};

    fn loan(catalog: &Catalog, data: LoanData) -> Loan {
        Loan::new(catalog.book.workspace_id, catalog.book.book_id, data).unwrap()
    }

    fn rate(value: &str) -> Option<MonthlyRate> {
        Some(MonthlyRate::parse("monthly_rate", value).unwrap())
    }

    #[test]
    fn owes_the_present_value_or_the_simple_sum_without_a_rate() {
        let catalog = Catalog::new();
        for (monthly_rate, paid_installments, expected) in [
            (rate("1.5"), 30, 1_959_070),
            (rate("0"), 30, 2_250_000),
            (None, 30, 2_250_000),
            (rate("1.5"), 48, 0),
            (None, 48, 0),
        ] {
            let data = LoanData {
                monthly_rate,
                paid_installments,
                ..loan_data()
            };
            assert_eq!(loan(&catalog, data).outstanding(), expected);
        }
    }

    #[test]
    fn refuses_counts_and_dates_out_of_range_on_their_field() {
        let base = loan_data();
        for (data, field) in [
            (
                LoanData {
                    total_installments: 0,
                    paid_installments: 0,
                    ..base.clone()
                },
                "total_installments",
            ),
            (
                LoanData {
                    total_installments: 601,
                    ..base.clone()
                },
                "total_installments",
            ),
            (
                LoanData {
                    paid_installments: 49,
                    ..base.clone()
                },
                "paid_installments",
            ),
            (
                LoanData {
                    next_due_on: date!(1899 - 12 - 31),
                    ..base.clone()
                },
                "next_due_on",
            ),
            (
                LoanData {
                    name: " ".into(),
                    ..base
                },
                "name",
            ),
        ] {
            let error = data.validated().err().unwrap().body().error;
            assert_eq!(error.field.as_deref(), Some(field));
        }
    }

    #[test]
    fn the_typed_day_comes_back_after_a_short_month_and_has_to_fit_the_date() {
        let catalog = Catalog::new();
        let on = |next_due_on, day| LoanData {
            next_due_on,
            due_day: Some(BillingDay::new("due_day", day).unwrap()),
            ..loan_data()
        };
        for (day, expected) in [
            (28, date!(2027 - 03 - 28)),
            (30, date!(2027 - 03 - 30)),
            (31, date!(2027 - 03 - 31)),
        ] {
            let loan = loan(&catalog, on(date!(2027 - 02 - 28), day));
            assert_eq!(loan.moved(31, 1).data().next_due_on, expected);
        }
        for (date, day) in [
            (date!(2027 - 02 - 28), 27),
            (date!(2027 - 02 - 27), 31),
            (date!(2027 - 03 - 30), 31),
        ] {
            let error = on(date, day).validated().err().unwrap().body().error;
            assert_eq!(error.field.as_deref(), Some("due_day"));
        }
    }

    #[test]
    fn a_payment_and_its_undoing_keep_the_original_day_and_the_values() {
        let catalog = Catalog::new();
        let category = catalog.category(EntryGroup::Expense);
        let first = loan(
            &catalog,
            LoanData {
                next_due_on: date!(2026 - 01 - 31),
                due_day: None,
                ..loan_data()
            },
        );
        let pay = |loan: &Loan, number| {
            loan.paid(
                &catalog.book,
                number,
                category,
                date!(2026 - 01 - 15),
                cents(120_000),
            )
            .unwrap()
        };
        let (second, payment, entry) = pay(&first, 31);
        assert_eq!(second.data().next_due_on, date!(2026 - 02 - 28));
        assert_eq!(second.data().paid_installments, 31);
        assert_eq!(second.data().installment, first.data().installment);
        assert_eq!(entry.data().description, "Carro (31/48)");
        assert_eq!(entry.data().origin, EntryOrigin::Loan(first.id()));
        assert_eq!(entry.data().status, EntryStatus::Settled);
        assert_eq!(payment.entry_id, entry.id());
        let (third, _, _) = pay(&second, 32);
        assert_eq!(third.data().next_due_on, date!(2026 - 03 - 31));

        let undone = second.payment_undone(&payment).unwrap();
        assert!(undone.data() == first.data());
        assert_eq!(undone.version(), 3);
        let refused = third.payment_undone(&payment);
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    }

    #[test]
    fn only_the_next_installment_is_paid_and_only_as_an_expense() {
        let catalog = Catalog::new();
        let pay = |data, number, group| {
            loan(&catalog, data).paid(
                &catalog.book,
                number,
                catalog.category(group),
                date!(2026 - 01 - 15),
                cents(1),
            )
        };
        let expense = EntryGroup::Expense;
        let repeated = pay(loan_data(), 30, expense);
        assert!(matches!(repeated, Err(UseCaseError::Refused(_))));
        let ahead = pay(loan_data(), 32, expense);
        assert!(matches!(ahead, Err(UseCaseError::Conflict(_))));
        let settled = LoanData {
            paid_installments: 48,
            ..loan_data()
        };
        let beyond = pay(settled, 49, expense);
        assert!(matches!(beyond, Err(UseCaseError::Conflict(_))));
        for group in EntryGroup::ALL.iter().filter(|group| **group != expense) {
            let error = pay(loan_data(), 31, *group).err().unwrap().body().error;
            assert_eq!(error.field.as_deref(), Some("category"));
        }
    }
}
