# Recurring charges

Area `charge` of `crates/finance` (3B6). Read `finance-base.md` first. For 3W5 and the block "Cobranças a vencer" of Início.

## Routes

Under `/finance/books/{book_id}/charges`:

| Route | What |
|---|---|
| `GET /` | every charge, `totals` and the `responsibles` of the form |
| `POST /` | registers; `action_id` once per form, repeated until an answer arrives |
| `GET /{id}` | one charge and its last 5 `payments` |
| `PUT /{id}` | the whole form, with `version`; an empty field goes as `null`, one left out is 422 |
| `PUT /{id}/activation` | `version` and `is_active` |
| `POST /{id}/end` | `version`; there is no reopening |
| `POST /{id}/payments` | `due_date` (the `next_due_date` on the screen), `date` and `amount` of the expense, `version` and `action_id` |
| `DELETE /{id}/payments/{payment_id}` | undoes the last payment |

`GET /finance/charge-notices` has the notices of every book the person opens, the oldest first, in pages. `meta.total` is the number beside the menu item; `books` has the number of each book, zero included. With `per_page=5` it feeds the block of Início.

## Rules

- Money is in cents. `status` is `up_to_date`, `due`, `late` or `ended`, and is only about the dates: show a charge with `is_active` false apart. On the due date itself it is `due`, and `late` from the next day on.
- Nothing about being late is stored. `ChargeData` computes it from `paid_until`, or from `starts_on` (the day of registration) when nothing was paid. Emptying `paid_until` in the form starts again from the day it is emptied.
- The next due date is the first one after `paid_until`. Moving the due day to later in a month already paid makes that month due again; the person corrects `paid_until` in the same form.
- `totals.late` has the active charges, those with notices off included, and `totals.late_deactivated` the deactivated ones. Ended ones are in neither; each keeps its own `late_total`, frozen on `ended_on`.
- A book has at most 500 open charges; ended ones do not count. One more is 409 `refused`.
- `paid_until` cannot go behind the last recorded payment (422): undo the payment first.
- `external_reference` is accepted only on creation and is kept on a change.
- `responsible` is a member id from `responsibles`. It comes null when that person no longer opens the book, and the notices go to the owner. When that person closed their own account they are still the one shown, and only the e-mail goes to the owner; an owner who closed it gets none.
- A payment creates an expense with the charge as origin: `pending` on a credit card, `settled` otherwise. The expense is changed or removed only here (`is_linked` in `finance-entries.md`).
- **`version` and `action_id` of a payment** come from the same reading as the amount on the form, and are optional. Another `version` is 409 `conflict` and creates nothing: the category and the card of the expense are the ones the person saw. The same `action_id` creates nothing and answers 201 with the charge of now, also after it was changed or ended. After that payment was undone it is 409 `conflict`. Another date or amount takes a new `action_id`. Without them only `due_date` is compared.
- "Este vencimento já foi pago" is only for a due date that `paid_until` reaches. Any other due date than the next one, as after the due day changed, is 409 `conflict`.
- 409 `conflict`: reload. 409 `refused`: show the message (cycle already paid, charge ended, something chosen was removed, not the last payment, expense in a paid invoice or paired with another book, dates changed after the payment).
- A charge is never removed, only ended, so its book cannot be removed and its category does not change group.

## A charge that enters the book by itself

`docs/product/auto-charges.md`, behind `AUTO_CHARGES_ENABLED`. `infra/jobs.rs::enter_charges` runs in the API every 5 minutes, only when it is on.

- `enters_on_due` in the body marks, and left out keeps what is saved: a screen that does not show the choice does not send it. `true` with the switch off is 422. In the charge it comes only when true.
- `waiting` has the dates of the expenses that entered and nobody paid, and comes only when there is one. They are entries with the charge as origin, `pending` and without a card; the month of their date says which due date they are of. "Registrar pagamento" settles the one of its month (`paid_with`).
- `enters_from` is the first day whose due date may still enter. `entered` moves it to the next month in the transaction that creates the expense, under the `version` of the charge: that is what makes it once per month. Only `max` changes it elsewhere, never backwards; undoing a payment on the due day or later moves it past that month too.
- A charge that no longer owes a month, or that ends, takes its expense out of the book in the same transaction (`leaving`). New dates alone never do: without `paid_until`, `starts_on` goes back to the first day of the oldest waiting month, and what would still be left out is 409 `refused`.
- The routine does nothing for a month with a payment or with an equal expense typed or imported (`has_equal_expense`).
- For tests: `finance::charge_entering(&context)` handles one account with the `today` it is given.

## The daily e-mail

`infra/jobs.rs::send_charge_notices` runs in the API every 5 minutes. From 8:00 in São Paulo each person gets at most one e-mail per day and workspace, with name, due date and state, never an amount.

- Approved by the Maestro on 2026-12-22: finance has its own table, `finance.charge_emails`, instead of `auth.notices`, whose text is fixed when it is saved. Here the list is built again on every attempt, so a book lost or a charge paid in between is not in the e-mail.
- `claim_email` is one atomic statement on `(workspace_id, user_id, day)`: two workers never hold the same e-mail. It also sets the next attempt, 5 minutes later and then doubling up to 1 hour, until the day is over. The row has no name, address or text, and is deleted after 30 days.
- The id of the row is the same on every attempt and is the idempotency key of the provider. If the first attempt arrived but its answer was lost, a second one with another list is refused by the provider and counts as sent: one e-mail, never two.
- Finance knows only the port `ChargeMailer` and a user id. `app/src/charge_mailer.rs` finds the address and the name of the account, writes the text and uses the `EmailGateway` of `auth`. A person removed (`auth.users.deleted_at`) gets none, and it is not tried again that day.
- The text names the account and the link carries its id (`/financeiro/avisos?conta=<workspace id>`). The id is only a hint: the screen asks before switching, and the server checks the membership.
- Logs have ids and the error code only.
- For tests: `finance::charge_notices(&context, mailer)` runs one round with the `now` it is given.
