# ADR 0003: One transaction for the departure of a broker

- **Status:** Accepted by the Maestro, Luan may revisit. Accepted by `security-qa` with adjustments, written below
- **Date:** 2026-12-23
- **Phase:** 4 (agencies, T6)
- **Spec:** `docs/product/accounts-and-team.md`, criteria 38 and 56

## Context

A module never depends on another, and a write that crosses modules goes through an event (`docs/conventions/backend-architecture.md`). The departure crosses two:

- `auth` ends the membership;
- `customers` hides the customers who leave, freezes the list of what goes, ends every assignment of the broker and cancels their open requests.

Criterion 38 asks for all of it in the same transaction.

## Decision

The departure, and only the departure, writes in `auth` and `customers` in one Postgres transaction.

- An adapter in `app` opens the transaction and calls one function of each module. Neither module knows the other, and each writes only in its own schema.
- **Lock of the membership:** an advisory lock of the transaction, by the id of the membership. The departure takes it alone; the other writes share it, so they do not wait for each other.
- **Order, for every write in an agency:** The memberships first, each by id. After them the order of today does not change: the customers by id, then their deals and requests, as the code of T5 does. In every write, the stage comes between the customers and the deals. The departure skips the stages: the kind of a stage never changes, and the lock of each deal holds the stage it is in. So the cards of the others move during a departure. It may skip them because nobody waits for a stage while holding a deal, and nobody locks two deals out of the order of their ids: who moves a card and has to spread the others locks them all, with the one that moves, in one command. A new write must keep both. **The rows of `auth.members` come last,** the one who leaves with every owner and admin, by id: who answers about a closed deal holds the customer and then the members. After them, only the pending invitations sent by the one who leaves, which are cancelled: who sends an invitation also holds the membership first. The role and the permission are checked under that lock, and so is that an open question still has somebody to answer it. Before any lock, the departure already refuses who is neither the one who leaves nor an owner or admin. **The second step of who confirms is the very last lock,** `auth.two_factors`, taken when the code is spent: a code serves only if the whole departure is committed. The password and the second step are read again there, because they were checked before the locks. The e-mails of the day are written before it, and their foreign key shares the rows in `auth.users` of the people who are told: nothing may hold a person and then wait for a lock of the departure. After the second step only the record of a used recovery code shares one more row there, the one of who confirms. **Each wait for a lock lasts 5 seconds at most** (`lock_timeout`), and then nothing changes. A write that only learns the membership from the record reads it without a lock, takes the locks in order, reads again, and answers 409 when it changed.
- **After the deals come the properties** (ADR 0004): in one statement by id, the ones the broker captures, of both sides and also removed, and the ones of the customers already held. They come before the rows of `auth.members`. For an agency without properties it is one more query.
- **Who takes it:** every write of an agency, for who makes it and for each member who receives something: a registration, the person in charge of a customer, a deal or a follow-up, an accepted request, a merge, which inherits who brought and who attends. A test lists the routes, so a new one without a case fails.
- **A change of role, or of the access to finance, in an agency takes the membership alone too,** before any row, and shares the one of who changes it: the writes of the person under way end first. The next writes of a property read the new role after the lock; the ones of customers still use the role read when the request came in. With the locks held it reads again what who asks may do, so two admins who change each other do not both count, and it also reads the properties: who still captures a property of their own does not take a role that captures none. It writes nothing outside `auth`.
- **The membership is checked again after the lock,** in the same transaction, because the `Actor` was read before it. `customers` does not read the schema of `auth`: the departure writes its own row in `customers.departures` in this transaction, and a membership with that row has ended. Who comes back has a new membership.
- **The departure is the only way to end a membership of an agency,** of a broker or of an admin, with a test. Another way, without that row, would leave the check blind.
- **The routine that applies erasures has no membership and does not take this lock.** It already locks the customer and reads the request again after it. A test runs it at the same instant as the departure.
- The copy to the individual account stays out of it. It runs afterwards and can be repeated.

## Why an event does not serve

An event is delivered after the commit, usually in seconds, and up to hours later when it fails and is tried again. Either order leaves a gap:

- **Membership first:** the broker has no access, and the agency can still open, export, change or strip the customers who are leaving. What arrives is no longer what the broker saw before confirming.
- **Customers first:** if the end of the membership fails, the customers are hidden from an agency whose broker never left.

A compensation does not repair the first case: an export cannot be undone.

## Consequences

- This is **not a precedent.** Any other write that crosses modules goes through an event. Another exception needs its own ADR.
- Both schemas must stay in the same database while this holds.
- The transaction grows with the number of customers. It was measured with 5,000, and the decision stays. **Measured on 2026-12-24**, through `POST /api/member-departures/start` at `cd118d08`: release build, invented data, a broker with 5,000 customers and 2,000 deals, Postgres 18.7 on the same machine (Xeon at 2.1 GHz, 15 GB). The files were only rows.

  | | 4 cores, 4 runs | 2 cores, 3 runs |
  |---|---|---|
  | Whole request, median and worst | 2.3 s, 2.4 s | 2.1 s, 2.2 s |
  | Locks held, median and worst | 2.2 s, 2.3 s | 2.0 s, 2.1 s |
  | Moving the card of another broker during it, worst | 0.06 s | 0.06 s |
  | Editing the customer of another broker during it, worst | 0.07 s | 0.07 s |

  With 500 customers and 200 deals the request takes 0.4 s. Who edits a customer of the one who leaves waits for the end and gets 409. The memory of the process grew by 27 MB. The departure makes 676 commands, and only the open erasure requests still add to them: three for each one, 200 in this measure. Since the rentals keep the data, a request past its term and without a date also adds one reading of the rentals for each customer, which was not in this measure.
- **The properties, measured alone on 2026-12-25:** only the statements, in Postgres 18.7, with invented data and without the API. An agency with 10,000 properties, 3,000 rentals and 216,000 records of their months; a broker with 5,000 customers and 500 properties; and another account of the same size beside it. The one lock of the properties took 20 to 24 ms for 975 properties, the list of what the broker captures 19 to 29 ms, and the two updates of the 500 properties 11 ms. No statement runs once for each property.
- **The whole request with properties, measured on 2026-12-25**, through the same route at `3f74ff02d`: release build, invented data, on a GitHub runner, so the numbers compare with each other and not with the table above. The agency has 20 times the properties of who leaves, with owners, authorizations, rentals and a year of their months. Half of the properties of the broker leave and half stay with the agency.

  | | No properties, 3 runs | 500 properties, 4 runs | Common broker, 3 runs |
  |---|---|---|---|
  | Customers, deals, properties | 5,000, 2,000, 0 | 5,000, 2,000, 500 | 500, 200, 50 |
  | Whole request | 1.1 to 1.2 s | 1.1 to 1.5 s | 0.2 s |
  | Locks held | 1.05 to 1.21 s | 1.10 to 1.44 s | 0.14 to 0.27 s |
  | Moving a card or editing a customer of another broker during it, worst | 0.26 s | 0.29 s | 0.11 s |

  Not in this measure: a property that waits because a deal holds one of its people, and the one command that cancels the open requests to change the side of a property, which came later.
- The routine that copies the packages runs outside the transaction. It took 67 to 79 s for the 4,540 customers who left at once, without copying files.
- **The limit accepted is 5 s.** A change that adds a command for each customer or deal is measured again. Before those were joined and the stages left unlocked, the same departure took 6.0 s and stopped every card of the agency.
- Tests hold the lock on purpose and run the departure against a registration, an edit, a file being sent, an export, a merge and an accepted request.
