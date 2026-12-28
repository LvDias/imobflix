use shared_kernel::UseCaseError;
use time::{Date, Duration};
use uuid::Uuid;

use super::{BookCatalog, BookRecord, BookRecordData, Entry, EntryData};
use crate::enterprise::value_objects::{
    Amount, ChargeSchedule, EntryGroup, EntryOrigin, EntryStatus, Month, PaymentMethod, text,
};

const ENTERING_DAYS: Duration = Duration::days(7);

pub type RecurringCharge = BookRecord<ChargeData>;

#[derive(Clone, PartialEq, Eq)]
pub struct ChargeData {
    pub name: String,
    pub payment_method: PaymentMethod,
    pub card_id: Option<Uuid>,
    pub amount: Amount,
    pub schedule: ChargeSchedule,
    pub category_id: Uuid,
    pub subcategory_id: Option<Uuid>,
    pub responsible_id: Uuid,
    pub is_active: bool,
    pub notify: bool,
    pub starts_on: Date,
    pub paid_until: Option<Date>,
    pub ended_on: Option<Date>,
    pub external_reference: Option<String>,
    pub enters_on_due: bool,
    /// The first day whose due date may still enter the book. None: never marked.
    pub enters_from: Option<Date>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeStatus {
    UpToDate,
    Due,
    Late,
    Ended,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargePayment {
    pub id: Uuid,
    pub charge_id: Uuid,
    pub due_date: Date,
    pub previous_paid_until: Option<Date>,
    pub entry_id: Uuid,
}

impl BookRecordData for ChargeData {
    fn validated(self) -> Result<Self, UseCaseError> {
        if self
            .paid_until
            .is_some_and(|date| !Month::YEARS.contains(&date.year()))
        {
            return Err(UseCaseError::validation(
                "paid_until",
                "Informe uma data válida.",
            ));
        }
        Ok(Self {
            name: text::required("name", &self.name, text::NAME_MAX)?,
            external_reference: text::external_reference(self.external_reference.as_deref())?,
            ..self
        })
    }
}

impl ChargeData {
    pub fn next_due_date(&self) -> Date {
        match self.paid_until {
            Some(date) => self.schedule.first_due_after(date),
            None => self.schedule.first_due_from(self.starts_on),
        }
    }

    pub fn next_notice_date(&self) -> Date {
        self.schedule.notice_for(self.next_due_date())
    }

    pub fn status(&self, today: Date) -> ChargeStatus {
        if self.ended_on.is_some() {
            ChargeStatus::Ended
        } else if self.next_due_date() < today {
            ChargeStatus::Late
        } else if self.next_notice_date() <= today {
            ChargeStatus::Due
        } else {
            ChargeStatus::UpToDate
        }
    }

    pub fn gives_notice(&self, today: Date) -> bool {
        self.is_active
            && self.notify
            && matches!(self.status(today), ChargeStatus::Due | ChargeStatus::Late)
    }

    pub fn late_count(&self, today: Date) -> u32 {
        let until = self.ended_on.unwrap_or(today);
        self.schedule.due_dates_between(self.next_due_date(), until)
    }

    pub fn late_total(&self, today: Date) -> i64 {
        i64::from(self.late_count(today)) * self.amount.cents()
    }

    /// The due date whose expense enters the book now. On a card it would be taken as paid, so an older one comes first.
    pub fn due_to_enter(&self, today: Date) -> Option<Date> {
        if !self.enters_on_due || !self.is_active || self.ended_on.is_some() {
            return None;
        }
        let next = self.next_due_date();
        let from = self
            .enters_from?
            .max(today.saturating_sub(ENTERING_DAYS))
            .max(next);
        let due = self.schedule.first_due_from(from);
        (due <= today && (self.card_id.is_none() || due == next)).then_some(due)
    }

    /// Marked now, or active again now: what was due before does not enter.
    pub fn entering_from(self, today: Date) -> Self {
        if !self.enters_on_due {
            return self;
        }
        Self {
            enters_from: self.enters_from.max(Some(today)),
            ..self
        }
    }

    /// Whether an expense that waits is of a month that this charge no longer owes.
    pub fn is_past(&self, waiting: &Entry) -> bool {
        Month::of(waiting.data().date) < Month::of(self.next_due_date())
    }

    pub fn check_references(&self, catalog: &BookCatalog) -> Result<(), UseCaseError> {
        let category = catalog.category(self.category_id);
        if category.is_some_and(|category| category.data().group != EntryGroup::Expense) {
            return Err(UseCaseError::validation(
                "category",
                "Escolha uma categoria de gasto.",
            ));
        }
        Entry::new(catalog, self.expense(None, self.starts_on, self.amount)).map(|_| ())
    }

    fn expense(&self, charge_id: Option<Uuid>, date: Date, amount: Amount) -> EntryData {
        EntryData {
            date,
            description: self.name.clone(),
            category_id: self.category_id,
            subcategory_id: self.subcategory_id,
            payment_method: self.payment_method,
            account_id: None,
            card_id: self.card_id,
            amount,
            status: if self.card_id.is_some() {
                EntryStatus::Pending
            } else {
                EntryStatus::Settled
            },
            frequency: self.schedule.frequency(),
            note: None,
            external_reference: None,
            origin: charge_id.map_or(EntryOrigin::Manual, EntryOrigin::Charge),
            transfer_id: None,
            invoice_payment_id: None,
        }
    }
}

impl RecurringCharge {
    pub fn changed(&self, data: ChargeData) -> Result<Self, UseCaseError> {
        Ok(Self::restore(
            self.id(),
            self.workspace_id(),
            self.book_id(),
            data.validated()?,
            self.version() + 1,
            false,
        ))
    }

    pub fn paid(
        &self,
        catalog: &BookCatalog,
        date: Date,
        amount: Amount,
    ) -> Result<(Self, ChargePayment, Entry), UseCaseError> {
        let entry = Entry::new(catalog, self.data().expense(Some(self.id()), date, amount))?;
        let due_date = self.data().next_due_date();
        let payment = ChargePayment {
            id: Uuid::now_v7(),
            charge_id: self.id(),
            due_date,
            previous_paid_until: self.data().paid_until,
            entry_id: entry.id(),
        };
        let after = self.changed(ChargeData {
            paid_until: Some(due_date),
            ..self.data().clone()
        })?;
        Ok((after, payment, entry))
    }

    /// The payment of a due date whose expense already waits in the book: that one is settled, and keeps its category and note.
    pub fn paid_with(
        &self,
        catalog: &BookCatalog,
        waiting: &Entry,
        date: Date,
        amount: Amount,
    ) -> Result<(Self, ChargePayment, Entry), UseCaseError> {
        let (after, payment, entry) = self.paid(catalog, date, amount)?;
        let kept = waiting.data();
        let data = EntryData {
            category_id: kept.category_id,
            subcategory_id: kept.subcategory_id,
            note: kept.note.clone(),
            ..entry.data().clone()
        };
        let payment = ChargePayment {
            entry_id: waiting.id(),
            ..payment
        };
        let entry = waiting.changed(catalog, waiting.version(), data)?;
        Ok((after, payment, entry))
    }

    /// The expense waits and the charge stays unpaid. On a card only the invoice is paid, so there it is the payment.
    pub fn entered(
        &self,
        catalog: &BookCatalog,
        due_date: Date,
    ) -> Result<(Self, Option<ChargePayment>, Entry), UseCaseError> {
        let amount = self.data().amount;
        let marked = self.changed(ChargeData {
            enters_from: Some(Month::of(due_date).plus(1).first_day()),
            ..self.data().clone()
        })?;
        if self.data().card_id.is_some() {
            let (paid, payment, entry) = self.paid(catalog, due_date, amount)?;
            let after = self.changed(ChargeData {
                paid_until: paid.data().paid_until,
                ..marked.data().clone()
            })?;
            return Ok((after, Some(payment), entry));
        }
        let data = EntryData {
            status: EntryStatus::Pending,
            ..self.data().expense(Some(self.id()), due_date, amount)
        };
        Ok((marked, None, Entry::new(catalog, data)?))
    }

    pub fn payment_undone(
        &self,
        payment: &ChargePayment,
        today: Date,
    ) -> Result<Self, UseCaseError> {
        // Its day came: who undid it records it, or the routine would undo the undoing.
        let next_month = Month::of(payment.due_date).plus(1).first_day();
        let data = ChargeData {
            paid_until: payment.previous_paid_until,
            enters_from: self.data().enters_from.map(|from| {
                if payment.due_date <= today {
                    from.max(next_month)
                } else {
                    from
                }
            }),
            ..self.data().clone()
        };
        if self.data().paid_until != Some(payment.due_date)
            || data.next_due_date() != payment.due_date
        {
            return Err(UseCaseError::Refused(
                "O vencimento ou o “Pago até” desta cobrança mudou depois deste pagamento. \
                 Volte ao que era para desfazer."
                    .into(),
            ));
        }
        self.changed(data)
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::test_support::{Catalog, cents, charge_data};

    const TODAY: Date = date!(2026 - 01 - 15);

    #[test]
    fn the_state_goes_from_up_to_date_to_due_to_late() {
        let catalog = Catalog::new();
        let data = ChargeData {
            paid_until: Some(date!(2025 - 12 - 10)),
            ..charge_data(&catalog)
        };
        for (today, status, late) in [
            (date!(2026 - 01 - 04), ChargeStatus::UpToDate, 0),
            (date!(2026 - 01 - 05), ChargeStatus::Due, 0),
            (date!(2026 - 01 - 10), ChargeStatus::Due, 0),
            (date!(2026 - 01 - 11), ChargeStatus::Late, 1),
            (date!(2026 - 02 - 10), ChargeStatus::Late, 1),
            (date!(2026 - 02 - 11), ChargeStatus::Late, 2),
        ] {
            assert_eq!(data.status(today), status, "{today}");
            assert_eq!(data.late_count(today), late, "{today}");
            assert_eq!(data.late_total(today), i64::from(late) * 15_000);
            assert_eq!(data.gives_notice(today), status != ChargeStatus::UpToDate);
        }
    }

    #[test]
    fn without_paid_until_the_first_cycle_is_the_next_due_date_and_does_not_move() {
        let catalog = Catalog::new();
        for (starts_on, first) in [
            (date!(2026 - 01 - 10), date!(2026 - 01 - 10)),
            (date!(2026 - 01 - 15), date!(2026 - 02 - 10)),
        ] {
            let data = ChargeData {
                starts_on,
                ..charge_data(&catalog)
            };
            assert_eq!(data.next_due_date(), first);
            assert_eq!(data.late_count(starts_on), 0);
            assert!(data.late_count(date!(2026 - 03 - 15)) > 0);
        }
    }

    #[test]
    fn a_deactivated_charge_keeps_adding_and_an_ended_one_stops_on_that_day() {
        let catalog = Catalog::new();
        let deactivated = ChargeData {
            is_active: false,
            paid_until: Some(date!(2025 - 10 - 10)),
            ..charge_data(&catalog)
        };
        assert_eq!(deactivated.late_count(TODAY), 3);
        assert_eq!(deactivated.status(TODAY), ChargeStatus::Late);
        assert!(!deactivated.gives_notice(TODAY));
        let silent = ChargeData {
            is_active: true,
            notify: false,
            ..deactivated.clone()
        };
        assert!(!silent.gives_notice(TODAY));
        for (ended_on, late) in [(date!(2025 - 12 - 10), 1), (date!(2025 - 12 - 11), 2)] {
            let ended = ChargeData {
                is_active: true,
                ended_on: Some(ended_on),
                ..deactivated.clone()
            };
            assert_eq!(ended.late_count(TODAY), late);
            assert_eq!(ended.status(TODAY), ChargeStatus::Ended);
            assert!(!ended.gives_notice(ended_on));
        }
    }

    #[test]
    fn a_payment_is_undone_only_while_it_goes_back_to_its_own_due_date() {
        let catalog = Catalog::new();
        let data = ChargeData {
            paid_until: Some(date!(2025 - 11 - 10)),
            ..charge_data(&catalog)
        };
        let charge = RecurringCharge::new(
            catalog.book.workspace_id,
            catalog.book.book_id,
            data.clone(),
        )
        .unwrap();
        let (paid, payment, entry) = charge.paid(&catalog.book, TODAY, cents(9_000)).unwrap();
        assert_eq!(payment.due_date, date!(2025 - 12 - 10));
        assert_eq!(paid.data().next_due_date(), date!(2026 - 01 - 10));
        assert_eq!(entry.data().origin, EntryOrigin::Charge(charge.id()));
        assert_eq!(entry.data().status, EntryStatus::Settled);
        let undone = paid.payment_undone(&payment, TODAY).unwrap();
        assert!(*undone.data() == data);

        let moved = |change: ChargeData| {
            paid.changed(change)
                .unwrap()
                .payment_undone(&payment, TODAY)
        };
        let later = ChargeData {
            paid_until: Some(date!(2026 - 01 - 10)),
            ..paid.data().clone()
        };
        let another_day = ChargeData {
            schedule: crate::test_support::monthly(15, 5),
            ..paid.data().clone()
        };
        for change in [later, another_day] {
            assert!(matches!(moved(change), Err(UseCaseError::Refused(_))));
        }
    }
}
