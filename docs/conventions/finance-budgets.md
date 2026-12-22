# Finance goals and reserve (3B7)

Areas `budget` and `reserve` of `crates/finance`. Read `finance-base.md` first. For 3W6. Money is in cents; percentages are text, cut to one decimal place.

## Goals, `/api/finance/books/{book_id}/budgets`

| Route | What |
|---|---|
| `GET ?year&month` | `budgets` in force in the month, the highest percentage first; `without_budget`; `amount` and `counted` of the summary line |
| `POST` | `{ category, year, month, amount, external_reference? }`: a goal from that month on |
| `PUT /{id}` | `{ version, year, month, amount }`: another amount from that month on |
| `DELETE /{id}?version&year&month` | ends it from that month on |

- One row per category in `finance.budgets`, with the version; `finance.budget_amounts` has the month each amount starts. An empty amount means that the goal ended there. The amount of a month is the last one that started up to it (`BudgetData::in_force`).
- A change leaves the previous months **and** a later change as they were. Ending also drops the later changes. A goal ended in the month it started leaves no trace on the screen, only in the audit.
- Defining again a category whose goal ended continues the same row, so `version` goes on.
- `status` compares exact amounts with `counted`, which includes what is pending. `remaining` is negative by the excess. `next_change_month` ("2026-03") is the first later month with an amount of its own, even an equal one, or in which the goal ends, null when there is none.
- 409 `conflict`: reload. `POST` on a month that already has a goal of another amount is also 409; with the same amount it writes nothing. `PUT` and `DELETE` on a month without a goal are 404.
- A removed category keeps its goal until somebody ends it, and does not accept a new one: in `without_budget`, hide "Definir meta" when `is_category_removed`.
- A category that ever had a goal keeps its group (`CATEGORY_USES`), like one with entries.

## Reserve, `/api/finance/books/{book_id}/reserve`

`GET`, and `PUT { months, version }` with `version` null while nobody typed a goal (it starts at 6). Both answer the same.

- `saved` = low risk investments − low risk redemptions, settled and dated up to today, never below zero.
- `target` is null while it cannot be calculated, and `missing_target` says why: `no_complete_month` since the first counted Gasto, or `no_recent_expense` in the last 12 months. The month of the first Gasto counts as a whole month.
- `target.amount` comes from the total of the months, not from the rounded `average_expense`, and is rounded up to the cent, so that a goal reached always covers all its months. `covered_months` is text, in halves ("3.5").

Nothing calculated is stored. Neither area has `deleted_at`: both go with their book and do not keep it from being removed.
