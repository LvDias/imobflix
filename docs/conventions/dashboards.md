# Dashboards

`crates/dashboards`, schema `dashboards`. Each person arranges up to 10 dashboards in each account.

- **Only the arrangement is stored:** the cards, their order, size, filters and formulas. Never a number, nor the result of a formula. The ready-made dashboard belongs to the page and is not stored.
- **A dashboard is of one membership.** `member_id` comes from the session, never from the request. The one of a colleague, of another account and an invented one get the same 404, for the owner of the account too.
- Every role may arrange one: it opens nothing. What a card shows is checked at each reading.
- A book, category or stage of another account is stored like an invented one. Only the reading of the card says that there is no access: the saving never tells them apart.
- **A formula cites cards as `{id}`**, only of the same dashboard, and never depends on itself. The browser calculates; the server only checks the size, what is cited and the circles. Each cited card counts as one character of the 1,000. A brace anywhere else is refused, between quotes too.
- **The numbers come from `POST /api/dashboard-numbers`,** which stores nothing and serves a stored dashboard, the ready-made one and one being arranged. `dashboard_numbers.rs` in the app asks each module, with the calculation and the access of the screen that the number comes from: never a copy of the rule. A new source asks for the permission of its screen before the scope, because in an individual account the scope alone opens everything.
- Each card is answered by itself: `ok`, `no_access` or `failed`. `no_access` is the same for a lost, foreign or invented book or category, for the role and for a part that is off (`PROPERTIES_ENABLED`, `RENTAL_MONTHS_ENABLED`). The reason of a `failed` is only in the log.
- **A reading has its own limits:** 3 connections apart from the ones of the other screens, 3 seconds for each query, 2 to get a connection and 8 for the reading, which never takes longer: what is left is `failed`. The session and the limit of readings are checked before it, outside these times. One reading at a time and 60 a minute for each person. Up to 24 cards, 5 books and 1,000 rows in a card, and the total is of all the rows.
- Deals sum `value_cents`, the value of the deal and never the fee. A total and a row with deals and no value at all are null; without deals they are zero. Customers count once, by the source of the record. `undated` has the lost deals of before the day of the loss was kept, which a period leaves out.
- Properties count only what the person may see whole, and `counted` says which: `account`, `agency` or `captured`. So in an agency the assistant, who opens the list, does not read these numbers; in an individual account they do. By status every one counts; in the others, the available and the reserved, as the list opens.
- Of the rentals, only what is to be received is of the month. What is late, to be transferred and the fee are of every month, and come without dates.
- Limit: the reading at a time is counted in the memory of one API. With two of them, each counts its own.
- By month, a month after the one of today (São Paulo) in which nothing that the measure counts is recorded is null, so that an average or a smallest value does not count it. What is recorded with a date to come keeps its value, also a result of zero. What is only pending counts only in a card with `with_pending`. A month before the first record is null too: in the Financeiro, the first of the whole book, whatever the measure and also when pending; in deals and customers, the first of the same source that the person sees. Between that one and the month of today, an empty month is zero. With no record at all, every month until today is zero.
- `total` null means that there is no value yet, never zero. Column and group names are one word, because a formula writes them as `[Título].Receitas`.
- A card that this version does not read, stored by a newer one, comes as `unknown`, and the others open.
- `version` guards the saving: 409 when the dashboard changed since the page read it.
- **Not audited,** and titles and formulas, which are free text, never go to the log, the outbox or an error.
- Limit: the title of a card, a category and a stage are free text. The anonymization of a customer does not reach a name written there, and the file of a card takes them as they were written.
- They go in "Baixar meus dados", where a formula names the cards by their titles, also the ones of an account that the person left, while they exist.
- The cleanup erases them 60 days after the membership ends: a closed account may come back within 30. `erase-account.sql` erases them at once.
