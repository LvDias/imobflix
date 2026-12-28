# Phase 3 — Finance

**Status: ready for the Maestro to accept.** Luan asked not to be waited for: every open point follows the PO's recommendation. The assumptions (F1–F28) are in `docs/delivery/decisions.md`, "Phase 3 spec", for Luan to revisit. Track: Full (money, isolation, migrations).

Goal: the broker keeps the company's and the personal finances in separate books, sees the month, the year and what is owed, is warned about bills, and brings in the bank statement. A closed deal becomes a commission to receive. Every number can be checked by hand.

Sources: `docs/delivery/decisions.md`, which wins over the brief; brief sections 4, 7, 11 (Início), 12 and 13; screens in `docs/product/screens/phase-3-*.md`; expected figures in `docs/product/phase-3-year/`; binding patterns in `phase-1-handoffs.md` (audit masking, clock, outbox, isolation, F2 rules for every screen).

## User stories

1. As an owner, I keep a company book and a personal book, and decide who in my team sees each one.
2. As a broker, I record income and expenses in seconds on the phone.
3. As a broker, I record a withdrawal once and see it in both books.
4. As a broker, I record a company expense I paid with my own money, in a single action.
5. As a broker, I see the result and the balance of the month and of the year, and the cash flow of the 12 months.
6. As a broker, I follow my cards, know how much limit is used and pay an invoice without counting the expense twice.
7. As a broker, I am warned about recurring bills until I pay them.
8. As a broker, I set monthly budgets and a reserve goal.
9. As a broker, I see what I owe, in which order to pay card debts and how much an extra payment saves.
10. As a broker, I see my net worth.
11. As a broker, I import the bank statement, check it before saving and do not repeat entries.
12. As a broker, when a deal closes I review the commission, split it if needed and follow what is still to come.
13. As a broker, I find movements between the books that have no counterpart, and pair them.

## Scope

### `finance` module (schema `finance`)

`Book`, `Account`, `Card`, `Category`, `Subcategory`, `Entry`, `Transfer`, `RecurringCharge`, `Budget`, `ReserveGoal`, `CardDebt`, `Loan` and `Asset`, as in the brief, plus what the brief's own rules need: book access, opening balance of the year, statement import and commission to review.

Ports, implemented in `app`: members with finance access (id, name), deal description (see the event contract) and the notice e-mail. No dependency on `auth` or `customers`.

### Frontend

| Route | Screen |
|---|---|
| `/financeiro` | summary of the month and of the year |
| `/financeiro/lancamentos` | entries, quick entry, transfer, expense paid with personal money |
| `/financeiro/fluxo-de-caixa` | cash flow, 12 months |
| `/financeiro/cartoes` | cards and invoices |
| `/financeiro/avisos` | recurring charges |
| `/financeiro/metas` | budgets and reserve |
| `/financeiro/dividas` | card debts and loans |
| `/financeiro/patrimonio` | assets and net worth |
| `/financeiro/conciliacao` | company × personal |
| `/financeiro/importar` | statement import |
| `/financeiro/comissoes` | commissions to review |
| `/financeiro/ajustes` | books, access, accounts, cards, categories, opening balance |
| `/` | block "Cobranças a vencer" |

The book and the period live in the URL (`?livro=`, `?ano=`, `?mes=`).

## Words used below

- **Counted**: an entry Efetivado or Aguardando. Cancelado is never counted (rule 2).
- **Month of an entry**: the month of its date. A card purchase counts in the month of the purchase, not of the invoice.
- **Today**: the business date in `America/Sao_Paulo`. Every calculation receives it as a parameter, so tests can fix it.
- **Late**: a due date before today. Due today is not late.
- A **day that the month does not have** (29 to 31) becomes the last day of that month, always computed from the original day.
- **Rounding**: only the final value of a calculation is rounded, half up, to the cent; the interest of each month in a debt plan is one such value. Percentages shown are cut, not rounded, to one decimal place, and states compare the exact amounts.

## Acceptance criteria

### Access and isolation

1. Without `finance:access` every `/api/finance/*` route returns 403, the menu item is hidden and the screens cannot be opened by address.
2. The new permission `finance:manage` belongs only to the owner. It creates, renames and removes books, and says who sees each one. A test covers every role.
3. A member with `finance:access` sees only the books the owner opened to them. A new book starts with the owner alone, company or personal. Access to a book means reading and writing in it. The owner sees every book.
4. A book without access behaves as nonexistent: 404 by id in every route that takes a book or anything inside it (entries, cards, charges, imports), and absent from lists, totals, suggestions and notices.
5. A person removed from the workspace and invited again starts with no book. Someone who loses `finance:access` is blocked on the next request.
6. Postgres tests prove that workspace A cannot list, read, change or remove anything of workspace B, nor refer to its categories, accounts, cards or members in its own records.
7. A record refers only to things of its own book: a category, account, card or subcategory of another book, even one the person can open, returns 422 on the field.
8. Every change writes an audit record with `created`, `updated`, `deleted` or `revealed`. Audit records of `finance` are listed and opened only by who has `finance:manage`; for an admin without it they are absent from the list and its total, and 404 by id. This is needed because `audit:read` alone would show personal finances.
9. No log, `last_error` or error message contains an amount, description, note, file content or name of a person.

### Books, accounts and categories

10. A book has a name and a kind, PJ or PF, which does not change later. A workspace may have several of each. Creating one offers the starting categories of the brief for that kind, all selected, and the person may leave some out. Both kinds also get three categories of Resgate, one per risk: "Resgate de alto risco", "Resgate de médio risco" and "Resgate de baixo risco" (F27). PJ also gets the subcategory Pró-labore under Pessoas.
11. A category has a name and one of six groups: Receita, Gasto, Investimento, Resgate, Aporte, Retirada. In Investimento and Resgate it also has a risk: Alto, Médio or Baixo, which survives a rename. Group and risk cannot change once the category has entries (409), because past results would change.
12. A subcategory belongs to one category or to all of the book. Names are unique among the active ones, ignoring case.
13. An account has a name and, optionally, the bank and the last 4 digits. A card has a name, limit, closing day, due day and, optionally, the last 4 digits. Full card or account numbers are never asked for; a field with more than 4 digits returns 422.
14. Removing a category, subcategory, account or card takes it out of the choices and keeps it, with its name, in the entries that use it. A card with entries Aguardando cannot be removed (409). A book can be removed only while it has no entry, charge, debt, loan or asset (409).
15. Each book has an opening balance per year, positive or negative. When none is typed, it is the accumulated balance of the previous December; with nothing before, zero. The screen says which of the two is in use.

### Entries

16. An entry has date, description, category, optional subcategory, form of payment, account or card, amount, status, frequency (Única, Mensal, Anual), note and an optional `external_reference`. Group, month and year are derived and never accepted from the client. Frequency is only information: it creates nothing.
17. The amount is in cents, from 1 to 99.999.999.999. Zero, negative or fractional values return 422 on `amount`. The group gives the direction (rule 1).
18. Forms of payment: Pix, Boleto, Transferência, Cartão de crédito, Cartão de débito, Dinheiro, Outro. Cartão de crédito requires a card and accepts only Gasto; the others refuse a card.
19. Statuses are Efetivado, Aguardando and Cancelado. The form suggests Aguardando for a credit card or a future date, and Efetivado otherwise. Marking as Efetivado lets the person correct the date in the same step. A card entry becomes Efetivado only through its invoice (criterion 39).
20. "Parcelar em N vezes", from 2 to 120, creates N entries at once, with "(1/N)" in the description, one month apart. The parts are equal and the leftover cents go to the first: 1.000,00 in 3 gives 333,34, 333,33 and 333,33. From 31/10 the dates are 31/10, 30/11 and 31/12. An amount that gives less than 1 cent per part returns 422. The first part takes the chosen status and the others start as Aguardando; on a card, all do.
21. The list shows one book and filters by period, group, category, subcategory, status, form, account, card and text. It is paginated, newest first, and shows the counted total of each group for the whole filter, not for the page. The filters also accept several groups, "counted" as a status, a whole year and the entries of one commission, which the links of the summary and of the commissions need.
22. Quick entry on the phone asks for amount, description and category, with today and the last account used already filled; the other fields stay one tap away. At 360 px an entry is saved without scrolling sideways, using only the numeric keyboard for the amount.
23. Editing with an old version returns 409 and overwrites nothing. A repeated request to create (double tap, lost answer) creates one entry: the client sends an id for the action.
24. Removing an entry is a soft delete and asks for confirmation. For a part of a split entry, the person chooses only this one or this and the next ones; the second removes only parts still Aguardando and outside a transfer or a paid invoice. Entries created by another action (transfer, charge payment, loan installment) are changed or undone there; the direct change of date, amount or status returns 409 and the screen links to the origin. The same holds for an entry in a paid invoice, until the payment is undone. Category, subcategory and note may still change, within the same group.

### Results

25. Result = Receitas − Gastos (rule 3). Contributions, withdrawals, investments and redemptions stay out.
26. Balance of the month = Receitas − Gastos − Investimentos + Resgates + Aportes − Retiradas. The accumulated starts from the opening balance of the year (rule 4).
27. Pró-labore is a Gasto in Pessoas and lowers the result (rule 5).
28. The summary shows, for the month and for the year, each group, result, balance and accumulated, both counted and only the settled part, plus expenses by category. Every number leads to the list of entries that forms it, and the totals match.
29. The cash flow shows January to December of a year with the same lines and the accumulated. It is made only of entries: charges not yet paid and commissions to review are not there, and the screen says so.
30. Each chart has the same data in a table and does not depend on color alone.

### Transfers and personal money

31. A transfer between two books is one action and creates both sides, in one transaction, with the same date, amount and status. The person needs access to both books. The books must differ; moving money between accounts of the same book is not an entry.
32. The side that sends takes a category of Retirada or Gasto; the side that receives, of Aporte or Receita. Suggestions: PJ → PF, Retiradas dos sócios and Outras receitas; PF → PJ, Empresa and Aportes dos sócios. Pró-labore is a transfer from Pessoas to Trabalho. If a suggested category does not exist, the person chooses.
33. Changing date, amount or status changes both sides; removing removes both. If one side fails, nothing is saved.
34. Someone with access to only one of the books sees that side as "Transferência com outro livro", without name, category or link of the other, and cannot change it (403).
35. "Gasto pago com dinheiro pessoal" creates, in one action, a Gasto and an Aporte dos sócios in the company book, with the same date, amount and status. The balance of the month does not change and the result drops (rule 6). Optionally the person says which personal book the money left: then the contribution is a transfer and the personal book gets the expense in Empresa. They are changed and removed together.

### Cards

36. A purchase up to the closing day, inclusive, enters the invoice that closes on that day; after it, the next one. The invoice is named after the month it is due, on the first due day after the closing. The person can move an entry to the invoice before or after, because banks differ. Changing the days of a card does not alter invoices already closed.
37. Used limit = sum of the entries Aguardando of the card, of every invoice, future installments included (rule 7). Available = limit − used, and may be negative, shown as "Limite ultrapassado".
38. States of an invoice: Aberta (not closed yet), Fechada (closed, with something pending), Atrasada (past due, with something pending), Paga (nothing pending and something settled). A state is computed, not stored.
39. Paying an invoice settles all its pending entries and frees the limit. No entry is created, no date changes and no result of any month changes. It records the payment date and the account. Paying twice, or two people at once, pays once. An invoice still Aberta cannot be paid (409), and if its total changed since the screen loaded, the answer is 409 with the new total.
40. Only the whole invoice is paid. For a partial payment, the screen explains: pay it here and register what was left as a card debt.
41. Undoing the payment returns exactly those entries to Aguardando. An entry added later to a paid invoice makes it pending again and can be paid alone.

### Recurring charges

42. A charge has the fields of the brief: name, form of payment (with a card, if credit card), notice day, due day, reference amount, active, notify, frequency (monthly or yearly), month if yearly, person in charge, category of Gasto, subcategory and paid until. Without "pago até", the first cycle is the next due date from today on.
43. Next due date = the first after "pago até". Next notice = the notice day before or on that date; a notice day greater than the due day falls in the month before.
44. State: Atrasado when the next due date is before today; Avisar from the notice date to the due date, inclusive; Em dia otherwise. Late installments = due dates after "pago até" and before today; late total = that number × reference amount.
45. A deactivated charge keeps adding late installments, appears in a separate total marked as deactivated and gives no notice. With "avisar" off, an active charge gives no notice and stays in the normal total.
46. Ending a charge stops the sum on that day. It leaves both totals and the notices, and stays under Encerradas with the late amount it had. The confirmation shows that amount. It cannot be reopened.
47. Registering a payment asks for date and amount, starting with today and the reference amount. In one transaction it creates a Gasto (Efetivado, or Aguardando on the card when the form is credit card) and moves to the next cycle. With several late, it pays the oldest. The request names the cycle being paid: the same cycle twice returns 409 and creates nothing.
48. "Desfazer último pagamento" removes the entry and goes back one cycle. If the entry is in a paid invoice, it returns 409 and asks to undo the invoice first.
49. While a charge is in Avisar or Atrasado, active and with notices on, the person in charge gets an e-mail every day, from 8:00 in São Paulo: one e-mail per person with all their charges, showing name, due date and state, and no amounts. The same list is on `/financeiro/avisos`, on the Início block and in a count beside the menu item, which adds all the books the person sees.
50. The person in charge must have access to the book. If they lose it, the notices go to the owner and the charge shows "Sem responsável".
51. The daily e-mail goes out once per person per day, even with a restart, two processes or a retry. A failed send is retried on the same day and does not stop the others. A book the person can no longer see never enters it.

A charge that enters the book by itself, off by `AUTO_CHARGES_ENABLED`: `auto-charges.md`.

### Budgets and reserve

52. A budget is an amount per month for a category of Gasto. It holds from its starting month until changed; a change does not alter previous months. Ending it stops it from the chosen month on.
53. Used = counted expenses of the category in the month ÷ budget. Below 80%: "Dentro da meta". From 80% to 100%, inclusive: "Atenção". Above 100%: "Estourou", with the excess (rule 8).
54. Current reserve = entries of Investimento with risk Baixo minus entries of Resgate with risk Baixo, settled and dated up to today (rule 9, criterion 95). The goal starts at 6 months and accepts 1 to 60.
55. Reserve goal in reais = months × average monthly expense. The average is the counted expenses of the last 12 complete months ÷ 12 or, in a newer book, ÷ the complete months from its first counted Gasto on. With no complete month, the screen says that it still cannot be calculated.

### Debts, assets and net worth

56. A loan has name, installment amount, total and paid installments, day of the next installment, optional monthly rate and an optional `external_reference`. Outstanding = present value of the remaining installments at the monthly rate, the next one being one month away: Σ installment ÷ (1 + rate)^k, for k from 1 to the number remaining. Without a rate, or with 0%, simple sum (rule 10).
57. "Registrar parcela paga" creates the Gasto in the chosen category, suggested Amortização when it exists, and adds one paid installment, in one transaction. Date and amount start with today and the installment, and can be changed; the loan itself does not change. It can be undone, last one first. Repeating the same installment returns 409.
58. A card debt has name, balance, monthly rate, monthly payment and optional card. It is separate from the invoice. The person updates the balance; the system does not change it alone. The screen explains that, when paying it, only the interest is recorded as a Gasto, because the purchases already counted.
59. Payoff order: highest rate first; on a tie, lowest balance; then the oldest record (rule 11).
60. The plan is calculated month by month: interest on the balance, rounded to the cent, is added; each debt gets its payment, limited to the balance; what is left (the extra and the payments of debts already settled) goes to the first debt of the order, then to the next. The answer has the term, when each debt ends, the interest of each and the total.
61. The saving is the difference in interest and months between the plan with the extra and the same plan without it. With extra zero the saving is zero.
62. A plan not finished in 600 months, or whose balance grows beyond the largest amount accepted, answers "Não quita com o pagamento atual", without an error. The simulation saves nothing.
63. An asset has name, kind (Imóvel, Veículo, Equipamento, Outro), current value, date of the valuation and optional `external_reference`.
64. Net worth of a book = assets + accumulated investments − outstanding loans − card debts (rule 12). The accumulated investments are those of criterion 95: investments minus redemptions, settled and dated up to today. The screen shows the four parts and says that open invoices are not in it. It may be negative.

### Reconciliation

65. The screen shows, for a PJ book, a PF book and a year, the total of withdrawals and contributions of the company, what is paired and what has no pair. It requires access to both books.
66. For an entry without a pair, it suggests entries of the PF with the same amount, opposite direction, no pair, of a group that criterion 32 accepts on that side, not cancelled and up to 5 days apart, nearest first. The person decides; nothing is paired automatically.
67. Pairing turns the two entries into one transfer without changing any total. Different amounts return 422, and so does an entry of a group that criterion 32 does not accept on its side, such as Resgate or Investimento. Dates may differ; if they do, both are kept until someone edits the transfer. A test with two people pairing the same entry at once pairs it once.
68. From an entry without a pair, the person can create the missing side, already filled. Undoing a pair separates the two entries and removes neither.

### Statement import

69. The person chooses an account and sends an OFX (versions 1 and 2) or CSV file of up to 5 MB and 5.000 lines. The format is recognized by content. Another type, a larger file or an unreadable one returns 422 on `file`. A file with external entities or nested expansion is refused without reading anything outside it.
70. For CSV the person says which columns hold date, description and amount (or credit and debit apart). It accepts UTF-8 and Windows-1252, `;`, `,` or tab, `1.234,56` and `1234.56`, `DD/MM/AAAA` and `AAAA-MM-DD`. A value that can be read in two ways, such as `1.234`, is flagged as an error and not guessed.
71. The preview writes no entry. Each line shows date, description, amount, direction and a state: Nova, Já importada, Parece repetida or Com erro (with the reason). One bad line does not stop the others.
72. Já importada: same account, bank identifier, date and amount as an entry imported before; it cannot be selected. The identifier alone is not enough, because some banks repeat it. It stays so when that entry is cancelled, whatever it was before, except by undoing the whole import (`undo-import.md`). While that entry waits again (Aguardando) with the same amount, in this account or in none, the line is Parece repetida, pointing to it whatever its date, and may settle it.
73. Parece repetida: without that match, an entry of the book, imported or typed, with the same amount and direction, of the same account or without one, up to 3 days apart; or, for money that came in, an installment of a commission still Aguardando, up to 60 days apart, or a fee confirmed in Taxas de aluguel, up to 10 days apart, 60 for the brokerage; or, for money that went out, the payment of a Conta a pagar or of an installment, up to 10 days apart, or of a card invoice by this account, up to 3 days apart; or a movement between this account and another one of the book, in either direction, up to 3 days apart. A purchase on a card never is. It starts unselected and shows the similar entry. When that one is still Aguardando, the person may say that the line is it, except for a transfer, a purchase on a card, a Conta a pagar or a loan, which have their own records. When a line of money that came in is a commission with another amount, the system suggests nothing: the person may choose the installment among the ones Aguardando, and sees the expected amount, the amount that came and the difference. Each existing entry explains only one line: two equal purchases in the file with one in the book give one repeated and one new.
74. The person selects the lines and gives each a category, one by one or many at once. A credit accepts Receita, Resgate or Aporte; a debit, Gasto, Investimento or Retirada. A selected line without a category stops the confirmation and is pointed out. A line that settles an entry takes no category: the entry keeps its own.
75. The screen warns that card invoice payments and movements between accounts of the same book should stay out, since they would count twice. It also warns that a line joining a redemption and its yield stays out, and that the two entries are made by hand (F28). The system does not recognize such a line: the person unticks it. Sent again, it may show as Nova.
76. Confirming creates the selected entries as Efetivado, all or none. A line said to be an entry still Aguardando creates nothing: that entry becomes Efetivado with the date of the line and the account of the statement, and, when it is an installment of a commission that the person chose with another amount, with the amount of the line; the other installments do not change. If it goes back to Aguardando, the same line or another one may settle it (texts in `screens/phase-3-import.md`). A repeated confirmation creates nothing more, and importing the same OFX again shows every line as Já importada. Repeated or changed lines are checked again at that moment.
77. The preview belongs to who created it, lasts 24 hours and is then deleted. The file itself is never stored.

### Commission of a closed deal

78. `finance` consumes `deal.closed` and `deal.reopened` as in the event contract below. A test publishes hand-built events through the outbox and the dispatcher, without the `customers` crate.
79. `deal.closed` with a fee creates one commission A revisar, with the amount, the closing date and the deal. It enters no total, cash flow or notice. The same `closing_id` delivered twice creates one. A fee of zero creates none. The share of another broker in it is in `partner-share.md`.
80. Commissions are seen by who can open at least one company book; once confirmed, only by who can open the book it went to. The buyer's name appears only to who has `customer:read`. If the deal cannot be read, the screen shows "Negócio fechado em DD/MM/AAAA" and everything else works.
81. Confirming asks for company book, category of Receita (suggested Vendas diretas), amount, number of installments and date of the first, and creates the entries as Aguardando with the split of criterion 20. Each part's date and amount can be changed before confirming; if the sum differs from the commission, the screen shows the difference and asks for confirmation. If the chosen book already has an income with the amount of an installment, up to 60 days from it, that is of no commission nor transfer, the screen shows it and asks whether it is the same money. Confirming twice creates the entries once.
82. A commission can be discarded, with confirmation, and restored to A revisar.
83. Without a company book the commission waits, and the screen offers to create one to the owner and asks the others to talk to the owner.
84. `deal.reopened`: a commission A revisar or discarded is closed as "Negócio reaberto". A confirmed one with nothing settled has its entries cancelled. With something settled, nothing changes and a pending matter appears with the amount already received; the person decides what to do and marks it as resolved. The same happens when nothing was received but an installment is linked to a transfer with another book: no entry is changed, not even the other installments, and the pending matter says that a transfer is the reason, without naming the other book. There is no automatic reversal.
85. Reopening before closing, for the same `closing_id`, leaves no commission. Closing again with a new `closing_id` creates a new one, also while the previous has a pending matter.

### Início

86. The block "Cobranças a vencer" shows up to 5 charges in Avisar or Atrasado, the oldest first, with a link to the charges of each book. It is absent for who has no `finance:access`, and loads and fails on its own. If Início of Phase 2 is not merged, the block is the only content of the page.

### Future import (Phase 5)

87. Entries, categories, cards, charges, budgets, card debts, loans and assets accept an optional `external_reference`, up to 100 characters, not unique, never used as a key and shown only in the details. An entry also says its origin (manual, statement, transfer, charge, loan, commission, share of a partner). Nothing else is built for the import.
88. The totals per month and group come from one read endpoint, the same used by the cash flow, so that the import can be compared with the spreadsheet.

### Quality

89. Money is `i64` in cents from the database to the API; rates use `rust_decimal`. A test fails if `f32` or `f64` appears in the crate. The API sends rates as decimal strings.
90. Every screen has loading, empty and error states, works at 360 px and by keyboard, and has no axe violations at 360 px and 1280 px, in both themes. The direction of an amount is said by sign and text, not only by color.
91. With 20.000 invented entries in a book, summary, cash flow and list answer in under 500 ms at p95, measured on Compose with the production build.
92. **The fictional year.** A test loads `docs/product/phase-3-year/entries.csv` into Postgres, creates the cards, charges, budgets, debts, loans and assets listed in its README, and compares every table of that file, to the cent, through the use cases with today fixed on 2026-01-15. A second one repeats rules 5, 6 and 7 by calling the actions themselves (transfer, personal money, paying the invoice) instead of loading the result.
93. A Playwright flow on the real API covers: create both books, quick entry, transfer, card purchase, paying the invoice, a charge paid, a statement imported twice and a commission confirmed in 3 installments.
94. `make check` passes and `security-qa` has no blocking finding.

### Redemption of an investment (Luan, 2026-12-22)

95. The group Resgate records money that comes back from an investment. It adds to the balance of the month, stays outside Resultado, and lowers the accumulated investments of its risk. It carries only the amount that had been invested; the yield is a separate entry of Receita, and the form says so (F28). The accumulated of a risk = its investments − its redemptions, settled and dated up to today, and is zero when negative. That floor applies to each risk before they are added, so an excess in one never lowers another; the reserve (54) and net worth (64) use these values. The quick entry, the list filters, the summary and the cash flow show it as its own group. The fictional year has no redemption, so its tables do not change.

    A test through the use cases, with today fixed on 2026-01-15, uses a PF book with an opening balance of zero in 2025, no other record, and these entries:

    | Date | Group | Risk | Amount | Status |
    |---|---|---|---|---|
    | 10/11/2025 | Receita | | 5.000,00 | Efetivado |
    | 12/11/2025 | Investimento | Baixo | 2.000,00 | Efetivado |
    | 13/11/2025 | Investimento | Alto | 1.000,00 | Efetivado |
    | 05/12/2025 | Resgate | Baixo | 500,00 | Efetivado |
    | 05/12/2025 | Receita (yield) | | 50,00 | Efetivado |
    | 10/12/2025 | Resgate | Alto | 1.200,00 | Efetivado |
    | 20/12/2025 | Resgate | Baixo | 300,00 | Aguardando |

    | Expected | Receitas | Investimentos | Resgates | Resultado | Saldo do mês | Acumulado |
    |---|---|---|---|---|---|---|
    | 11/2025 | 5.000,00 | 3.000,00 | 0,00 | 5.000,00 | 2.000,00 | 2.000,00 |
    | 12/2025, counted | 50,00 | 0,00 | 2.000,00 | 50,00 | 2.050,00 | 4.050,00 |
    | 12/2025, settled | 50,00 | 0,00 | 1.700,00 | 50,00 | 1.750,00 | 3.750,00 |

    Accumulated investments: Baixo 1.500,00 and Alto 0,00. Current reserve 1.500,00 and net worth 1.500,00 (not 1.300,00, which is what a floor on the total alone would give).

## Event contract: customers → finance

Agreed with the Phase 2 PO. The same text is in `phase-2.md`; neither side changes it alone. Names are constants in `shared_kernel::outbox`. The envelope carries `id`, `workspace_id` (always from the `Actor`) and `occurred_at`.

**`deal.closed`**

```json
{
  "deal_id": "uuid",
  "closing_id": "uuid",
  "closed_on": "2026-12-22",
  "sale_value_cents": 35000000,
  "fee_cents": 910000,
  "fee_percentage": "2.6000",
  "parties": [{ "contact_id": "uuid", "role": "buyer" }]
}
```

**`deal.reopened`**

```json
{ "deal_id": "uuid", "closing_id": "uuid" }
```

- `closing_id` is new at each closing and is the idempotency key. `deal_id` alone never is: a deal can close, reopen and close again.
- `closed_on` is a business date in `America/Sao_Paulo`. `sale_value_cents` > 0; `fee_cents` ≥ 0 and is the agreed amount, which wins over the percentage; `fee_percentage` is a decimal string in percentage points, with 4 places. `role` is `buyer`, `co_buyer` or `seller`.
- No name, document, contact data or free text.
- Delivery may repeat or arrive out of order. If `deal.reopened` arrives before the `deal.closed` of the same `closing_id`, the consumer keeps the cancellation and creates nothing later.
- `fee_cents` = 0 creates no commission.
- Imported deals (Phase 5) do not publish `deal.closed`.
- **Without a consumer the event waits.** The dispatcher takes only the types that have a registered consumer; the others stay pending, neither failed nor discarded. When `finance` registers its consumers it receives the earlier closings too. Tests: an event with no consumer stays pending after many rounds and is delivered once a consumer exists; and every event name of the kernel is either consumed or on an explicit waiting list, so a forgotten consumer fails the build.
- To say which deal a commission belongs to, `finance` reads a port implemented in `app`: `{ deal_id, property_title, buyer_name }`. `property_title` may be null. `buyer_name` is null when the `Actor` lacks `customer:read`.

What `finance` does with each event is in criteria 78 to 85.

## Out of scope

- Balance per bank account and transfers between accounts of the same book: out of this phase, and later written in `account-balances.md`, behind a variable.
- One view adding PJ and PF, more than one currency.
- Importing card invoices, partial payment of an invoice, refunds on a card (cancel or correct the purchase), suggested categories on import, undoing a whole import (later written in `undo-import.md`, behind a variable), splitting one statement line into two entries.
- Entries created by themselves from a frequency, and unpaid charges in the cash flow.
- Read-only access to a book, or access given by someone other than the owner.
- Bank connection, invoices (nota fiscal), taxes. Exporting was left out too, and came later only as the spreadsheet of Lançamentos and of Fluxo de caixa (`screens/phase-3-entries.md`). Notices by WhatsApp or push.
- Affiliate commission to pay (Phase 4.1). MCP tools, batch registration and its undo (Phase 5).

## Tasks

One git worktree and one branch per task (`phase-3/<task>`), at most one day each. "Area" means the folders of that subject inside each layer of `backend/crates/finance` (`usecases/<area>`, entities, repositories, `infra/database`, `infra/http/<area>`), plus its own migration. The names start with 3 so as not to be confused with the tasks of Phases 1 and 2.

### Backend

| Task | Owns | Touches | Delivers (criteria) | Depends on |
|---|---|---|---|---|
| **K2** Kernel (Phase 2) | see `phase-2.md` | also `crates/audit` list and get | besides its own Phase 2 items, delivers what this phase needs from the kernel: `finance:manage` and audit of finance visible only to who holds it (2, 8), event names and the dispatcher that waits for a consumer. There is no separate kernel task in this phase (Maestro, 2026-12-22) | none |
| **3B** Finance base | `finance` | all of `crates/finance`, `backend/Cargo.toml`, `backend/Dockerfile`, wiring in `app` | crate; tables of books, access, categories, subcategories, accounts, cards and entries; their entities; money, day of the month and split rules; book access check (404); saving several entries with audit in one transaction; idempotency of actions; member port (1, 4, 6, 7, 9, 16–18, 20, 23, 87, 89); the areas add `external_reference` to their own tables | K2 |
| **3B1** Books and lists | `book`, `category`, `account`, `card` | those areas | books, access, starting categories, accounts, cards, group Resgate (3, 5, 10–14, 95). The calculations with Resgate belong to who owns them: 3B3 (66, 67), 3B5 (26), 3B7 (54), 3B8 (64), 3B9 (74) | 3B |
| **3B2** Entries | `entry` | that area | create, split, edit, settle, remove, list with totals (16–24) | 3B |
| **3B3** Transfers | `transfer`, `reconciliation` | those areas | transfer, personal money, pairing (31–35, 65–68) | 3B |
| **3B4** Invoices | `invoice` | that area | invoices, limit, pay, undo (36–41) | 3B |
| **3B5** Results | `report` | that area | opening balance, summary, cash flow (15, 25–29, 88) | 3B |
| **3B6** Charges | `recurring_charge` | that area, daily job and e-mail adapter in `app` | charges, payment, notices (42–51) | 3B |
| **3B7** Budgets | `budget`, `reserve` | those areas | budgets, reserve (52–55) | 3B |
| **3B8** Debts and assets | `loan`, `card_debt`, `asset` | those areas | loans, plan, assets, net worth (56–64) | 3B |
| **3B9** Import | `statement_import` | that area | OFX, CSV, preview, confirmation, cleanup (69–77) | 3B |
| **3B10** Commission | `commission` | that area, consumers in `app/src/dispatcher.rs`, deal port in `app` | events, review, confirmation, reopening (78–85) | 3B |

### Frontend

Everything lives in `frontend/features/finance/<area>`; an area does not import from another, except from `shared`.

| Task | Owns | Touches | Delivers (criteria) | Depends on |
|---|---|---|---|---|
| **3W0** Shared | `features/finance/shared`, `components/shared`, `components/ui` | those, `/financeiro` layout | navigation of the area, hidden menu item and count in the app shell, book and period choice, amount, date and money components, charts, menu by permission (1, 30, 90, 95). Reuses `MoneyField` and `DateField` of W0 of Phase 2 | W0 of Phase 2 |
| **3W1** Settings | `settings` | its area, `/financeiro/ajustes`, finance labels in Auditoria | (2, 3, 8, 10–15, 95) | 3W0, 3B1, 3B5 |
| **3W2** Entries | `entries` | its area, `/financeiro/lancamentos` | list, quick entry, transfer, personal money (16–24, 31–35, 95) | 3W0, 3B1, 3B2, 3B3 |
| **3W3** Results | `reports` | its area, `/financeiro`, `/financeiro/fluxo-de-caixa` | (25–30, 95) | 3W0, 3B5 |
| **3W4** Cards | `cards` | its area, `/financeiro/cartoes` | (36–41) | 3W0, 3B1, 3B4 |
| **3W5** Charges | `charges` | its area, `/financeiro/avisos`, block in `/` | (42–50, 86) | 3W0, 3B1, 3B6 |
| **3W6** Budgets | `budgets` | its area, `/financeiro/metas` | (52–55, 95) | 3W0, 3B1, 3B7 |
| **3W7** Debts and assets | `debts` | its area, `/financeiro/dividas`, `/financeiro/patrimonio` | (56–64, 95) | 3W0, 3B1, 3B8 |
| **3W8** Import | `import` | its area, `/financeiro/importar` | (69–77, 95) | 3W0, 3B1, 3B9 |
| **3W9** Commissions | `commissions` | its area, `/financeiro/comissoes` | (80–84) | 3W0, 3B1, 3B10 |
| **3W10** Reconciliation | `reconciliation` | its area, `/financeiro/conciliacao` | (65–68) | 3W0, 3B3 |

The chart library (Recharts, through shadcn) is already in the brief's stack; 3W0 installs it and writes the reason in the PR.

### Checks

| Task | Who | Delivers | Depends on |
|---|---|---|---|
| **3Q** | `backend-qa` or `frontend-qa`, in the task's own branch | its criteria checked, always including isolation by workspace and by book (4, 6, 7), audit (8), logs (9) and the tables of `phase-3-year/` of its rule | each task |
| **3S** | `security-qa`, read-only | review of every backend PR and of 3W1 and 3W8; final pass (94) | each PR; all |
| **3Y** | `backend-qa` | the whole fictional year, the redemption test and the speed test (91, 92, 95) | 3B1–3B8 |
| **3E** | `frontend-qa` · `frontend/e2e` | the flow on the real API (90, 93) | all |

### What can run at the same time

1. **3W0**, once W0 of Phase 2 is merged; it does not wait for K2.
2. **3B**, once K2 is merged.
3. **3B1 to 3B10**, once 3B is merged: ten areas that do not depend on each other. Each test creates its own books, categories and entries through the base.
4. Each **3W** as soon as the backend it uses is merged. **3Y** after 3B8.
5. **3E** and the final **3S**.

Longest chain: K2 → 3B → 3B3 → 3W2 → 3E. A delay in 3B delays everything after it. If there are fewer worktrees than tasks, start with 3B1, 3B2, 3B3 and 3B5: with them the books already work day to day.

The worktree rules of `phase-1.md` still hold: one Postgres per worktree, one `make dev` at a time, generated files are regenerated, a new migration file per task, and areas do not import each other. What two areas need belongs to 3B: 3B3, 3B4, 3B6, 3B8, 3B9 and 3B10 create or settle entries only through it.

## Open questions for Luan

None blocks a task. The work follows the recommendation; all the other assumptions are F1–F28 in `docs/delivery/decisions.md`.

1. **How is a redeemed investment recorded?** Decided by Luan on 2026-12-22: a sixth group, Resgate (criterion 95).
2. **Is a commission counted before the money arrives?** *Recommendation:* yes, once confirmed, as Aguardando, because rule 2 leaves out only what is Cancelado. The screens always show the settled part beside it.
3. **Does the company's withdrawal count as income in the personal book?** *Recommendation:* yes, as Outras receitas, which can be changed. The balance is the same; what changes is the personal result.
