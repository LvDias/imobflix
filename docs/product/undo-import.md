# Undoing a whole statement import

**Status, 2026-12-27: approved to build by the product owner, written with its code, waiting for review.** Behind `UNDO_IMPORT_ENABLED`, on in production.

Marks: **[R]** our choice, the most conservative one, for Luan to confirm. † text that Luan has not read yet.

## Goal

Whoever imported the wrong file, or into the wrong account, undoes it at once and not entry by entry, and sees before it what leaves. `phase-3.md` left this for later. Its rules for the import (69 to 77) stay as they are, except for the one line of rule 72 that is in criterion 8.

## Out of scope

Undoing a part of an import; undoing what was undone (the same file is imported again); undoing imports from before this version; undoing any other action of Financeiro.

## Criteria

### The import kept as a group

1. Each import confirmed from this version on is kept as a group: its account, its moment, the entries it created and the ones it only settled, with the version in which it left each one. Of an entry that it settled, also the date, the amount and the account from before, and the line of an earlier import that it came from, if any.
2. **It is recorded with the switch off too** [R]. It costs two writes in the transaction of the confirmation, and without it whatever was imported before turning the switch on could never be undone. Nothing of the file is kept that the entries do not have.
3. An import from before has no group, and none is made up for it: which entries came from the same file is not stored anywhere. The screen says so, and says what to do instead.

### Before undoing

4. "Importar extrato" lists the imports of the book, newest first, 20 a page: account, day and time, how many entries it created and settled, and whether it was undone.
5. "Desfazer importação" † first shows what will happen, entry by entry: the ones that go to Cancelado, and the ones that go back to Aguardando, with the date, the amount and the account that each one gets back. Nothing changes until the person confirms there.

### Undoing

6. What the import created becomes **Cancelado**, as a person does in Lançamentos: it stays in the list, crossed out, leaves every total, and is neither removed nor erased. What it only settled goes back to **Aguardando** with the date, the amount and the account from before. The category, the text and the note were never changed by the import, and stay.
7. **All or nothing.** Nothing is undone when any entry of the import, since then:
   - was changed in anything, its situation and its category included, also when it was changed back (`changed`);
   - was removed (`removed`);
   - was linked to a transfer or paired with one of another book (`in_transfer`);
   - is an installment of a commission that changed: its deal was reopened, or its share with a partner was recorded, changed, passed on or taken out (`commission_changed`) [R].

   The screen names each one and says why. A transfer with a book that the person cannot open shows only "Transferência com outro livro", as everywhere. There is no way to force it: the others are corrected in Lançamentos.
8. **The same file can be imported again.** An undone line is no longer Já importada, and comes as Nova: whoever undid the whole import said that it was a mistake, and not that the money did not come. An entry cancelled alone, by hand, still keeps its line as Já importada (rule 72). An entry that an earlier import had brought gets the line of that import back, so that line is recognized as it was before.
9. **Two people at once, or a double tap:** the import is undone once, and both get the same answer. Whoever changes an entry at that moment either comes first, and nothing is undone, or gets the usual 409. A confirmation of the same file that is waiting is refused and compared again.
10. Once undone, it stays in the list as "Desfeita" †, with the day.

### What depends on the entries

11. Every number follows the entries, because none is stored: totals, cash flow, goals, reserve and the balance of each account. When a balance was typed after the import, "Saldo das contas" counts these entries among the changed ones, as for any change (`account-balances.md`, 11).
12. **There is no closing of a period in Imobflix,** so none stops the undoing. If one is created, an entry of a closed period has to become one more reason of criterion 7.
13. A commission stays confirmed, and its installment waits again, with the expected amount. The fee of a rental that a line settled waits again too; its review in "Taxas de aluguel" does not change, as for any change in Lançamentos.

### Who, and the trace

14. Whoever opens the book may undo, also an import of another person [R]: the same person can already cancel each of those entries. Without access to the book it is 404, and without Financeiro, 403. The chat with Claude cannot read this nor do it.
15. Auditoria has one record for each entry, with what changed, and one for the import, with who undid it. The list does not say who imported: Auditoria does.

### The switch and the data

16. `UNDO_IMPORT_ENABLED`: missing or empty is off, and a value that is not `true` or `false` stops the API at startup. Off: `/api/me` has no `undo_import_enabled`, the screen shows nothing new and the routes answer 404. Turned off after some use, it erases nothing.
17. The group has only ids, days, amounts and the identifier that the bank gave to a line, never a name nor who imported. It is kept with the entries, is erased with the account (`erase-account.sql`), and is of no customer, so exporting, erasing or merging one, and the departure of a broker, do not touch it.

## Known limits

- An entry changed after the import stops the whole undoing for ever, even for one word of its note.
- The cancelled entries still keep their book from being removed, and the group and the risk of their category from being changed, as any cancelled entry does. They do not keep their account nor their category from being removed.
- After the undoing, a repeated request of the first confirmation, from a tab that never got its answer, still says that the extract was imported.
- A charge that enters by itself (`auto-charges.md`) and that waited because the bill was imported may enter after the undoing, while its due date is of the last 7 days. The same file then brings that line as "Parece repetida", and not as Nova. If the person had moved "Pago até" because of the import, the undoing does not move it back.
- A rental fee answered with "Já está no Financeiro" keeps no link to the income that the person had in mind. Undoing the import cancels that income, and the fee stays confirmed with no entry. Nothing can find it, so with the rental fees on the sheet always says it, and says to use "Restaurar" in "Taxas de aluguel".
- Undoing 5.000 entries makes the book wait: not measured.
