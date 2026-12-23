use std::collections::BTreeMap;

use uuid::Uuid;

use super::desk::paired_cents;
use super::year::{Year, day};
use crate::application::usecases::charge::list::{ListChargesRequest, ListChargesUseCase};
use crate::application::usecases::loan::list::{ListLoansRequest, ListLoansUseCase};
use crate::enterprise::entities::{ChargeStatus, InvoiceStatus, Payoff, Statement, Totals};
use crate::enterprise::value_objects::{BookKind, BudgetStatus, EntryGroup, Month, OpeningSource};
use crate::test_support::fictional_year::{TODAY, expected_table, reais};

const KINDS: [(BookKind, &str); 2] = [(BookKind::Business, "PJ"), (BookKind::Personal, "PF")];

type Lines = Vec<Vec<i64>>;

pub fn line(statement: &Statement, part: fn(&Totals) -> i64) -> Vec<i64> {
    let group = |group| part(&statement.group(group));
    vec![
        group(EntryGroup::Income),
        group(EntryGroup::Expense),
        group(EntryGroup::Investment),
        group(EntryGroup::Contribution),
        group(EntryGroup::Withdrawal),
        part(&statement.result()),
        part(&statement.balance()),
        part(&statement.accumulated()),
    ]
}

pub fn month(number: usize) -> Month {
    Month::new(2025, u8::try_from(number).unwrap()).unwrap()
}

fn amounts(cells: &[&str]) -> Vec<i64> {
    cells.iter().map(|cell| reais(cell)).collect()
}

fn percentage(value: impl ToString) -> String {
    format!("{}%", value.to_string().replace('.', ","))
}

fn kind_of(name: &str) -> BookKind {
    let mut kinds = KINDS.iter();
    kinds.find(|(_, label)| name.ends_with(label)).unwrap().0
}

impl Year {
    pub async fn matches_every_table(&self) {
        self.matches_the_months(true).await;
        self.matches_the_categories().await;
        self.matches_the_cards().await;
        self.matches_the_budgets().await;
        self.matches_the_reserve().await;
        self.matches_the_loans_and_debts().await;
        self.matches_the_net_worth().await;
        self.matches_the_charges().await;
        self.matches_the_reconciliation().await;
    }

    pub async fn matches_the_months(&self, with_settled: bool) {
        let section = "Rules 1 to 6: every entry that is not cancelled";
        for (position, (kind, label)) in KINDS.into_iter().enumerate() {
            let table = expected_table(section, position);
            let counted: Lines = table.iter().map(|row| amounts(&row[1..])).collect();
            assert_eq!(counted.len(), 13);
            let mut settled = counted.clone();
            for row in expected_table("The settled part", 0) {
                if row[0] == label {
                    let month: usize = row[1].parse().unwrap_or(13);
                    settled[month - 1] = amounts(&row[2..]);
                }
            }
            let book_id = self.book(kind);
            let flow = self.desk.cash_flow(book_id, 2025).await;
            let shown = |part: fn(&Totals) -> i64| -> Lines {
                let months = flow.months.iter().map(|(_, statement)| statement);
                months
                    .chain([&flow.year])
                    .map(|statement| line(statement, part))
                    .collect()
            };
            assert_eq!(shown(|totals| totals.counted), counted, "{label}");
            if with_settled {
                assert_eq!(shown(|totals| totals.settled), settled, "{label}");
            }
            for (index, expected) in counted[..12].iter().enumerate() {
                let summary = self.desk.summary(book_id, month(index + 1)).await;
                let counted_part = |totals: &Totals| totals.counted;
                assert_eq!(&line(&summary.month, counted_part), expected, "{label}");
                assert_eq!(line(&summary.year, counted_part), counted[12], "{label}");
            }
            let opening = self.desk.cash_flow(book_id, 2026).await.opening;
            assert_eq!(opening.source, OpeningSource::Carried);
            assert_eq!(opening.amount.counted, counted[11][7], "{label}");
            if with_settled {
                assert_eq!(opening.amount.settled, settled[11][7], "{label}");
            }
        }
    }

    async fn matches_the_categories(&self) {
        let table = expected_table("By category, year, not cancelled", 0);
        for (kind, label) in KINDS {
            let expected: BTreeMap<(String, String), i64> = table
                .iter()
                .filter(|row| row[0] == label)
                .map(|row| ((row[1].into(), row[2].into()), reais(row[3])))
                .collect();
            let summary = self.desk.summary(self.book(kind), month(12)).await;
            let shown: BTreeMap<(String, String), i64> = summary
                .year
                .categories()
                .iter()
                .filter(|category| category.totals.counted != 0)
                .map(|category| {
                    let group = match category.group {
                        EntryGroup::Income => "Receita",
                        EntryGroup::Expense => "Gasto",
                        EntryGroup::Investment => "Investimento",
                        EntryGroup::Redemption => "Resgate",
                        EntryGroup::Contribution => "Aporte",
                        EntryGroup::Withdrawal => "Retirada",
                    };
                    let key = (group.into(), category.name.clone());
                    (key, category.totals.counted)
                })
                .collect();
            assert_eq!(shown, expected, "{label}");
        }
    }

    async fn matches_the_cards(&self) {
        let invoices = expected_table("Rule 7: cards", 1);
        assert_eq!(invoices.len(), 5);
        for row in invoices {
            let book_id = self.book(kind_of(row[0]));
            let usage = self.desk.card(book_id).await;
            let shown_first = usage.invoice.period.closing_on;
            let shown = self
                .desk
                .invoice(book_id, usage.card.id(), shown_first)
                .await;
            let mut closing_on = shown.next.closing_on;
            let invoice = loop {
                let found = self
                    .desk
                    .invoice(book_id, usage.card.id(), closing_on)
                    .await;
                let due = found.summary.period.month();
                if format!("{:02}/{}", due.number(), due.year()) == row[1] {
                    break found.summary;
                }
                closing_on = found.previous.closing_on;
                assert!(closing_on.year() > 2024, "{row:?}");
            };
            let totals = invoice.totals;
            assert_eq!(totals.pending + totals.settled, reais(row[3]), "{row:?}");
            let status = match invoice.status {
                Some(InvoiceStatus::Paid) => "Paga",
                Some(InvoiceStatus::Late) => "Atrasada",
                Some(InvoiceStatus::Open) => "Aberta",
                Some(InvoiceStatus::Closed) => "Fechada",
                None => "",
            };
            assert_eq!(status, row[4], "{row:?}");
        }
        for (book_id, used, available) in [
            (self.business, "2.887,15", "7.112,85"),
            (self.personal, "910,19", "2.089,81"),
        ] {
            let usage = self.desk.card(book_id).await;
            assert_eq!(
                (usage.used, usage.available),
                (reais(used), reais(available))
            );
        }
    }

    async fn matches_the_budgets(&self) {
        for row in expected_table("Rule 8: budgets", 0) {
            let [name, period, spent, share, state] = row[..] else {
                panic!("{row:?}");
            };
            let book_id = match name {
                "Essencial" => self.personal,
                _ => self.business,
            };
            let number = period.split_once('/').unwrap().0.parse().unwrap();
            let shown = self.desk.budget_month(book_id, month(number)).await;
            let mut budgets = shown.budgets.iter();
            let budget = budgets.find(|used| used.spending.name == name).unwrap();
            assert_eq!(budget.spending.totals.counted, reais(spent), "{row:?}");
            assert_eq!(percentage(budget.percentage()), share, "{row:?}");
            let (state, excess) = state.split_once(", by ").unwrap_or((state, "0,00"));
            let status = match budget.status() {
                BudgetStatus::WithinLimit => "Dentro da meta",
                BudgetStatus::Attention => "Atenção",
                BudgetStatus::Exceeded => "Estourou",
            };
            assert_eq!(status, state, "{row:?}");
            assert_eq!((-budget.remaining()).max(0), reais(excess), "{row:?}");
        }
    }

    async fn matches_the_reserve(&self) {
        for row in expected_table("Rule 9: reserve, 6 months", 0) {
            let reserve = self.desk.reserve(self.book(kind_of(row[0]))).await;
            let target = reserve.target.unwrap();
            assert_eq!((reserve.months, target.complete_months), (6, 12));
            let shown = [target.average_expense, target.amount, reserve.saved];
            assert_eq!(shown, [row[2], row[3], row[4]].map(reais), "{row:?}");
            assert_eq!(percentage(target.percentage), row[5], "{row:?}");
        }
    }

    async fn matches_the_loans_and_debts(&self) {
        let request = ListLoansRequest {
            book_id: self.personal,
        };
        let use_case = ListLoansUseCase::new(self.desk.loans());
        let listed = use_case.handle(&self.desk.actor, request).await.unwrap();
        let loans = expected_table("Rule 10: loans, PF", 0);
        assert_eq!(listed.data.len(), loans.len());
        for row in &loans {
            let mut found = listed.data.iter();
            let found = found.find(|item| item.loan.data().name == row[0]).unwrap();
            assert_eq!(found.outstanding, reais(row[4]), "{row:?}");
        }
        let total: i64 = loans.iter().map(|row| reais(row[4])).sum();
        assert_eq!(listed.total, total);

        for row in expected_table("Rule 11: card debts, PF", 1) {
            let extra = reais(row[0]);
            let simulation = self.desk.payoff(self.personal, extra).await;
            let plan = &simulation.with_extra;
            let ends: Vec<Payoff> = plan.debts().iter().map(|(_, end)| end.unwrap()).collect();
            let months: Vec<String> = ["C", "A", "B"]
                .iter()
                .zip(&ends)
                .map(|(name, end)| format!("{name} {}", end.months))
                .collect();
            assert_eq!(months.join(", "), row[2], "{row:?}");
            let interest: Vec<i64> = ends.iter().map(|end| end.interest).collect();
            assert_eq!(interest, amounts(&row[3..6]), "{row:?}");
            let total = plan.total().unwrap();
            assert_eq!(format!("{} months", total.months), row[1]);
            assert_eq!(total.interest, reais(row[6]), "{row:?}");
            let (interest, months) = row[7].split_once(" and ").unwrap_or((row[7], "0 months"));
            let saving = simulation.saving.unwrap();
            assert_eq!(saving.interest, reais(interest), "{row:?}");
            assert_eq!(format!("{} months", saving.months), months, "{row:?}");
        }
    }

    async fn matches_the_net_worth(&self) {
        let table = expected_table("Rule 12: net worth on 2026-01-15", 0);
        assert_eq!(table.len(), 2);
        for (row, (kind, label)) in table.iter().zip(KINDS) {
            assert!(row[0].contains(label), "{row:?}");
            let worth = self.desk.net_worth(self.book(kind)).await;
            let shown = [
                worth.assets,
                worth.investments,
                worth.loans,
                worth.card_debts,
                worth.total(),
            ];
            let assets = row[1].split(" (").next().unwrap();
            let expected = [assets, row[2], row[3], row[4], row[5]].map(reais);
            assert_eq!(shown, expected, "{label}");
        }
    }

    async fn matches_the_charges(&self) {
        let request = ListChargesRequest {
            book_id: self.business,
            today: TODAY,
        };
        let use_case = ListChargesUseCase::new(self.desk.context.charge_desk());
        let listed = use_case.handle(&self.desk.actor, request).await.unwrap();
        let table = expected_table("Recurring charges on 2026-01-15", 0);
        assert_eq!((table.len(), listed.data.len()), (6, 6));
        for row in &table {
            let name = row[0].split(" (").next().unwrap();
            let mut found = listed.data.iter();
            let found = found
                .find(|details| details.charge.data().name == name)
                .unwrap();
            let date = |cell: &str| (cell != "none").then(|| day(cell));
            let amount = |cell: &str| cell.replace(" at the end", "");
            assert_eq!(found.next_due_date, date(row[6]), "{name}");
            assert_eq!(found.next_notice_date, date(row[7]), "{name}");
            assert_eq!(found.late_count.to_string(), amount(row[8]), "{name}");
            assert_eq!(found.late_total, reais(&amount(row[9])), "{name}");
            let status = match found.status {
                ChargeStatus::UpToDate => "Em dia",
                ChargeStatus::Due => "Avisar",
                ChargeStatus::Late => "Atrasado",
                ChargeStatus::Ended => "Encerrada",
            };
            assert_eq!(status, row[10].split(" (").next().unwrap(), "{name}");
        }
        assert_eq!(listed.late.amount, reais("3.000,00"));
        assert_eq!(listed.late_deactivated.amount, reais("269,70"));
    }

    async fn matches_the_reconciliation(&self) {
        let (business, personal): (Uuid, Uuid) = (self.business, self.personal);
        let alone = self.desk.reconciliation(business, personal, false).await;
        for row in expected_table("Reconciliation, 2025", 0) {
            let group = match row[0] {
                "Retiradas" => EntryGroup::Withdrawal,
                _ => EntryGroup::Contribution,
            };
            let paired = paired_cents(&alone.totals, group, true);
            let unpaired = paired_cents(&alone.totals, group, false);
            let shown = [paired + unpaired, paired, unpaired];
            assert_eq!(shown, [row[1], row[2], row[3]].map(reais), "{row:?}");
        }
        let shown: Vec<(&str, Vec<&str>)> = alone
            .data
            .iter()
            .map(|item| {
                let suggestions = item.suggestions.iter();
                let names = suggestions.map(|details| details.entry.data().description.as_str());
                (
                    item.entry.entry.data().description.as_str(),
                    names.collect(),
                )
            })
            .collect();
        let expected = [
            ("Combustível de visitas", vec![]),
            ("Retirada importada", vec!["Entrada importada"]),
        ];
        assert_eq!(shown, expected);
    }
}
