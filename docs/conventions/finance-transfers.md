# Finance transfers

Areas `transfer` and `reconciliation` of `crates/finance` (3B3). Read `finance-base.md` and `finance-entries.md` first. For 3W2, 3W10, 3B4, 3B6, 3B8 and 3B9.

## What a transfer is

`finance.transfers` has only the id; date, amount and status live in the entries with that `transfer_id`. `Transfer::restore` gives each entry its part:

| Part | What |
|---|---|
| `receiver` | the entry where the money comes in (Aporte or Receita) |
| `sender` | the entry where it leaves, in another book (Retirada or Gasto) |
| `expense` | only in "gasto pago com dinheiro pessoal": the expense of the company, in the book of `receiver` |

A transfer has `sender` and `receiver`. Personal money has `expense` and `receiver`, and `sender` too when the person says which personal book paid, or pairs it later. A contribution without `sender` counts as **without a pair**.

`version` is a text made of the id and version of each entry: any change to one of them, category included, or another entry in its place makes it stale. Send back the one on the screen, as it came.

## Routes

| Route | What |
|---|---|
| `POST /finance/transfers` | both sides, by `action_id` |
| `POST /finance/personal-money-expenses` | expense and contribution, and `sender` or null |
| `GET /finance/transfers/{id}` | the parts, each with its book and entry |
| `PUT /finance/transfers/{id}` | the whole form; `date`, `amount` and `status` go to every entry; one of a card stays pending until its invoice is paid |
| `DELETE /finance/transfers/{id}?version=` | removes every entry |
| `POST /finance/pairs` | links two entries that exist |
| `POST /finance/missing-sides` | creates the other side of an entry and links it, by `action_id` |
| `DELETE /finance/transfers/{id}/pair?version=` | undoes the link between the books and keeps the entries |
| `GET /finance/reconciliation?company_book=&personal_book=&year=&paired=` | withdrawals and contributions of the company, with totals of the year |

- An error in a part comes in `sender.category`, `receiver.account`, `expense.subcategory`. The other fields have their own name.
- Suggested categories are chosen by the screen, by name, from the catalog of each book: PJ → PF, "Retiradas dos sócios" and "Outras receitas"; PF → PJ, "Empresa" and "Aportes dos sócios"; pró-labore, "Pessoas" and "Trabalho". Without the category, the field stays empty.
- Who opens only one of the books gets 403 on `/finance/transfers/{id}`; with none of them, 404. In lists, the entry follows `finance-entries.md`.
- 409 `conflict`: reload. 409 `refused`: show the message ("Este lançamento já tem par.").

## Pairing

Pairing changes only `transfer_id`: date, status, description, card and origin stay, until someone edits the transfer. Accepted: the groups above, the same amount, two different books, neither cancelled nor already paired. Up to 20 suggestions per entry, up to 5 days apart.

A charge, a loan or a paid invoice keeps control of its entry after a pairing: `PUT` and `DELETE` of the transfer give 409 `refused` until the pair is undone. **3B6 and 3B8**: when you undo a payment whose entry has `transfer_id`, refuse with 409 and ask to undo the pair first; otherwise the other side stays alone. **3B4**: an invoice settles only its own entry; the other side keeps its status.

After the pair is undone, who opens only one of the books reads the text of that entry again ("Retirada para Pessoal" names the other book). **3W10** says so in the confirmation: "Quem vê só um dos livros volta a ler a descrição e a observação do lançamento."

## Writing

`TransferRepository::write` is the only one that creates or changes a transfer. It locks the row of `finance.transfers` before the books, and gives 409 when its entries are no longer those the use case read, so two people never add two senders. Whatever puts a `transfer_id` in an entry goes through it.

Tests that need a `transfer_id` in Postgres use `test_support::insert_transfer`.
