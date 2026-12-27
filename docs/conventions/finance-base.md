# Finance base

`crates/finance` is built by several tasks at once (3B1 to 3B10). Areas do not import each other; what two of them share is here. Changing anything on this page is a separate change, agreed with the Maestro.

## Where things go

Use cases in `application/usecases/<area>/`, traits and fakes in `application/repositories/`, Postgres in `infra/database/`, one file per area and one line in the `mod.rs`, in alphabetical order. Whoever merges second keeps both lines. `src/lib.rs` allows dead code only while the base has parts that nobody uses: the last area task to merge removes the `allow`.

## Reading and access

- **Routes** live under `/finance/books/{book_id}/...`, except what spans books (transfers, commissions, notices). An area adds `infra/http/<area>/` with `router(&FinanceContext)` and an `ApiDoc`, and merges both in `infra/http/mod.rs` inside `guarded(..)`, which answers 403 without `finance:access`. Every path starts with `/finance`, also of what spans books: an `app` test calls each documented `/api/finance` route as a person without the permission and expects 403.
- **`BookAccess`** (`context.book_access()`) is the first call of every use case. `open(&actor, book_id)` answers 403 without the permission and 404 for a book the person cannot open; `list(&actor)` gives the visible books. Filter every query by `workspace_id` and by the book it returned. What spans books (a transfer, a commission) **opens every book involved**, to read, change, remove or undo. A person with only one of them gets 403 on a change, and on reading sees that the other side exists without its book name, category or link (criteria 31 and 34). A job without an `Actor` uses `list_for_member`. Managing books also needs `actor.require(MANAGE_PERMISSION)`.
- Access is stored by **member id**, not user id (`finance.book_access`): whoever is removed and invited again is a new member and starts with no book. The rows stay when a member only loses `finance:access`, so giving it back returns the same books (F3). The owner sees which ones before giving it: `GET /finance/books?member_id=` lists them even while the person has no finance access. Saving a book stores exactly the people chosen, so it also erases the row of whoever has no finance access at that moment.
- **`FinanceMembers`** lists id, user, name and owner of whoever has `finance:access` now. A member id that comes from the client is checked against it (422).
- **`EntryRepository::catalog(workspace_id, book_id)`** loads the categories, subcategories, accounts and cards of a book, removed ones included (`is_removed()`), so an old entry still shows its names.
- **`EntryRepository::find(workspace_id, book_id, ids)`** returns only what it found, without an error. The area compares the ids and answers 404 when one is missing (criterion 4).

## Writing entries

- **`Entry::new(&catalog, data)`** checks everything of criteria 7 and 16 to 18 and answers 422 on `date`, `description`, `category`, `subcategory`, `payment_method`, `account`, `card`, `status`, `note` or `external_reference`. `entry.changed(&catalog, expected_version, data)` does the same for a change and keeps a removed category that was already there. `expected_version` is the one the **client** sent with the form: another one gives 409 (criterion 23). Only a change that nobody typed (paying an invoice, undoing) passes `entry.version()`. The group always comes from the category.
- **`InstallmentPart::split(first_date, total, parts)`** gives the dates and amounts of a split; `Entry::installments(&catalog, data, &parts)` turns them (edited or not) into entries. One part gives a plain entry: the area that requires at least 2 checks it.
- **`EntryBatch`** collects what one action creates, updates and removes, and writes the audit of each entry. Use `EntryBatch::new(&actor)`; `from_event(workspace_id)`, without audit, only for what an event does alone (F22).
- **`EntryRepository`**: `create(&batch, &action)` for a request that creates, `save(&batch)` for the rest. An area with its own table opens the transaction in its repository and calls `entry_store::claim_action` and `entry_store::write_entries` in it, next to its own statements. Nothing else writes `finance.entries`. `write_entries` inserts every created entry in one statement, and every event in another (`outbox::publish_all`): one refused row undoes all. A new column of `finance.entries` goes in `entry_columns!`, in `EntryRow` and in the typed `unnest` of `insert_all`.
- **`Action::new(&actor, "<area>.<verb>", id)`** is the id the client sends for the action. A repetition by the same person returns the ids of the first time and writes nothing. A failure does not spend the id. The action is not tied to a book: after `open`, read the returned ids again **through the book just opened**, and answer 404 when they are not there.
- `save` compares the version again, for whoever wrote between the reading and the saving. A stale version, a removed reference or a removed book gives `Conflict` (409) and saves nothing.
- **Links**: `invoice_payment_id` points to `finance.invoice_payments` and is written only by paying and undoing an invoice (`finance-invoices.md`). `transfer_id` points to `finance.transfers` and is written only by `TransferRepository::write` (`finance-transfers.md`). `origin` says who created the entry and has an id for a charge, a loan, a commission, the share of its partner (`commission_share`) and the fee of a rental (`rental_fee`). `entry.is_linked()` is criterion 24: such an entry changes and is removed only at its origin, and anywhere else the answer is **409**. The exception is its category (in the same group), subcategory and note, which may change in the entry. `changed` and `EntryBatch::remove` do **not** check this: the use case calls `is_linked()` before them. `origin`, `transfer_id` and `invoice_payment_id` never come from the body of a request.
- A card entry is `Settled` if and only if it has an `invoice_payment_id`. No entry goes back to `Pending` on a removed card (422 on `card`): 3B4 refuses to undo a payment on a removed card with 409 before that.

## Locks

**Whoever inserts or changes a row of its own area** (charge, debt, loan, asset, budget, account, card, category) first calls `references::hold_references(&mut tx, workspace_id, [Reference::Book(book_id), ..])` in the same transaction, with the book and every reference new to the row. It takes `FOR SHARE` in the one order of the crate and gives 409 when something was removed. The foreign key alone does not protect: a removal keeps the row, so the insert would wait and then leave an active row in a removed book.

`write_entries` takes `FOR SHARE` on the book, on every reference that is new to the entry and on the card of every entry created or changed. So:

- to remove a book, category, account or card, or change the group or risk of a category, take `FOR UPDATE` on its row first, then look for entries, and for the rows of the other areas that keep it from being removed (criterion 14), in the same transaction. For the group and the risk, **removed entries count too**: the foreign key refuses the change because of them, and without the check the person gets 500 instead of 409;
- to pay an invoice, take `FOR UPDATE` on the card first and only then read the entries, **in the same transaction** (`EntryRow` with `entry_columns!`). `EntryRepository::find` takes another connection of the pool: called with the card locked, it can exhaust the pool and stop everything. With the lock, nothing enters or leaves by a change while the total is compared. Save exactly the entries read; one removed meanwhile gives 409 by its version.

When the closing or due day of a card that has entries changes, 3B1 stores the old days in `finance.card_previous_days`, valid for closings up to `valid_until` (yesterday); on a repetition in the same day the first one stays. 3B4 reads them for the invoices already closed.

## Books and lists (3B1)

- **What keeps a book or a category** is in `infra/database/uses.rs`, as statements with `workspace_id` and the id. A task that creates a charge, debt, loan or asset adds its table to `BOOK_USES`, counting only active rows. A table that has `book_id` and `deleted_at` and does not keep the book (an opening balance, for example) goes to `REMOVABLE_WITH_THE_BOOK` in the test of that file, which fails for a table in neither. Whatever requires a group of its category (budget, charge) adds itself to `CATEGORY_USES`, which counts removed entries too. A subcategory never changes category.
- **`GET /finance/books/{book_id}/catalog`** is the one reading of categories, subcategories, accounts and cards for every form and filter. It has only what can be chosen now; the name of something removed comes with the entry that uses it. `ids_with_entries` says which of them were already used.
- Removing a category leaves its subcategories stored. `catalog` hides them and no entry accepts them.
- `usecases/catalog` is generic over `CatalogData`, and `PostgresCatalogRepository` over `StoredRecord`: the lock order, the version and the audit are written once for the four lists.

## Values

- `Amount` (1 to 99.999.999.999 cents), `MonthlyRate` (`rust_decimal`, percentage points, `NUMERIC(7,4)`, text in the API), `Month` and `BillingDay` (a missing day becomes the last one, from the original day), `LastDigits`, `text::required`/`optional`. They answer 422 on the field given. `f32` and `f64` fail a test.
- A total, a balance and an opening balance are `i64`, because they can be zero or negative.
- "Today" enters the use case in the `Request`; the handler gets it from `clock::business_date(clock::now())`.
- Balance = income − expense − investment + redemption + contribution − withdrawal (`EntryGroup::brings_money_in` gives the sign); result = income − expense. Accumulated investments and the reserve are investment − redemption of the same risk, shown never below zero (criterion 95). The fictional year has no redemption: 3B5, 3B7 and 3B8 test it with their own entries.
- `BookRecord<D>` is the entity of anything that belongs to a book: implement `BookRecordData` for the fields.
- `infra/http/dto.rs` has the enums of the API and `business_date` for dates. JSON names equal the fields of the errors (`amount`, in cents; `category`, an id).

## Audit

Only `application/audit.rs` builds an audit entry: `created`, `updated`, `deleted`, `revealed`, with a `FinanceEntity`, which adds `FINANCE_ENTITY_PREFIX`. A test fails if `AuditEntry` appears anywhere else. A text that a person types goes as `AuditField::private`, because it may name who paid or received: the description, the note, the external reference and every name (of a book, category, subcategory, account, card, charge, debt, loan or asset). So do the bank and the last digits. The record says that the field changed, not what it says. Dates, amounts, ids and words of a closed list go as `AuditField::shown`. A record written before this rule keeps its texts: none is changed or erased.

## Migrations

`20261223<NN>0000_<area>.sql`, where `NN` is the number of the task: `00` is this base, `01` is 3B1, `10` is 3B10. A second file of the same task uses the minutes (`20261223020100`). Never edit the file of another task. Cargo does not notice a new migration file: `touch crates/finance/src/lib.rs` before the tests. Name a table rule `<table>_<subject>_rule`; `_check` collides with the names Postgres gives by itself. A new table has `workspace_id` and `book_id`, the foreign key `(workspace_id, book_id)`, composite foreign keys to what it refers to, and its grant in `backend/app/src/grants.sql` (a test fails without it).

## Tests

- `test_support`: `migrated`, `owner`, `actor`, `member`, `cents`, `insert_book`, `grant`, `insert_catalog` and `Catalog` (`new()` in memory, `stored(&pool, workspace_id)` in Postgres), with `entry(group)` and `card_entry()` as valid starting data. Fakes: `InMemoryBookRepository`, `InMemoryEntryRepository`, `InMemoryFinanceMembers`.
- `test_support::fictional_year`: `FictionalYear::load(&pool)` stores the 135 entries, the books, categories and cards. `entry_id("PJ-074")`, `business.category("Marketing")`, `TODAY` and `OPENING_BALANCES` reach the parts; `expected_table(section, position)` and `reais("1.234,56")` read the expected values from the README, which is never copied into a test. Charges, budgets, debts, loans and assets are inserted by the task that owns them. The settled entries of a card have one payment per invoice.
