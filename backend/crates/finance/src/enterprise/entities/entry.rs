use std::fmt;

use shared_kernel::UseCaseError;
use time::Date;
use uuid::Uuid;

use super::{BookCatalog, BookRecord};
use crate::enterprise::value_objects::{
    Amount, EntryGroup, EntryOrigin, EntryStatus, Frequency, Month, PaymentMethod, text,
};

#[derive(Clone, PartialEq, Eq)]
pub struct EntryData {
    pub date: Date,
    pub description: String,
    pub category_id: Uuid,
    pub subcategory_id: Option<Uuid>,
    pub payment_method: PaymentMethod,
    pub account_id: Option<Uuid>,
    pub card_id: Option<Uuid>,
    pub amount: Amount,
    pub status: EntryStatus,
    pub frequency: Frequency,
    pub note: Option<String>,
    pub external_reference: Option<String>,
    pub origin: EntryOrigin,
    pub transfer_id: Option<Uuid>,
    pub invoice_payment_id: Option<Uuid>,
}

impl EntryData {
    pub fn card_kept_from(&self, previous: &Self) -> Option<Uuid> {
        let waits_again =
            self.status == EntryStatus::Pending && previous.status != EntryStatus::Pending;
        previous.card_id.filter(|_| !waits_again)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installment {
    pub series_id: Uuid,
    pub number: u16,
    pub count: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstallmentPart {
    pub date: Date,
    pub amount: Amount,
}

impl InstallmentPart {
    pub const MAX: u16 = 120;

    pub fn split(first: Date, total: Amount, parts: u16) -> Result<Vec<Self>, UseCaseError> {
        ensure_part_count(usize::from(parts))?;
        ensure_date(first)?;
        let amounts = total.split(parts)?;
        Ok((0..)
            .zip(amounts)
            .map(|(index, amount)| Self {
                date: Month::of(first).plus(index).same_day_as(first),
                amount,
            })
            .collect())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Entry(EntryRecord);

#[derive(Clone, PartialEq, Eq)]
pub struct EntryRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub book_id: Uuid,
    pub group: EntryGroup,
    pub installment: Option<Installment>,
    pub version: i32,
    pub data: EntryData,
}

impl Entry {
    pub fn new(catalog: &BookCatalog, data: EntryData) -> Result<Self, UseCaseError> {
        Self::create(catalog, data, None)
    }

    pub fn installments(
        catalog: &BookCatalog,
        data: EntryData,
        parts: &[InstallmentPart],
    ) -> Result<Vec<Self>, UseCaseError> {
        let count = ensure_part_count(parts.len())?;
        if count == 1 {
            let data = EntryData {
                date: parts[0].date,
                amount: parts[0].amount,
                ..data
            };
            return Ok(vec![Self::new(catalog, data)?]);
        }
        let series_id = Uuid::now_v7();
        (1..=count)
            .zip(parts)
            .map(|(number, part)| {
                let status = if number == 1 && data.card_id.is_none() {
                    data.status
                } else {
                    EntryStatus::Pending
                };
                let data = EntryData {
                    date: part.date,
                    amount: part.amount,
                    description: format!("{} ({number}/{count})", data.description.trim()),
                    status,
                    ..data.clone()
                };
                let installment = Installment {
                    series_id,
                    number,
                    count,
                };
                Self::create(catalog, data, Some(installment))
            })
            .collect()
    }

    fn create(
        catalog: &BookCatalog,
        data: EntryData,
        installment: Option<Installment>,
    ) -> Result<Self, UseCaseError> {
        let (group, data) = validated(catalog, data, None)?;
        Ok(Self(EntryRecord {
            id: Uuid::now_v7(),
            workspace_id: catalog.workspace_id,
            book_id: catalog.book_id,
            group,
            installment,
            version: 1,
            data,
        }))
    }

    pub fn restore(record: EntryRecord) -> Self {
        Self(record)
    }

    pub fn changed(
        &self,
        catalog: &BookCatalog,
        expected_version: i32,
        data: EntryData,
    ) -> Result<Self, UseCaseError> {
        if catalog.workspace_id != self.0.workspace_id || catalog.book_id != self.0.book_id {
            return Err(UseCaseError::NotFound("entry"));
        }
        if expected_version != self.0.version {
            return Err(UseCaseError::Conflict("entry".into()));
        }
        let (group, data) = validated(catalog, data, Some(&self.0.data))?;
        Ok(Self(EntryRecord {
            group,
            data,
            ..self.0.clone()
        }))
    }

    /// Still to be received or paid, and settled by itself: what is linked is settled by its own record, and a purchase
    /// on a card by its invoice.
    pub fn is_awaited(&self) -> bool {
        self.0.data.status == EntryStatus::Pending
            && !self.is_linked()
            && self.0.data.card_id.is_none()
    }

    pub fn is_awaited_commission(&self) -> bool {
        self.is_awaited() && matches!(self.0.data.origin, EntryOrigin::Commission(_))
    }

    /// What a line of this account may be said to pay, whatever its amount.
    pub fn is_awaited_in(&self, account_id: Uuid) -> bool {
        self.is_awaited_commission()
            && self.0.group.brings_money_in()
            && self.0.data.account_id.is_none_or(|id| id == account_id)
    }

    /// Money that came in without the commission it may be of: neither a transfer nor another commission.
    pub fn may_be_a_commission(&self) -> bool {
        self.0.group == EntryGroup::Income
            && self.0.data.status != EntryStatus::Cancelled
            && self.0.data.transfer_id.is_none()
            && !matches!(self.0.data.origin, EntryOrigin::Commission(_))
    }

    pub fn is_linked(&self) -> bool {
        self.0.data.transfer_id.is_some()
            || self.0.data.invoice_payment_id.is_some()
            || matches!(
                self.0.data.origin,
                EntryOrigin::Charge(_) | EntryOrigin::Loan(_) | EntryOrigin::CommissionShare(_)
            )
    }

    pub fn id(&self) -> Uuid {
        self.0.id
    }

    pub fn workspace_id(&self) -> Uuid {
        self.0.workspace_id
    }

    pub fn book_id(&self) -> Uuid {
        self.0.book_id
    }

    pub fn group(&self) -> EntryGroup {
        self.0.group
    }

    pub fn installment(&self) -> Option<Installment> {
        self.0.installment
    }

    pub fn version(&self) -> i32 {
        self.0.version
    }

    pub fn leaves_its_invoice(&self, after: &Self) -> bool {
        (self.0.data.date, self.0.data.card_id) != (after.0.data.date, after.0.data.card_id)
    }

    /// What it takes from an account or brings to it, and on which day. None while it touches none.
    pub fn account_effect(&self) -> Option<(Uuid, Date, Amount, bool)> {
        let data = self.data();
        let account_id = data.account_id?;
        (data.status == EntryStatus::Settled).then(|| {
            let brings_money_in = self.group().brings_money_in();
            (account_id, data.date, data.amount, brings_money_in)
        })
    }

    pub fn data(&self) -> &EntryData {
        &self.0.data
    }
}

impl fmt::Debug for Entry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Entry")
            .field("id", &self.0.id)
            .field("version", &self.0.version)
            .finish_non_exhaustive()
    }
}

fn ensure_part_count(parts: usize) -> Result<u16, UseCaseError> {
    u16::try_from(parts)
        .ok()
        .filter(|parts| (1..=InstallmentPart::MAX).contains(parts))
        .ok_or_else(|| UseCaseError::validation("installments", "Informe até 120 parcelas."))
}

fn ensure_date(date: Date) -> Result<(), UseCaseError> {
    if !Month::YEARS.contains(&date.year()) {
        return Err(UseCaseError::validation("date", "Informe uma data válida."));
    }
    Ok(())
}

fn chosen<'a, D: super::BookRecordData>(
    field: &str,
    id: Uuid,
    record: Option<&'a BookRecord<D>>,
    previous: Option<Uuid>,
) -> Result<&'a BookRecord<D>, UseCaseError> {
    record
        .filter(|record| !record.is_removed() || previous == Some(id))
        .ok_or_else(|| UseCaseError::validation(field, "Escolha uma opção deste livro."))
}

fn validated(
    catalog: &BookCatalog,
    data: EntryData,
    previous: Option<&EntryData>,
) -> Result<(EntryGroup, EntryData), UseCaseError> {
    ensure_date(data.date)?;
    let category = chosen(
        "category",
        data.category_id,
        catalog.category(data.category_id),
        previous.map(|data| data.category_id),
    )?;
    if let Some(id) = data.subcategory_id {
        let subcategory = chosen(
            "subcategory",
            id,
            catalog.subcategory(id),
            previous.and_then(|data| data.subcategory_id),
        )?;
        let owner = subcategory.data().category_id;
        if owner.is_some_and(|owner| owner != data.category_id) {
            return Err(UseCaseError::validation(
                "subcategory",
                "Escolha uma subcategoria desta categoria.",
            ));
        }
    }
    if let Some(id) = data.account_id {
        chosen(
            "account",
            id,
            catalog.account(id),
            previous.and_then(|data| data.account_id),
        )?;
    }
    let group = category.data().group;
    match (data.payment_method, data.card_id) {
        (PaymentMethod::CreditCard, None) => {
            return Err(UseCaseError::validation("card", "Escolha o cartão."));
        }
        (PaymentMethod::CreditCard, Some(id)) => {
            chosen(
                "card",
                id,
                catalog.card(id),
                previous.and_then(|previous| data.card_kept_from(previous)),
            )?;
            if group != EntryGroup::Expense {
                return Err(UseCaseError::validation(
                    "payment_method",
                    "Cartão de crédito só vale para gastos.",
                ));
            }
            if data.account_id.is_some() {
                return Err(UseCaseError::validation(
                    "account",
                    "Escolha a conta ou o cartão, não os dois.",
                ));
            }
        }
        (_, Some(_)) => {
            return Err(UseCaseError::validation(
                "card",
                "Só a forma Cartão de crédito usa cartão.",
            ));
        }
        (_, None) => {}
    }
    let settled_on_card = data.card_id.is_some() && data.status == EntryStatus::Settled;
    if settled_on_card != data.invoice_payment_id.is_some() {
        return Err(UseCaseError::validation(
            "status",
            "No cartão, o lançamento só é efetivado pelo pagamento da fatura.",
        ));
    }
    Ok((
        group,
        EntryData {
            description: text::required("description", &data.description, text::DESCRIPTION_MAX)?,
            note: text::note(data.note.as_deref())?,
            external_reference: text::external_reference(data.external_reference.as_deref())?,
            ..data
        },
    ))
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::enterprise::entities::{Category, SubcategoryData};
    use crate::test_support::{Catalog, cents};

    fn field(result: Result<impl Sized, UseCaseError>) -> Option<String> {
        result.err().and_then(|error| error.body().error.field)
    }

    #[test]
    fn the_group_comes_from_the_category_and_texts_are_trimmed() {
        let catalog = Catalog::new();
        let entry = Entry::new(
            &catalog.book,
            EntryData {
                description: "  Venda  ".into(),
                note: Some(" ".into()),
                ..catalog.entry(EntryGroup::Income)
            },
        )
        .unwrap();
        assert_eq!(entry.group(), EntryGroup::Income);
        assert_eq!(entry.data().description, "Venda");
        assert_eq!(entry.data().note, None);
        assert_eq!(entry.book_id(), catalog.book.book_id);
        assert_eq!(entry.version(), 1);
        assert!(!format!("{entry:?}").contains("Venda"));
    }

    #[test]
    fn a_reference_of_another_book_is_refused_on_its_field() {
        let catalog = Catalog::new();
        let other = Catalog::new();
        let base = catalog.entry(EntryGroup::Expense);
        for (expected, data) in [
            (
                "category",
                EntryData {
                    category_id: other.category(EntryGroup::Expense),
                    ..base.clone()
                },
            ),
            (
                "subcategory",
                EntryData {
                    subcategory_id: Some(other.subcategory),
                    ..base.clone()
                },
            ),
            (
                "account",
                EntryData {
                    account_id: Some(other.account),
                    ..base.clone()
                },
            ),
            (
                "card",
                EntryData {
                    card_id: Some(other.card),
                    ..catalog.card_entry()
                },
            ),
        ] {
            assert_eq!(
                field(Entry::new(&catalog.book, data)).as_deref(),
                Some(expected)
            );
        }
        let mut mixed = catalog.book.clone();
        mixed.categories.extend(other.book.categories.clone());
        let data = EntryData {
            category_id: other.category(EntryGroup::Expense),
            ..base
        };
        assert_eq!(
            field(Entry::new(&mixed, data)).as_deref(),
            Some("category"),
            "a catalog mixed by mistake"
        );
    }

    #[test]
    fn a_subcategory_belongs_to_the_category_or_to_the_whole_book() {
        let mut catalog = Catalog::new();
        let base = catalog.entry(EntryGroup::Expense);
        for (category_id, accepted) in [
            (None, true),
            (Some(base.category_id), true),
            (Some(catalog.category(EntryGroup::Income)), false),
        ] {
            let subcategory = BookRecord::new(
                catalog.book.workspace_id,
                catalog.book.book_id,
                SubcategoryData {
                    category_id,
                    name: "Subcategoria".into(),
                },
            )
            .unwrap();
            let data = EntryData {
                subcategory_id: Some(subcategory.id()),
                ..base.clone()
            };
            catalog.book.subcategories.push(subcategory);
            assert_eq!(Entry::new(&catalog.book, data).is_ok(), accepted);
        }
    }

    #[test]
    fn a_removed_category_stays_in_its_entries_and_is_not_offered_to_others() {
        let mut catalog = Catalog::new();
        let entry = Entry::new(&catalog.book, catalog.entry(EntryGroup::Expense)).unwrap();
        catalog.book.categories = catalog
            .book
            .categories
            .iter()
            .map(|category| {
                Category::restore(
                    category.id(),
                    category.workspace_id(),
                    category.book_id(),
                    category.data().clone(),
                    2,
                    true,
                )
            })
            .collect();

        let kept = entry.changed(&catalog.book, 1, entry.data().clone());
        assert!(kept.is_ok());
        let moved = EntryData {
            category_id: catalog.category(EntryGroup::Income),
            ..entry.data().clone()
        };
        assert_eq!(
            field(entry.changed(&catalog.book, 1, moved)).as_deref(),
            Some("category")
        );
        assert_eq!(
            field(Entry::new(&catalog.book, entry.data().clone())).as_deref(),
            Some("category")
        );
    }

    #[test]
    fn a_credit_card_needs_a_card_takes_only_expenses_and_no_account() {
        let catalog = Catalog::new();
        let card = catalog.card_entry();
        assert!(Entry::new(&catalog.book, card.clone()).is_ok());
        for group in EntryGroup::ALL {
            let data = EntryData {
                category_id: catalog.category(*group),
                ..card.clone()
            };
            assert_eq!(
                Entry::new(&catalog.book, data).is_ok(),
                *group == EntryGroup::Expense
            );
        }
        for method in PaymentMethod::ALL {
            for card_id in [None, Some(catalog.card)] {
                let data = EntryData {
                    payment_method: *method,
                    card_id,
                    ..card.clone()
                };
                let expected = card_id.is_some() == (*method == PaymentMethod::CreditCard);
                let result = Entry::new(&catalog.book, data);
                assert_eq!(result.is_ok(), expected, "{method:?}");
                assert!(expected || field(result).as_deref() == Some("card"));
            }
        }
        let both = EntryData {
            account_id: Some(catalog.account),
            ..card
        };
        assert_eq!(
            field(Entry::new(&catalog.book, both)).as_deref(),
            Some("account")
        );
    }

    #[test]
    fn a_card_entry_is_settled_only_by_an_invoice_payment() {
        let catalog = Catalog::new();
        for (data, payment, status, accepted) in [
            (catalog.card_entry(), None, EntryStatus::Pending, true),
            (catalog.card_entry(), None, EntryStatus::Cancelled, true),
            (catalog.card_entry(), None, EntryStatus::Settled, false),
            (
                catalog.card_entry(),
                Some(Uuid::now_v7()),
                EntryStatus::Settled,
                true,
            ),
            (
                catalog.card_entry(),
                Some(Uuid::now_v7()),
                EntryStatus::Pending,
                false,
            ),
            (
                catalog.entry(EntryGroup::Expense),
                Some(Uuid::now_v7()),
                EntryStatus::Settled,
                false,
            ),
        ] {
            let data = EntryData {
                status,
                invoice_payment_id: payment,
                ..data
            };
            assert_eq!(Entry::new(&catalog.book, data).is_ok(), accepted);
        }
    }

    #[test]
    fn invalid_texts_and_dates_are_refused_on_their_field() {
        let catalog = Catalog::new();
        let base = catalog.entry(EntryGroup::Expense);
        for (expected, data) in [
            (
                "description",
                EntryData {
                    description: " ".into(),
                    ..base.clone()
                },
            ),
            (
                "note",
                EntryData {
                    note: Some("a".repeat(2_001)),
                    ..base.clone()
                },
            ),
            (
                "external_reference",
                EntryData {
                    external_reference: Some("a".repeat(101)),
                    ..base.clone()
                },
            ),
            (
                "date",
                EntryData {
                    date: date!(0202 - 01 - 01),
                    ..base.clone()
                },
            ),
        ] {
            assert_eq!(
                field(Entry::new(&catalog.book, data)).as_deref(),
                Some(expected)
            );
        }
    }

    #[test]
    fn splitting_creates_numbered_parts_one_month_apart_and_only_the_first_keeps_the_status() {
        let catalog = Catalog::new();
        let parts = InstallmentPart::split(date!(2025 - 10 - 31), cents(100_000), 3).unwrap();
        let data = EntryData {
            description: "Comissão ".into(),
            status: EntryStatus::Settled,
            ..catalog.entry(EntryGroup::Income)
        };
        let entries = Entry::installments(&catalog.book, data, &parts).unwrap();
        let summary: Vec<_> = entries
            .iter()
            .map(|entry| {
                let data = entry.data();
                (
                    data.description.as_str(),
                    data.date,
                    data.amount.cents(),
                    data.status,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                (
                    "Comissão (1/3)",
                    date!(2025 - 10 - 31),
                    33_334,
                    EntryStatus::Settled
                ),
                (
                    "Comissão (2/3)",
                    date!(2025 - 11 - 30),
                    33_333,
                    EntryStatus::Pending
                ),
                (
                    "Comissão (3/3)",
                    date!(2025 - 12 - 31),
                    33_333,
                    EntryStatus::Pending
                ),
            ]
        );
        let first = entries[0].installment().unwrap();
        for (number, entry) in (1..).zip(&entries) {
            assert_eq!(
                entry.installment(),
                Some(Installment {
                    series_id: first.series_id,
                    number,
                    count: 3
                })
            );
        }
    }

    #[test]
    fn on_a_card_every_part_waits_for_its_invoice() {
        let catalog = Catalog::new();
        let parts = InstallmentPart::split(date!(2025 - 10 - 31), cents(100_000), 2).unwrap();
        let data = EntryData {
            status: EntryStatus::Settled,
            ..catalog.card_entry()
        };
        let entries = Entry::installments(&catalog.book, data, &parts).unwrap();
        assert!(
            entries
                .iter()
                .all(|entry| entry.data().status == EntryStatus::Pending)
        );
    }

    #[test]
    fn a_single_part_is_a_plain_entry_and_the_limits_are_refused_on_installments() {
        let catalog = Catalog::new();
        let parts = InstallmentPart::split(date!(2025 - 10 - 31), cents(500), 1).unwrap();
        let entries =
            Entry::installments(&catalog.book, catalog.entry(EntryGroup::Income), &parts).unwrap();
        assert_eq!(entries[0].installment(), None);
        assert_eq!(entries[0].data().description, "Lançamento");
        for parts in [0, 121, u16::MAX] {
            let split = InstallmentPart::split(date!(2025 - 10 - 31), cents(500_000), parts);
            assert_eq!(field(split).as_deref(), Some("installments"));
        }
        let last = InstallmentPart::split(date!(2199 - 12 - 31), cents(500_000), 120).unwrap();
        let refused = Entry::installments(&catalog.book, catalog.entry(EntryGroup::Income), &last);
        assert_eq!(field(refused).as_deref(), Some("date"));
    }

    #[test]
    fn linked_entries_are_the_ones_another_action_controls() {
        let catalog = Catalog::new();
        let base = catalog.entry(EntryGroup::Expense);
        let id = Uuid::now_v7();
        for (origin, transfer_id, linked) in [
            (EntryOrigin::Manual, None, false),
            (EntryOrigin::Statement, None, false),
            (EntryOrigin::Commission(id), None, false),
            (EntryOrigin::Transfer, None, false),
            (EntryOrigin::Statement, Some(id), true),
            (EntryOrigin::Charge(id), None, true),
            (EntryOrigin::Loan(id), None, true),
            (EntryOrigin::CommissionShare(id), None, true),
        ] {
            let data = EntryData {
                origin,
                transfer_id,
                ..base.clone()
            };
            let entry = Entry::new(&catalog.book, data).unwrap();
            assert_eq!(entry.is_linked(), linked, "{origin:?}");
        }
        let paid = EntryData {
            status: EntryStatus::Settled,
            invoice_payment_id: Some(id),
            ..catalog.card_entry()
        };
        assert!(Entry::new(&catalog.book, paid).unwrap().is_linked());
    }

    #[test]
    fn a_change_from_an_old_version_is_a_conflict_even_when_nothing_differs() {
        let catalog = Catalog::new();
        let entry = Entry::new(&catalog.book, catalog.entry(EntryGroup::Expense)).unwrap();
        for version in [0, 2] {
            let refused = entry.changed(&catalog.book, version, entry.data().clone());
            assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        }
    }

    #[test]
    fn a_removed_card_keeps_its_entries_and_none_of_them_waits_again() {
        let mut catalog = Catalog::new();
        let entry = |status, invoice_payment_id| {
            let data = EntryData {
                status,
                invoice_payment_id,
                ..catalog.card_entry()
            };
            Entry::new(&catalog.book, data).unwrap()
        };
        let cancelled = entry(EntryStatus::Cancelled, None);
        let paid = entry(EntryStatus::Settled, Some(Uuid::now_v7()));
        let card = catalog.book.cards.remove(0);
        let removed = BookRecord::restore(
            card.id(),
            card.workspace_id(),
            card.book_id(),
            card.data().clone(),
            2,
            true,
        );
        catalog.book.cards.push(removed);
        for entry in [cancelled, paid] {
            let noted = EntryData {
                note: Some("Nota".into()),
                ..entry.data().clone()
            };
            assert!(entry.changed(&catalog.book, 1, noted).is_ok());
            let waiting = EntryData {
                status: EntryStatus::Pending,
                invoice_payment_id: None,
                ..entry.data().clone()
            };
            let refused = entry.changed(&catalog.book, 1, waiting);
            assert_eq!(field(refused).as_deref(), Some("card"));
        }
    }

    #[test]
    fn an_entry_does_not_change_with_the_catalog_of_another_book() {
        let catalog = Catalog::new();
        let entry = Entry::new(&catalog.book, catalog.entry(EntryGroup::Expense)).unwrap();
        let other = Catalog::new();
        let refused = entry.changed(&other.book, 1, other.entry(EntryGroup::Expense));
        assert!(matches!(refused, Err(UseCaseError::NotFound("entry"))));
    }
}
