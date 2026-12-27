# Balance of each account

Area `account_balance` of `crates/finance`, behind `ACCOUNT_BALANCES_ENABLED`. Read `finance-base.md` first; the rules are in `../product/account-balances.md`.

- **Two tables.** `account_balances` has what the person read in the bank at the end of a day, one active row per account and day. `account_moves` has the money moved between two accounts of a book. Neither is an entry, and no report reads them: "Saldo inicial" and "Saldo acumulado" do not know them.
- **The balance is never stored.** `POSITIONS`, in `postgres_account_balance_repository.rs`, takes the newest typed balance and adds what was settled after its day: entries by `entry_date`, invoices by `paid_on` and by the account of the payment, and the movements. An entry of a card has no account, so it never counts twice.
- `changed_after_the_balance!` compares `created_at` and `account_changed_at` of the entry with the `updated_at` of the typed balance. It feeds the count of the list and the reason `changed_before` of the check. The count also has the payments of invoices and the movements, which are no entry and which the check does not list.
- `entries.account_changed_at` is written by `entry_store.rs` alone, when `Entry::account_effect` changes or ends. A new way of writing an entry has to do the same. It keeps only the last change: an old Aguardando settled and undone after the balance still counts as one, and that is accepted.
- **Speed with 100,000 entries** in one account, not measured yet: `cargo test -p finance --release measure_the_balances -- --ignored --nocapture` prints the time of the section and of the check, their plans, and the time of the index of the migration.
- **Checking is a GET and writes nothing.** The candidates are entries of this book only, and go through `EntryDetails` with the hidden transfers, as the list of entries does.
- A new version of a day goes on from the greatest one already used, removed rows included: a screen opened before the removal gets 409.
- Every write holds the book and the accounts with `hold_references`, and builds the audit event first. A movement uses the action `account_move.register`, so sending it twice makes one.
- Removing a book: a movement keeps it (`BOOK_USES`); a typed balance goes with it (`REMOVABLE_WITH_THE_BOOK`).
