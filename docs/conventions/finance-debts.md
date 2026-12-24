# Finance debts, assets and net worth (3B8)

Card debts, loans, assets and net worth of a book. Read `finance-base.md` first. For 3W7. Types are in `frontend/lib/api/schema.d.ts`.

## Routes, under `/api/finance/books/{book_id}`

| Route | What |
|---|---|
| `GET /card-debts` | `data` in payment order, `plan` without an extra, `total` of the balances |
| `POST /card-debts`, `PUT` and `DELETE /card-debts/{id}` | one debt |
| `GET /payoff-simulation?extra=` | `with_extra`, `without_extra` and `saving`; saves nothing |
| `GET /loans` | `data`, oldest first, paid-off ones included, and `total` outstanding |
| `POST /loans`, `PUT` and `DELETE /loans/{id}` | one loan |
| `GET /loans/{id}/payments` | the last 5 installments recorded, last one first |
| `POST /loans/{id}/payments` | "Registrar parcela paga": `number`, `amount`, `date`, `category` |
| `DELETE /loans/{id}/payments/{payment_id}` | "Desfazer última parcela" |
| `GET /assets` | `data`, highest value first, and `total` |
| `POST /assets`, `PUT` and `DELETE /assets/{id}` | one asset |
| `GET /net-worth` | the four parts, without a sign, and `net_worth` |

## Rules

- Money in cents. `monthly_rate` is text in percentage points, with a dot (`"12.5"`), up to 4 places.
- `POST` takes an `action_id`, made once per form: a repetition answers the first record. `PUT` takes every field and `version`; one left out is 422. `external_reference` enters only on creation. `DELETE` takes `?version=`.
- 409 `conflict`: reload. 409 `refused`: show the message.
- Lists are not paginated and stop at 500 active records per book (409 `refused`).
- **Plan.** `debts` follow the payment order. `payoff` has `months`, the `year` and `month` it ends and the `interest`; null is "Não quita com o pagamento atual." `total` is null when any debt does not end, and `saving` when either plan has no total. Do not promise that an extra helps every debt: when the first one never ends, it can take money that would reach the others.
- **Balance.** It is at least 1 cent: a debt that was paid is removed.
- **Loan.** `number` of a payment is `paid_installments + 1`. A repeated one gives 409 `refused` with "Esta parcela já foi registrada." The category suggested, Amortização, comes from the catalog. `next_due_on` means nothing when `remaining_installments` is 0. `due_day` is the day of every month: ask it when the date typed is the last day of a month with fewer than 31 days, because 28/02 may be day 28, 29, 30 or 31. Left out, it is the day of the date, or the saved one when the date does not change.
- The paid count may be typed again, but never below the last installment recorded here. If it was raised by hand, undoing is refused until it goes back.
- A loan with installments recorded cannot be removed: undo them first, or its expenses would have no origin to be changed at.
- An expense paired with another book (3B3) keeps its payment until the pair is undone.

## Code

`CardDebtData`, `LoanData` and `AssetData` implement `PositionData` (`application/position_data.rs`). Register, change and remove are written once for the three, in `usecases/position` and `PostgresPositionRepository`, with `StoredPosition` for the SQL of each table. `Loan::paid` and `Loan::payment_undone` are the only ones that move a loan; `PostgresLoanPaymentRepository::save` writes the loan, the entry, the payment and the audit in one transaction, and the version of the loan decides between two people.

`PayoffPlan` and `NetWorth` are plain calculations over what was read. With 500 records of 600 months they take over 40 ms of CPU, so lists, net worth and the simulation run them through `away_from_requests` (`spawn_blocking`, at most half of the cores at once). Net worth reads its parts in one snapshot.
