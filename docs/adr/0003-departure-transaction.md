# ADR 0003: One transaction for the departure of a broker

- **Status:** Accepted by the Maestro, Luan may revisit. The reading of the T6 plan by `security-qa` is pending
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
- Order of the locks: the membership, then the customers, then their deals, each by id.
- Writes that give a customer or a deal to a member take the same lock of that membership, and are refused when it has ended.
- The copy to the individual account stays out of it. It runs afterwards and can be repeated.

## Why an event does not serve

An event is delivered after the commit, usually in seconds, and up to hours later when it fails and is tried again. Either order leaves a gap:

- **Membership first:** the broker has no access, and the agency can still open, export, change or strip the customers who are leaving. What arrives is no longer what the broker saw before confirming.
- **Customers first:** if the end of the membership fails, the customers are hidden from an agency whose broker never left.

A compensation does not repair the first case: an export cannot be undone.

## Consequences

- This is **not a precedent.** Any other write that crosses modules goes through an event. Another exception needs its own ADR.
- Both schemas must stay in the same database while this holds.
- The transaction grows with the number of customers. It is measured with 5,000 before T6b is closed; if it holds the locks for too long, this decision is reviewed.
- Tests hold the lock on purpose and run the departure against a registration, an edit, a file being sent, an export, a merge and an accepted request.
