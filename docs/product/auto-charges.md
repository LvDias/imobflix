# Charges that enter the book by themselves

**Status, 2026-12-27: approved to build by the product owner, written with its code, waiting for review.** Behind `AUTO_CHARGES_ENABLED`, on in production. It adds to "Recurring charges" of `phase-3.md` (42 to 51), which stays as it is for every charge that nobody marks.

Marks: **[R]** our choice, the most conservative one, for Luan to confirm. † text that Luan has not read yet.

## Goal

A bill that is the same every month is in the book on its due day without anybody typing it. Only the ones the broker marks, one by one, and never as paid: only somebody who saw the money leave says that.

## The hard part: one month, one expense

- The routine creates the expense **as Aguardando**, and the charge stays unpaid. "Registrar pagamento" then settles **that** expense; it does not create a second one.
- The charge keeps the first day from which a due date may still enter (`enters_from`). It moves in the same transaction that creates the expense, under the version of the charge.

## Out of scope

Settling the expense by the line of the statement [R]: it stays with "Registrar pagamento", as the payment of every charge (criterion 14). A bank account in the charge, which it does not have today. An amount that changes by month. A list of what entered. An e-mail that says that something entered.

## Criteria

### Marking

1. A charge has one more choice, "Lançar sozinha no dia do vencimento" †, not ticked in a new charge and in every one that exists. Not ticked, nothing changes.
2. It is for an amount that does not change. A charge always has an amount, required by the form and by the API (422 without it), so what the system cannot know is whether the bill varies: the text beside the choice says to tick it only when the amount is always the same [R].
3. Only a due date from the day of the marking on enters, that day included. A month due before it, late or not, stays as today: it warns, and the person records it. There is no way to ask for the earlier ones.
4. Taking the mark off stops the next ones. What already entered stays. Marked again, it starts from that day, and a month that had already entered does not enter again.
5. Who opens the book marks. The mark goes in the audit of the charge.

### Entering

6. On the due day, from 00:00 in São Paulo and within some minutes, the routine creates one Gasto: date of the due day, name, category, subcategory, form, card and reference amount of the charge of that moment, status Aguardando, origin "charge". It has no bank account, as every payment of a charge.
7. **Once per charge and month**, with two routines at the same time, a restart in the middle, a change of the due day inside the month, the expense undone or the mark taken off and put back. Whoever saves second finds another version and writes nothing.
8. Nothing enters for a month that somebody already registered:
   - by the charge: a payment recorded for that month, or "Pago até" that reaches it;
   - by hand or by the import: an expense of the book, not cancelled, typed or imported, with the same amount and the same card (or none), dated in the month of the due date or up to 10 days before it. The charge then goes on as an unmarked one: it warns until the person records or corrects "Pago até". An equal expense that is another thing only costs that: the month is recorded by hand [R].
9. A server that was stopped on the due day makes up for up to 7 days. After that the month stays as today, so a switch turned on again after months brings nothing old [R].
10. Nothing enters from a charge that is deactivated or ended, or whose category, subcategory or card was removed: the charge goes on warning, and its page already says what is missing. Reactivated, it starts from that day.
11. **On a credit card** the expense goes to the invoice of its date and the charge moves to the next cycle, exactly as "Registrar pagamento" does today, because there is nothing else to pay in the charge: the invoice is what is paid. With an older month still open it does not enter, because that month would be taken as paid; once the person settles it, the rule of 9 counts. An invoice already paid that receives it is pending again (criterion 41 of `phase-3.md`).
12. Nobody did it, so it has no record in the audit, like the other things that the system does alone (F22): the origin and the day of creation in the entry say it. What people do to it later has.

### From there on

13. **Paying:** "Registrar pagamento" of that due date turns that same expense into Efetivado, with the amount, the date, the form and the card of the payment; category, subcategory and note stay as they are in the expense. Everything else of criterion 47 is equal, a second payment included.
14. **Importing a statement:** the line with the same amount up to 10 days away comes as "Parece repetida", not ticked, as today for a charge. The line does not settle it: it says to record the payment in Cobranças †. If the line was imported anyway, the person moves "Pago até", and criterion 15 takes the expense out.
15. **"Pago até":** when a saved charge says that a month is paid, or no longer owes it, the expense of that month that is still Aguardando leaves the book in the same moment, and in the audit of who saved. It is also the way to say "this month there was no bill". The form of the payment says so †.
16. **Undoing the payment** removes the expense, as today, and the charge goes back to that due date. Undone on the due day or later, the month does not enter again, also when it was paid before the due day and had never entered: the person records it. Undone before the due day, it is as if nobody had paid, and the month enters on its day, as the sheet of the charge says [R]. On a card too.
17. **Changing** the amount, the category, the due day or the form counts from the next month on. What already entered keeps its values until it is paid, when the person confirms the amount. New dates alone never take an expense in Aguardando out of the book, because only "Pago até" says that a month is not owed:
    - never paid and without "Pago até", the charge goes on owing from the month of the oldest expense that waits, on the new day;
    - when the new dates have no due date in that month, as from monthly to yearly, or skip it because of the day in "Pago até", it is 409 and nothing changes: "Há um gasto desta cobrança em Aguardando que as novas datas deixariam de fora. Registre o pagamento dele, ou mude “Pago até” se ele não vai ser pago, e depois mude as datas." †
18. **Deactivating** stops the next ones and leaves what entered. **Ending** takes out of the book what entered and nobody paid: an ended charge cannot be paid, so it would wait for ever. The confirmation says so †. Payments stay. An ended charge is not reopened, as today.
19. An expense paired with the one of another book is not changed or removed by 13, 15 and 18: 409, asking to undo the pair first, as in "Desfazer último pagamento".
20. **In Lançamentos** it behaves as every entry of a charge: it counts in the month and in the filter Aguardando, only category, subcategory and note change there, and the rest leads to the charge. It is not settled nor removed there.
21. **Late and notices do not change:** without a card, an expense in Aguardando is not a payment. The charge goes from Avisar to Atrasado, adds to "Em atraso" and is in the e-mail of every day until it is paid. On a card it leaves the notices on the due day, because it moved on.
22. **Closed periods:** the book has none; no month is locked for writing. Only the invoice of a card closes (11).
23. **A person in charge who left** changes nothing here: the charge is of the book, the expense enters and the notices go to the owner (criterion 50). **A closed account**, or one whose owner closed their own login, receives nothing. In a suspended one it enters as always: nobody sees it meanwhile, and the book is complete when the suspension is lifted.

### Off

24. `AUTO_CHARGES_ENABLED` missing or empty is off, and a value that is not `true` or `false` stops the API at startup. Off: `/api/me` has no `auto_charges_enabled`, no screen shows the choice, the API refuses to mark with 422 on `enters_on_due`, and the routine does not run. Turned off after some use, it erases nothing: what entered is still paid, moved and removed by 13, 15 and 18, and the marks count again when it is on, by 9.
25. It counts in individual accounts and in agencies, as the charges do.

## Data

Two columns in `finance.recurring_charges`: `enters_on_due`, false in every row, and `enters_from`, empty until the first marking. Same grants, isolation by account and erasure of the table. No personal data. There is no export of the charges, and the departure of a broker and the merge of customers do not touch the finance. After a return from a backup, what entered since the copy enters again only within 7 days of its due date.

## Known limits

- An expense registered by hand with another amount, or while the routine is saving, is not recognized: the month has two, and "Pago até" takes out the one that entered.
- When the import of an equal expense is undone (`undo-import.md`), that expense is cancelled and no longer keeps the month from entering, by 8 and 9. A "Pago até" moved because of it stays.
- Two charges of the same amount and one expense typed by hand: neither enters in that month.
