# Finance results (3B5)

Opening balance, summary and cash flow of a book. Read `finance-base.md` first. Types are in `frontend/lib/api/schema.d.ts`.

## One calculation

`BookResults` (`enterprise/entities/book_results.rs`) is the only place with the formulas of criteria 15 and 25 to 29. The repository reads the typed opening balances and the totals per month and category in one snapshot; summary, cash flow and opening balances derive from them, so their numbers always agree. Nothing calculated is stored.

- `counted` is every entry that is not cancelled; `settled` is only the settled part. Every number comes in both.
- An opening balance is `typed`, `carried` (last typed year before, or the first entry, plus the balance of every month up to the previous December) or `zero` (nothing before). A typed one is the same in both columns. **A carried one has its own value in each column**, the accumulated of December of that column, so a pending entry of last year never enters the settled column of this one.
- Typing the balance of a year cuts the carry: earlier years stop counting from there on.

## Routes, under `/api/finance/books/{book_id}`

| Route | Answer |
|---|---|
| `GET /summary?year&month` | `has_entries`, `opening_balance` of the year, `month` and `year`, each with `statement` and `categories` |
| `GET /cash-flow?year` | `opening_balance`, `months` (always 12, `month` from 1 to 12) and `year`. It is the endpoint of criterion 88 |
| `GET /opening-balances` | one row per year: the current one and those with an entry or a typed balance, newest first, not paginated |
| `PUT /opening-balances/{year}` | `{ amount, version }`. `amount` in cents, may be negative or zero; `version` null when the year has no typed balance |
| `DELETE /opening-balances/{year}?version=` | goes back to the calculated balance, which is the answer |

- A `statement` has `income`, `expense`, `result`, `investment`, `redemption`, `contribution`, `withdrawal`, `balance` and `accumulated`. Groups come without a sign: the screen adds it (Gastos, Investimentos and Retiradas are minus). `result`, `balance` and `accumulated` may be negative.
- `categories` has every group, the largest counted total first; "Gastos por categoria" filters `group = "expense"`. A category that was removed still appears with its name.
- `has_entries` is false only while the book never had an entry (a cancelled one counts as having).
- Errors: 403, 404 (book, or no typed balance to remove), 409 on a stale version, 422 on `year`, `month` or `amount`. Repeating the first `PUT` of a year (`version` null, same amount) or sending the current version and amount saves nothing and answers 200. Repeating a change with the version it replaced gives 409: reload.
- The version of a year goes on after a removal, so a screen opened before it gets 409.
- Whoever opens the book may type its opening balance (criterion 3).
