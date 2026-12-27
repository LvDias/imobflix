# Finance entries

Area `entry` of `crates/finance` (3B2): `/finance/books/{book_id}/entries`. Read `finance-base.md` first. For 3W2, 3W3, 3W9 and 3B3.

## Routes

| Route | What |
|---|---|
| `GET /entries` | list, `meta` and `totals` of the whole filter |
| `POST /entries` | one entry, or 2 to 120 with `installments`; always a list in `data` |
| `GET /entries/{id}` | one entry, to reload after a 409 |
| `PUT /entries/{id}` | the whole form, with `version` |
| `POST /entries/{id}/settlement` | `version` and `date`: a pending entry becomes settled |
| `DELETE /entries/{id}?version=&scope=one\|following` | the entries removed, in `data` |

## Rules

- Money is in cents, always positive; `group` gives the direction. `totals` has the six groups, zero included, and never counts what is cancelled.
- `action_id` is made by the client once per form and repeated until an answer arrives.
- `PUT` takes every field: an empty one goes as `null`, and one left out is 422, so nothing is erased by accident. `external_reference` is accepted only on creation and is kept on a change.
- `version` is the one on the screen, also to remove; with `scope=following`, that of the chosen installment.
- 409 `conflict`: reload. 409 `refused`: show the message.
- `is_linked`: a transfer, charge, loan, paid invoice or the share of the partner of a commission controls the entry. `PUT` accepts another category of the same group, subcategory and note, with the other fields equal to what is stored; everything else, `settlement` and `scope=one` give 409 `refused`.
- `scope=following` is only for an installment. Of this one and the next ones it removes those pending and not linked, and leaves the others, this one included; with none to remove it gives 409.
- A card entry is settled only by its invoice: 422 on `status`.

## Filters

`year` and `month`; `year` alone is the whole year, neither is every date, and `month` alone is 422. `group` takes several separated by commas (`income,expense`). `status` also takes `counted` (settled and pending). `category`, `subcategory`, `payment_method`, `account`, `card`, `commission` (its id: the installments and the share of the partner), `text`, `page`, `per_page`. `text` looks at description and note, without accents or case. An id of another book finds nothing.

## Transfers with a book the person cannot open

The entry comes with `has_hidden_side`, the description "Transferência com outro livro" and no note, external reference or `transfer_id`; the search does not look at the hidden text, and any change is 403. All of it comes from the rows of `finance.entries` with the same `transfer_id`, so 3B3 has nothing to do here. `EntryDesk` (`usecases/entry/mod.rs`) decides it for this area. Whatever else shows an entry to a person builds `EntryDetails::new(&catalog, entry, has_hidden_side)` (`application/entry_details.rs`), which hides these fields, and answers with `EntryDto` (`infra/http/entry_dto.rs`); both belong to the base.

## Database

`finance.entries` has the generated column `search_text` and indexes on `transfer_id` and `installment_series_id`: 3B3 does not create the first one again. `finance.search_key(text)` drops case, accents and repeated spaces.
