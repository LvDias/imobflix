# Finance statement import

Area `statement_import` of `crates/finance` (3B9), criteria 69 to 77. Read `finance-base.md` first. For 3W8.

## Routes

Under `/finance/books/{book_id}/statement-imports`:

| Route | What |
|---|---|
| `POST ?account=` | raw bytes of the file. 201 with `import`, the preview. A CSV file without columns gives 200 with `columns` and keeps nothing |
| `GET /{id}` | the preview, with the situations of now |
| `POST /{id}/confirmation` | the chosen lines become entries, all or none |

## Flow

1. Send the file with `account`. An OFX file is already the preview.
2. For CSV, `columns.rows` has the first 5 lines. Each cell says how the system reads it as a `date` and as an `amount`, null when it cannot: that is the live example. `suggestion` has the columns recognized by name. Send the same file again with `date_column`, `description_column`, `amount_column` (or `credit_column` and `debit_column`) and `has_header`. Columns count from 0.
3. The preview has every line, at most 5.000, without pages. `amount` is positive, in cents, and `direction` is `in` or `out`. `reason` explains an `error`; `similar` is the entry it looks like.
4. Confirm with `number`, `category` and `situation` of each ticked line. `situation` is the one on the screen.

## Answers

- 422 on `file`: show the message. On `lines[i].category`, `i` is the position in the request, from 0. On `account`, when confirming: the account was removed after the preview, so nothing can be imported into it.
- 409, `refused` or `conflict`: nothing was saved. Read the preview again and compare the situations.
- 404: expired after 24 hours, confirmed, or created by someone else. Send the file again.
- Repeating a confirmation gives the first answer and creates nothing, even with other lines.
- 429: 30 previews of this person are open, or too many files are being sent now (`app/src/uploads.rs`).

## Situations

Never stored: `StatementImport::checked` computes them from `StatementHistory`, on every reading and again in the confirmation.

- `already_imported`: account, bank identifier, date and amount equal to a row of `finance.imported_lines` whose entry was not removed. That table keeps what the bank sent, so editing the entry changes nothing.
- `similar`: an entry of the book with the same amount and direction, of this account or of none, not cancelled, up to 3 days apart. One entry explains one line, the nearest first.
- **An awaited commission is searched further,** up to 60 days before or after (`AWAITED_COMMISSION_DAYS`), and only for money that came in and that the 3 days did not explain: an entry of a commission, still Aguardando, with the same amount, of this account or of none. It is also `similar`, so the line is shown and starts unticked. It is safer than ticked: the awaited commission already counts in the total of the month, and importing the line too would count it twice. `similar.is_awaited_commission` tells the screen, also within the 3 days, to ask for the commission to be settled with the day of the line. The 60 days are a choice, with no measure behind it.
- **What this does not recognize:** an amount that arrives lower, with a tax or a fee taken out; several installments in one deposit; and a commission already settled by hand with a day more than 3 days from the one of the bank. The line comes as `new`, already ticked. With equal installments, the entry shown may be the next one.
- A CSV line has no bank identifier: sent again, it is `similar`.

## Confirmation

`StatementImportRepository::confirm` runs in one transaction: it claims the action (the id of the import), deletes the preview, takes `FOR NO KEY UPDATE` on the book and `FOR UPDATE` on the account, in this order, and reads the history again. If it is not the one the use case saw, 409. Every write that creates or edits an entry takes `FOR SHARE` on its book first (`write_entries`). So two previews of the same file never enter twice, and an entry saved meanwhile is seen, also one without an account, as the ones of a commission. The other writes of that book wait while the import is saved; reading does not.

## Files and data

- The readers are in `enterprise/entities/statement/`: `file.rs` (size, encoding, format), `ofx.rs`, `csv.rs`, `reading.rs` (dates and amounts). No file is opened and no address is read. Every `<!` in an OFX file is refused, and so is a CSV cell or an OFX value over 2 KB (`VALUE_MAX`). A file is read in `calculation::away_from_requests`, so a hostile one does not hold the other requests.
- The file is never stored. `finance.statement_imports` has the lines for 24 hours; `finance::clean_up` deletes only expired rows of that table, every 5 minutes.
- Nothing of the file goes to a log. The audit has one record per entry and one of the import, with the number of entries.
