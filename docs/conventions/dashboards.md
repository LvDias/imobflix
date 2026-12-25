# Dashboards

`crates/dashboards`, schema `dashboards`. Each person arranges up to 10 dashboards in each account.

- **Only the arrangement is stored:** the cards, their order, size, filters and formulas. Never a number, nor the result of a formula. The ready-made dashboard belongs to the page and is not stored.
- **A dashboard is of one membership.** `member_id` comes from the session, never from the request. The one of a colleague, of another account and an invented one get the same 404, for the owner of the account too.
- Every role may arrange one: it opens nothing. What a card shows is checked at each reading.
- A book, category or stage of another account is stored like an invented one. Only the reading of the card says that there is no access: the saving never tells them apart.
- **A formula cites cards as `{id}`**, only of the same dashboard, and never depends on itself. The browser calculates; the server only checks the size, what is cited and the circles. Each cited card counts as one character of the 1,000. A brace anywhere else is refused, between quotes too.
- A card that this version does not read, stored by a newer one, comes as `unknown`, and the others open.
- `version` guards the saving: 409 when the dashboard changed since the page read it.
- **Not audited,** and titles and formulas, which are free text, never go to the log, the outbox or an error.
- They go in "Baixar meus dados", also the ones of an account that the person left, while they exist.
- The cleanup erases them 60 days after the membership ends: a closed account may come back within 30. `erase-account.sql` erases them at once.
