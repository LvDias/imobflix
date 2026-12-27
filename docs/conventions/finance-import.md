# Finance statement import

Area `statement_import` of `crates/finance` (3B9), criteria 69 to 77. Read `finance-base.md` first. For 3W8.

## Routes

Under `/finance/books/{book_id}/statement-imports`:

| Route | What |
|---|---|
| `POST ?account=` | raw bytes of the file. 201 with `import`, the preview. A CSV file without columns gives 200 with `columns` and keeps nothing |
| `GET /{id}` | the preview, with the situations of now |
| `POST /{id}/confirmation` | the chosen lines become entries, or settle the entry they are, all or none |

## Flow

1. Send the file with `account`. An OFX file is already the preview.
2. For CSV, `columns.rows` has the first 5 lines. Each cell says how the system reads it as a `date` and as an `amount`, null when it cannot: that is the live example. `suggestion` has the columns recognized by name. Send the same file again with `date_column`, `description_column`, `amount_column` (or `credit_column` and `debit_column`) and `has_header`. Columns count from 0.
3. The preview has every line, at most 5.000, without pages. `amount` is positive, in cents, and `direction` is `in` or `out`. `reason` explains an `error`; `similar` is the entry it looks like.
4. Confirm with `number`, `category` and `situation` of each ticked line. `situation` is the one on the screen. When the line is the entry in `similar`, and its `can_settle` is true, send its id in `settles_entry_id` and no `category`. When the line is a commission that came with another amount, send `settles_with_other_amount` instead (below). The answer counts `entries`, the ones created, and `settled_entries`; `newest_on` is the newest date of both.

## Answers

- 422 on `file`: show the message. On `lines[i].category`, `i` is the position in the request, from 0; it also refuses a category sent with an entry to settle. On `lines[i].settles_with_other_amount`: the money went out, `settles_entry_id` was sent too, or another line has the same installment. On `account`, when confirming: the account was removed after the preview, so nothing can be imported into it.
- 409, `refused` or `conflict`: nothing was saved. Read the preview again and compare the situations.
- 404: expired after 24 hours, confirmed, or created by someone else. Send the file again.
- Repeating a confirmation gives the first answer and creates nothing, even with other lines. Two exceptions. `other_amounts` is not stored, and an entry that was imported before, went back to Aguardando and was settled now counts in `settled_entries` only when the request says so. Both come from the installments of the request that repeats and from the entries of now, so repeat the same body.
- 429: 30 previews of this person are open, or too many files are being sent now (`app/src/uploads.rs`).

## Situations

Never stored: `StatementImport::checked` computes them from `StatementHistory`, on every reading and again in the confirmation.

- `already_imported`: account, bank identifier, date and amount equal to a row of `finance.imported_lines` whose entry was not removed. That table keeps what the bank sent, so editing the entry changes nothing. One exception: while the entry waits again (Aguardando) with the same amount, in this account or in none, its line is `similar` to it, however far its date is now, and may settle it. With another amount, in another account or linked to a transfer it stays `already_imported`: settling by the line would change what the person typed. Cancelled, it is `already_imported` too, also when it waited in between: money that the person said did not come does not enter again. The row is never deleted: when another line settles the entry, its row is replaced (`insert_imported`). **Known limits:** then the first line is no longer recognized by its identifier, and comes as `new` when nothing near explains it; and a commission settled with another amount, back in Aguardando with the expected amount typed again, is settled in Lançamentos and not by that same line. If that line was other money, chosen by mistake, the file with the identifiers of the bank (OFX) sent again shows it in one of three ways: only back in Aguardando, with the received amount, it is `similar`; back in Aguardando with the amount corrected, or cancelled, it is `already_imported`, and that money is typed in Lançamentos. The screen says so: "Se corrigir o valor, a linha do extrato não volta: se ela era outro dinheiro, lance à mão." † It does not come back as `new`, because it would come ticked, and whoever only corrected the amount of the commission would count the same money twice. A commission undone while a version from PR 181 to PR 183 was on the air already lost its row, and nothing brings it back: its line comes as `similar` up to 60 days from its date, and as `new`, already ticked, when it is further away or was cancelled after that.
- `similar`: something of the book with the same amount and direction, of this account or of none, not cancelled. Each one explains one line, the nearest first. The line is shown and starts unticked, and is never refused: the person may still tick it. `similar.kind` says what it is, and `SimilarKind` how far it is searched, before or after:

  | `kind` | What it is | Days |
  |---|---|---|
  | `awaited_commission` | installment of a commission, still Aguardando | 60 (`AWAITED_COMMISSION_DAYS`) |
  | `awaited_share` | the share of the partner of a commission, still to be passed on. Never settled by the line: the screen sends the person to Comissões | 60 |
  | `charge`, `loan` | payment of a Conta a pagar or of an installment, already recorded | 10 (`PAYMENT_DAYS`) |
  | `invoice` | payment of a card invoice, already recorded, by this account | 3 (`SIMILAR_DAYS`) |
  | `account_move` | money moved between this account and another one of the book, already recorded in "Saldo das contas" | 3 |
  | `other` | any other entry, also a commission already settled, or one linked to a transfer, which Lançamentos does not settle | 3; the fee of a rental 10, and its brokerage 60, as its confirmation asks (`RentalFeeKind::similar_within_days`). The entry only says which one in its text: a brokerage with the text rewritten is searched up to 10 |

- `similar.status` says if that entry is still Aguardando (`pending`) or already Efetivado (`settled`, always so for an invoice or a movement). `similar.can_settle` says if the line may settle it: a pending one that is of no transfer, invoice, charge, loan or share of a partner, which have their own records (`Entry::is_awaited`). Those stay pending: the person leaves the line out and settles them where they were made. Until then they are not in what was received or paid.
- **An entry still Aguardando, typed or of a commission:** it already counts in the total of the month, and importing the line too would count it twice. So the line can settle it: the entry becomes Efetivado with the date of the line and the account of the statement, and keeps everything else, the category too; its previous date stays in the audit. The entry is never taken from the request: `settles_entry_id` only counts when it is the one suggested for that line in the reading of that moment. Another id, of another book, invented, or the same entry in two lines, gives the same 409 as a line that changed, without saying which. The 60 days of a commission are a choice, with no measure behind it.
- **A commission that came with another amount** (a tax taken out, the part of a colleague) is never suggested: the person looks for the installment and says that the line is it.
  - The list is `GET /finance/books/{book_id}/entries?awaited_in={account}`, with the account of the statement: installments still Aguardando, of that account or of none, without the ones linked to a transfer, of every date. It is paginated, newest date first, and takes `text`. `Entry::is_awaited_in` is the same rule.
  - Send `settles_with_other_amount`, with `entry_id` and `expected_amount`, the amount the person saw, in cents. The installment takes the amount, the date and the account of the line. The other installments and the commission keep theirs, and the difference creates no entry. The audit has both amounts.
  - 409 `commission_changed` when the installment is not as the person saw it: another amount, already received, removed, of another book or account, or linked to a transfer. It says neither why nor which: choose again every installment with another amount. One changed during the confirmation is a 409 `conflict`: its version is checked again under the lock of the book.
  - `other_amounts` in the answer has the installments whose amount changed, with `expected_amount` and `amount`. **Known limit:** an installment that goes back to Aguardando keeps the amount of the line. The expected one is only in this answer and in the audit, and the person types it again.
  - Not covered: several installments in one deposit, and one installment paid in two.
- **A payment of a charge or of a loan** is often recorded days after it was made. The limit is 10 days and not more, because the one of the next month has the same amount.
- **An invoice** is not an entry: `similar.id` is the payment, `description` the name of the card and `amount` the sum of its purchases, which already count. An undone payment, or one by another account, is not read.
- **A movement between accounts** (`finance.account_moves`) is not an entry either: `similar.id` is the movement and `description` the name of the other account. It is read in the statement of each one of the two, also with `ACCOUNT_BALANCES_ENABLED` turned off after some use. With another movement, or an invoice, of the same amount and as many days away, the newest `id` is the one shown: the line starts unticked with any of them. **Known limit:** the one recorded after both statements were imported is not recognized: the lines are already entries, and the movement counts again in the two balances. The form says not to record it, and "Conferir saldo" shows the difference.
- **A purchase on a card is never `similar`.** It leaves the account only with its invoice, so a line of the account with the same amount is something else.
- **What this does not recognize,** so the line comes as `new`, already ticked, and may count twice:
  - an amount that is not the same: a tax or a fee taken out, interest, a discount, or several payments in one line; for a commission, the person may still say which installment it is;
  - an invoice not yet paid in the system, because only its payment is read;
  - a payment, a commission settled by hand or an entry typed further apart than the days above; with equal installments, the entry shown may be the next one;
  - an income typed as Aguardando that is not of a commission, after 3 days;
  - a transfer recorded with another account, more than 3 days apart, or after the import, between accounts of one book or between books.
- **The import first and the record after is not seen here.** Paying a charge, an installment or an invoice, or recording a transfer, does not look for a line already imported, so the amount enters twice. The forms of a charge, of a loan and of an invoice say so; nothing checks it. For a charge or a loan, the way out is to say in its form what was already paid, which creates no expense; for the others, remove the imported entry. Only the confirmation of a commission asks (see `finance-commissions.md`).
- **Each file is compared by itself.** What explained a line of one file may explain another line of a later file, with the same amount and within the days above. That line starts unticked, with what it looks like beside it, and the person ticks it when it is something else.
- A CSV line has no bank identifier: sent again, it is `similar`.
- **What was left out is not remembered:** in the same file, sent again, it is `new`. The screen starts unticked the new lines dated from the first to the last `already_imported`, which a CSV never has.

## Confirmation

`StatementImportRepository::confirm` runs in one transaction: it claims the action (the id of the import), deletes the preview, takes `FOR NO KEY UPDATE` on the book and `FOR UPDATE` on the account, in this order, and reads the history again. If it is not the one the use case saw, 409. Every write that creates or edits an entry takes `FOR SHARE` on its book first (`write_entries`). An entry settled by a line is part of the same transaction. A deal reopened meanwhile either comes first, and the import stops with 409, or finds the installment settled, and leaves a pending matter (criterion 84). So two previews of the same file never enter twice, and an entry saved meanwhile is seen, also one without an account, as the ones of a commission. The other writes of that book wait while the import is saved; reading does not.

Known limit: confirming a statement of 5,000 lines holds its book for about 0.3 s, measured in the cloud with 20,000 entries in the book. Whoever saves in that book waits for it, and with many saving at once other accounts may wait as long. There is no time limit on that wait. Measure again before raising the 5,000 lines.

## Undoing a whole import

Behind `UNDO_IMPORT_ENABLED`; the rules are in `../product/undo-import.md`. Under `/finance/books/{book_id}/confirmed-imports`, 404 while it is off:

| Route | What |
|---|---|
| `GET ?page=&per_page=` | the imports confirmed, newest first, the undone ones too |
| `GET /{id}` | `items`, never paginated: `goes_back_to` is null for what is cancelled, and `blocked_by` says why it cannot be undone. Empty once undone |
| `POST /{id}/undoing` | all or none. Repeating gives the same 200. 409 `refused` when something blocks it, `conflict` when it changed at that moment |

- `confirm` records the group with the switch on or off (`postgres_confirmed_import_repository::record`), after the entries are written and before `insert_imported` replaces the line of an entry imported before. `finance.confirmed_imports` has the id of the preview; `finance.confirmed_import_entries` has the version in which each entry was left, the one of its commission, and what is needed to go back.
- `ImportedEntry::obstacle` is the only place that decides what blocks. A new way of changing an entry has to raise its version, as `write_entries` does, or it is not seen. A closing of a period, if there is ever one, is one more reason there.
- `undo` holds the book as the confirmation does, reads the group again and compares it whole, then writes with `write_entries`, which leaves the audit and `account_changed_at`. It takes the lines of the group out of `finance.imported_lines`, so they are `new` again, and puts back the earlier ones.
- `write_entries` updates every entry of a batch in one statement. The time of undoing 5,000 is not measured yet: `cargo test -p finance --release measure_the_undoing -- --ignored --nocapture`.

## Files and data

- The readers are in `enterprise/entities/statement/`: `file.rs` (size, encoding, format), `ofx.rs`, `csv.rs`, `reading.rs` (dates and amounts). No file is opened and no address is read. Every `<!` in an OFX file is refused, and so is a CSV cell or an OFX value over 2 KB (`VALUE_MAX`). A file is read in `calculation::away_from_requests`, so a hostile one does not hold the other requests.
- The file is never stored. `finance.statement_imports` has the lines for 24 hours; `finance::clean_up` deletes only expired rows of that table, every 5 minutes.
- Nothing of the file goes to a log. The audit has one record per entry and one of the import, with the number of entries created and settled.
