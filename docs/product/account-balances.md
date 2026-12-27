# Balance of each account

**Status, 2026-12-27: written with its code, waiting for review.** Behind `ACCOUNT_BALANCES_ENABLED`, off.

Marks: **[R]** our choice, the most conservative one, for Luan to confirm. † text that Luan has not read yet.

## Goal

The broker answers "quanto tenho em cada conta?" and, when the number is not the one of the bank, finds out why.

`phase-3.md` left the balance per account and the transfers between accounts of one book out of the first version, as scope and with no other reason. This file brings only these two. The rest of the finance rules stay as they are.

## The hard part: no second truth

- **Saldo inicial, Saldo acumulado and Fluxo de caixa stay as they are.** They are the result of the book: they start on January 1st, count what has no account and a card purchase on the day it was bought, once paid.
- **The balance of an account starts from what the bank said on a day.** The person types it, and Imobflix adds and takes only what was settled in that account after it.
- Neither is calculated from the other, and neither writes in the other. The balances of the accounts are never added up on the screen [R]: a total beside "Saldo acumulado" would be the second truth. The section says why the two differ.

## Out of scope

Reading the balance from the bank or from the statement file; a balance per card (it has limit and invoice); overdraft limit; accounts in another currency; a chart of the balance; a total of the accounts; editing a movement between accounts (remove and record again); the chat reading any of this.

## Criteria

### The typed balance

1. In a book, for each active account, whoever opens the book types the balance of the bank **at the end of a day**: day (up to today, São Paulo) and amount, which may be negative or zero. In cents, up to R$ 999.999.999,99, never in floating point.
2. One balance per account and day. Typing a day again changes it, with `version`: a stale one is 409 and nothing is saved, and another amount without a version is 422 on the day, because the day may be older than the 12 on the screen; the same content again without a version answers 200 and writes nothing, and with the current one it counts as typed now, which is how the notice of criterion 11 goes out when the amount did not change. Removing asks first. A removed account takes no new balance.
3. The 12 newest typed balances of each account are listed, each with "Alterar".

### The balance now

4. **Balance now** = the newest typed balance, plus what came in, minus what went out of that account **after that day and up to today**:
   - settled entries with that account, on the day of the entry: Receita, Resgate and Aporte come in; Gasto, Investimento and Retirada go out;
   - paid invoices, on the day of the payment and from the account of the payment. **A purchase on a card never counts by itself**: a card is not an account;
   - movements between accounts of the book (criterion 9).
5. Aguardando, Cancelado, removed and future-dated entries do not count. Settling lets the person correct the day (`phase-3.md`, 21), and that is the day that counts.
6. A settled entry without an account counts in no account, and appears when checking (criterion 13).
7. A transfer between two books counts in each book by the entry of that side. Nobody sees the balance, the account or the name of a book they cannot open, and that side says "Transferência com outro livro", as in Lançamentos.
8. Without a typed balance there is no number: "Informe o saldo para começar." † Never zero.

### Between accounts of the same book

9. `phase-3.md`, 31, says that this is not an entry, and it still is not: it changes no total, no result and no cash flow. Without recording it, though, two accounts would never match the bank. So it is a record of its own: from one account to another of the same book, day (up to today) and amount. Both must be active and different. Sent twice, it is one. It can be removed, not changed.
   When the statement of either account is imported afterwards, its line is "Parece repetida" and starts unticked (`phase-3.md`, 73). **Known limit:** with the statements imported first, recording the movement too counts it twice, and the form says not to.
10. A movement with an account removed later stays in the list, with its name.

### What was changed behind a typed balance

11. An entry, a paid invoice or a movement between accounts on or before the day of the typed balance does not change the number, because the balance came from the bank and has it already. If one was recorded, changed or removed **after** the person typed the balance, the account says how many, and saving such a movement says that the number stays. If it is of that same day, and happened after the person looked at the bank, typing the balance again solves it. Only a change of account, amount, day or status of an entry counts, and only of one that is or was Efetivado in an account: a note or a category does not. An entry taken out of that account, or moved to a later day, is not among them: the trace is in Auditoria. **Known limit, accepted:** one that was already Aguardando when the balance was typed, and was settled and then undone after it, still counts as one, although nothing is left to add: typing the balance again puts the notice out.

### Conferir saldo

12. The person says what the bank shows at the end of a day (up to today). It is compared with the newest balance typed **before** that day plus the movement up to it. Without an earlier one, 422 on the day. The answer shows the start, what came in, what went out, the invoices, the movements between accounts, the expected balance and the difference (bank minus Imobflix).
13. With a difference, it lists up to 50 entries that may explain it, with the total count. First, the ones whose amount is exactly the difference:
   - settled in the period **without an account**;
   - **Aguardando** up to that day, in this account or in none;
   - counted in the period with **exactly the amount** left over: it may be repeated, or not have reached the bank;
   - the entries of criterion 11. The invoices and the movements of it are only in the count of the account.
14. **Nothing is created or changed by checking**, and no button creates an entry for the difference. The person opens the entry in Lançamentos, records what is missing there, or saves what the bank says as the new balance, which is criterion 1 and says that the difference stays unexplained.

### Around

15. Access is that of the book: 403 without finance access, 404 for a book or account the person cannot open. The chat does not read these routes.
16. Audit, in the finance records that only the Titular reads: balance typed, changed and removed; movement recorded and removed. Checking is not recorded: it writes nothing.
17. An empty book with typed balances can still be removed; one with a movement between accounts cannot, as with any record.
18. **Export:** as the rest of finance, not in "Baixar meus dados". **Account closed and erased:** both tables go with the finance of the account. **Somebody who leaves the team:** nothing is personal in them; they stay with the account. **Restore from the backup, both ways:** what was typed after the backup is lost, as the entries are; type the balance again.
19. With `ACCOUNT_BALANCES_ENABLED` off: `/api/me` has no `account_balances_enabled`, nothing new shows and the routes answer 404. Turned off after some use, it erases nothing. The movements recorded still keep the book from being removed.

## Screen

Section "Saldo das contas" † in Ajustes, and a link to it in Resumo. Details and texts in `screens/phase-3-settings.md`.
