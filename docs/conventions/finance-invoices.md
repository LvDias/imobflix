# Finance invoices

Area `invoice` of `crates/finance` (3B4): limit, invoices, payment and undoing it. Read `finance-base.md` and `finance-entries.md` first. For 3W2, 3W4, 3B6 and 3B8.

## Routes

All under `/finance/books/{book_id}`.

| Route | What |
|---|---|
| `GET /cards` | each active card with `limit`, `used`, `available` and `invoice`, the one to pay first |
| `GET /cards/{id}/invoices/{closing_on}` | summary, entries, payments, and the invoices before and after |
| `POST /cards/{id}/invoices/{closing_on}/payments` | pays everything pending: `action_id`, `total`, `account`, `date` |
| `DELETE /cards/{id}/invoice-payments/{payment_id}` | undoes that payment |
| `GET /entries/{id}/invoice` | the invoice of a card entry, and the ones it can go to |
| `PUT /entries/{id}/invoice` | moves the entry to the invoice that closes on `closing_on` |

## Rules

- **An invoice is identified by its closing date**, not by the month: with some days (closing 30, due 31), or after the days of a card change, two invoices are due in the same month. Its name is the month of `due_on`. Start from `invoice.closing_on` of `GET /cards` and walk with `previous` and `next`; any other date is 404.
- `status`: `open` up to the closing day inclusive, then `closed`, `late` after the due day, or `paid`. It is `null` for one that closed with nothing in it, cancelled entries aside: no badge.
- `invoice` in `GET /cards` is the oldest with something pending. With nothing pending it is the open one.
- `pending` is what a payment covers and what goes in `total`. `total` of the summary also has what is already settled.
- An invoice has several `payments` when something entered after the first. Each one is undone alone.
- `date` is not after today. `account` is an active account of the book.
- 409 `refused`: show the message; when the total changed it says the new one, and the invoice has to be read again. 409 `conflict`: reload. Repeat `action_id` until an answer arrives.
- **Moving**: only to the invoice before or after the one of the purchase date, or back to it. `previous` and `next` of `GET /entries/{id}/invoice` are null when it cannot go there. The date and the version of the entry stay. Changing its date or its card later forgets the move for good, even if the old date or card comes back. So may changing the days of the card while the invoice of the move is still open: the open invoice grows and the entry can count in it again. Closed invoices keep what was moved to them.
- Entries come as `EntryDto`, with the other side of a transfer hidden as in `finance-entries.md`. Paying settles such an entry too; only its own side changes. Moving it is 403.

## How it works

- `BillingCalendar` (`enterprise/entities/invoice.rs`) is the only place that turns a day into an invoice. It takes the days of the card and those of `finance.card_previous_days`: an old closing holds up to its `valid_until`, a new one only after it, so a closed invoice never changes. The invoice that was open when the days changed runs to the next new closing.
- `finance.invoice_moves` says on which day an entry counts for its invoice (`billed_on`), with the date and card it had then; the row only holds while both are the same, and `entry_store.rs` cancels it in the transaction that changes either. `billed_on!()` in `postgres_invoice_repository.rs` reads it. Whoever needs the invoice of an entry asks this area; the date of the entry alone is not enough.
- **A purchase in installments puts one part in each invoice**, one after the other from that of the first part (`BillingCalendar::installment_days`), even when a short month pulls a date into the invoice before. The dates stay. `POST /entries` writes a row of `invoice_moves` for each part and answers 409 when the card changed meanwhile.
- Paying, undoing and moving take `FOR UPDATE` on the card, compare its version, and read the entries in the same transaction.
- `finance.invoice_payments` keeps the closing date, the payment date and the account. The total and the number of entries come from the entries. Undoing sets `deleted_at`. The foreign key of `entries.invoice_payment_id` includes the card, so a payment never settles an entry of another card.
- An active payment always has an entry, and that entry keeps the book: `invoice_payments` is in `REMOVABLE_WITH_THE_BOOK`.
- Tests that need an `invoice_payment_id` in Postgres use `test_support::insert_invoice_payment`. The fictional year has one payment per paid invoice and one account in each book.
- **3B6**: undoing the payment of a charge whose entry has `invoice_payment_id` is 409 (criterion 48).
