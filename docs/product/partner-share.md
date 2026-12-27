# The partner's share of a commission

When two brokers sell together, the commission is split. The broker records in the commission who the partner is and how much is theirs, so the finance shows what is really the broker's and what still has to be passed on. Part of `phase-3.md`; the screen is in `screens/phase-3-commissions.md`.

## What it is not

- **Only a record.** It pays nobody, tells nobody, gives the partner no account and lists no broker to anybody else.
- **Only between brokers.** The partner has a CRECI, and it is asked for. Paying a person without one waits for an answer of the council, so no other kind of person is offered.
- **No tax is calculated.** The system does not know what each one owes: a tax goes on being an entry that the person types.
- One partner for each commission. A sale split between three waits until somebody asks for it.

## The rule of the numbers

**The whole commission is income, and the share is one expense of the same book.** So every total that already comes from the entries shows the broker's own part by itself, and nothing is counted twice.

A commission of R$ 10.000,00, with 40% for the partner:

| | Receita | Gasto | Resultado |
|---|---|---|---|
| Before the share is recorded | 10.000,00 | 0,00 | 10.000,00 |
| Share recorded, "A repassar" | 10.000,00 | 4.000,00, waiting | 6.000,00 |
| "Repassado" | 10.000,00 | 4.000,00, settled | 6.000,00 |

- **Received** is the whole amount that came in, because that is what the statement of the bank shows. **Mine** is the commission less the share: R$ 6.000,00.
- **Summary, cash flow and dashboards** need no new rule: the share waits in the month of its planned date, and counts as settled in the month it was passed on, as any expense does.
- **Goals:** the share counts in the goal of the category chosen for it. It also counts in the average of expenses that suggests the reserve, as every expense does.
- **The count "1 de 3 recebidas"** and "Já recebido" go on being only about what comes in.
- **Percentage:** of the commission confirmed, up to 4 decimal places, and half a cent goes up. 33,3333% of R$ 10.000,00 is R$ 3.333,33, and the broker keeps R$ 6.666,67: the two always add up to the commission.
- **The partner was paid directly by the client:** that money never came in. The broker confirms only their own amount and records no share. The screen says so.

Not chosen: taking the share out of the income (the statement would not match, and what is still to be passed on would be nowhere) and keeping a second amount beside the entries (each total would need to know which of the two to use).

## Criteria

1. In a confirmed commission, who opens its book records a partner: name, number of the CRECI, state of the CRECI, category of expense, planned date, and the share as a percentage or an amount. All are needed.
2. The share is at least 1 cent and never above the amount confirmed. A percentage is above 0 and up to 100. A share of the whole commission is accepted.
3. The share is exact to the cent, and the share and what is the broker's add up to the commission.
4. Recording it creates one waiting expense in the book of the commission, with the name of the property and never the name of the partner.
5. The commission shows the partner, what is theirs, what is the broker's, always of the amount confirmed (the screen says so when what came in was different), and "A repassar" with the planned date or "Repassado" with the day.
6. "Marcar como repassado" asks for the day, and for the account when the book has any, and settles the expense. It can be undone, and then the expense waits again, on the day it was planned for and without the account.
7. While it is "A repassar", all of it can be changed, and the partner can be removed: the expense leaves the book. Once passed on, both ask to undo that first.
8. In Lançamentos the expense shows where it comes from, with a link to Confirmadas that also names Pendências, or to Encerradas when the reopening cancelled it. Only its category, subcategory and note change there: the amount, the date, the account and the situation change in the commission.
9. A commission without a partner, also every one recorded before, keeps the same entries and the same numbers.
10. When the deal is reopened: with nothing received and nothing passed on, the share is cancelled with the installments. With something passed on, or received, nothing changes and the commission goes to Pendências, which says the reason.
11. In Pendências, and after it is resolved, the share can still be changed, passed on, undone or removed. While something received or passed on of it is still in the book, the next commission of the same deal warns about it. In a commission that the reopening closed, the partner can only be removed.
12. Only who opens the book sees or changes any of it. For the others it answers 404, as the commission does.
13. Two people changing at once: the second gets 409, sees the commission as it is now, and nothing is half saved. Who lost an answer and tries again gets a success, and nothing is recorded twice.
14. The audit says who recorded, changed, passed on, undid or removed, with the amounts. Of the partner it says only which data changed, never the name nor the CRECI.
15. A line of a statement with the amount of a share still to be passed on, up to 60 days from its date, is shown as a possible repetition and points to the commission. The import does not settle it.
16. Removing the partner erases their name and CRECI. Erasing the account erases them too. After a restore, a partner removed after the backup is listed to be removed again, and one whose name, CRECI or state changed, to be corrected again.

## Known limit

**A share whose passing on was undone gives no warning in the next commission of the deal.** The deal is reopened after the share was passed on, with nothing received, and the commission goes to Pendências and is resolved there. If the passing on is then undone and the deal is closed again, the old share is still planned in the book, and the new commission does not warn about it: the warning (`deals_with_issue`) only looks at entries already received or passed on. Dividing the new one too leaves two planned expenses for the same partner. The way out is to remove the partner from the resolved commission.
