# The month of a rental: P4c

**Status, 2026-12-25: proposal, only the rules. Nothing here is approved to build.** It details P4c of `properties.md` and follows the rules of P4a there, criteria 64 and 83 to 88: what is not said here is as there. Luan answers the three questions at the end, `security-qa` reads it, and the first slice may then be planned. Track: Full (migrations, isolation, money of third parties, and later a second module).

Goal: the broker who manages rentals knows, on any day, who did not pay, what has to be passed on to each owner, and what the fee of the month is.

**Imobflix moves no money and issues no boleto.** It keeps what the person says that happened. Every "Recebido" and "Repassado" is a note of a payment made somewhere else, and the screen says so.

Marks, as in `properties.md`: **[L]** said by Luan. **[R]** our recommendation. **[M]** left to the Maestro, reversible. **[Qn]** follows question n. **[confirmar]** legal or accounting reading. **†** a text of the screen that waits for review. "P 64" is criterion 64 of `properties.md`.

## The two ways of the money [L]

P4a already keeps, in each managed rental, who receives the rent (`rent_receiver`). It decides everything here:

| | "Passa pela minha conta" | "O inquilino paga direto ao proprietário" |
|---|---|---|
| The tenant pays | the broker, who records "Recebido" | the owner, and the broker records "Pago ao proprietário" † when told |
| The fee | is kept from what was received | is paid by the owner, and recorded as "Taxa recebida" † |
| Transfer to the owner | yes, with a day | none, and nothing about it appears |
| Late rent | the broker sees it | the broker has to ask: "Confirme com o proprietário se o aluguel foi pago." † |

## What P4a keeps, and what is missing

Used as they are: rent and its adjustments with their dates, condominium, IPTU, due day, start, end and ending, who receives, fee (amount, or percentage with its base), day of the transfer, brokerage, landlords and tenants.

**Two things are not in the contract yet, and nobody can guess them:**

- **which month each due date charges:** the one that ended or the one that is running (4);
- **whether condominium and IPTU come with the rent,** or the tenant pays them somewhere else (9).

They are asked once, when the control of the month is turned on, and belong to it, not to P4a.

## Words

| Here | On screen | What it is |
|---|---|---|
| Month | "Mês" | the calendar month in which the property was used: "janeiro de 2027" |
| Charge of the month | "Aluguel de janeiro" † | what the tenant owes for it, with one due date |
| Receipt | "Recebido" | a payment of the tenant, whole or in part |
| Late charges | "Multa e juros" | what the tenant pays more because of the delay |
| Transfer | "Repasse" | what goes to the owner |
| Deduction | "Desconto do repasse" † | what the broker takes out of it, besides the fee |

Never "cobrança", which in Imobflix is the recurring charge of Financeiro, nor "boleto".

## Slices

| | What | Useful alone because | Depends on |
|---|---|---|---|
| **P4c1** | the months, what was received, late rents, transfer, fee, page of the month, notices | nobody forgets a late rent or a transfer | P4a, Q1 to Q3 |
| **P4c2** | the fee goes to Financeiro through a review | the fee is not typed twice, and the rent of others never becomes income | P4c1 |
| **P4c3** | late charges calculated; statement of the owner and receipt of the tenant | the broker stops doing it in a spreadsheet | P4c1, legal review |
| **Later** | see "Left for later" | | |

**P4c1 is the smallest one that works in real life.** Receipts without the transfer leave the broker with the money of others and no account of it; and only for the rents that pass through them, half of the rentals would be out.

Journey of P4c1: turn on the control in a rental that started on 16 January, see January with its part of the rent, record it received in two payments, record the transfer, see February late in the page of the month and on Início, and record it too.

## P4c1. The months

### Access

1. Same module and schema, `properties`, only in an individual account until P3. **Reading a month needs `customer:document`; recording needs `customer:document` and `property:write`,** as P 64. So the assistant and Finance see and change nothing here. Whoever has only `property:read` gets nothing of it, not even that the control is on. Account B gets 404 by id and nothing in lists, sums and notices.
2. **`RENTAL_MONTHS_ENABLED`** [M], missing or invalid is off, and only counts with `PROPERTIES_ENABLED`. Off: the routes answer 404, and the rental is the one of P4a. What was stored is still erased, exported and restored by the rules below.

### Turning it on

3. **"Controlar o mês a mês"** † is turned on by hand in each rental with "Você administra este aluguel?" at yes. It never starts alone, and asks **from which month,** proposing the current one: a rental of two years registered today must not show 24 late months. The first month can be brought forward or back while nothing was recorded in a month that would leave. Not offered for temporada, whose rent is usually paid at once **[confirmar]**.
4. **Which month the due date charges,** required and without a suggested answer: "O mês que terminou" † or "O próprio mês" †. With the first, January is due in February. It decides the first and the last charge. Demanding the rent in advance is restricted by law (Law 8.245/1991, arts. 20 and 42), so the second one says "A lei só permite cobrar adiantado em alguns casos. Confira o contrato." † and does not block. **[confirmar]**
5. **Due date:** the due day of the contract, or the last day of a shorter month. For the first month, never before the start of the rental. One on a Saturday or Sunday is only late after the Monday; Imobflix does not know holidays, and says so in the help. **[confirmar]**

### The amount of a month

6. **Rent of the month = the sum of the rent of each day ÷ the days of that month,** rounded once to the cent, half up. A whole month is always the whole rent. One rule serves the four cases:
   - **month of entry:** counted from the start, that day included;
   - **month of leaving:** until the last day in force, included;
   - **month of an adjustment:** the old rent until the day before it, the new one from that day on;
   - whole month: the rent.

   It is by the days of the month, and not over 30 as the penalty of P 86, so that a whole month never differs from the rent. **[confirmar]** It is a proposal: the person may change it (8).
7. **Nothing is created by a routine.** The months until today, and the next one, are calculated from the contract each time they are read. A month is stored when something is recorded in it, **and from then on its amounts and the way of the money do not change alone.** If the contract changes after it (adjustment with a past date, "Corrigir", "Encerrar", undoing), the month says "Pelo contrato, este mês seria R$ 2.620,50." † with "Usar este valor" †.
8. **"Mudar valores do mês"** †: rent, condominium, IPTU and fee of that month only, for a discount agreed, a repair paid by the tenant or an IPTU that is not equal every month. The history keeps old and new. It never changes the contract. The fee may not pass the rent of the month (422).
9. **Condominium and IPTU,** each one with a choice of its own, required when the contract has the amount: "O inquilino paga direto" †, and it is not in the month; or "Vem com o aluguel" †, and it is part of what the tenant owes, with the same proportion of 6. If the broker then pays the bill, it is a deduction of the transfer (17). [Q1]
10. **"Dispensar o mês"** †: nothing is owed, as in a grace period or a debt that was given up. It asks for a confirmation, stays in the list and may be undone. Refused with a receipt recorded.
11. After the ending, there are no months after the last day. One already paid in advance shows what is left over: "Pago a mais: R$ 1.428,57." † Imobflix does not say what to do with it. Months not paid stay open, with their notices.

### Received, in part, late

12. **"Registrar recebimento"** †: day, today or earlier, and amount, proposed as what is missing. A month accepts several. Beside the amount, "Multa e juros" (optional), counted apart: they never pay the rent of the month. What is above the amount missing is refused (422): "Passa do que falta neste mês. Se houver multa e juros, informe ao lado." †
13. **The situation is calculated, never stored:**

    | Situation | When |
    |---|---|
    | "A vencer" | nothing missing yet, until the due date (5) |
    | "Em atraso" | after it, with anything missing; it says for how many days, counted from the due date |
    | "Pago" | receipts, without late charges, equal to the month |
    | "Dispensado" | 10 |

    **"Pago em parte" is not a situation:** it is said beside one of the first two, "Faltam R$ 1.000,00" †, so that a late rest never looks solved.
14. **A record is not edited:** "Remover registro" † asks for a confirmation and the person records it again. The history keeps day, amount, author and that it was removed. The same for transfers and fees.
15. **Late charges in this slice are typed.** The screen does not calculate nor suggest any. The calculation is P4c3 (28).

### The fee and the transfer

16. **Fee of the month,** from the contract: the fixed amount, or the percentage over the base of P 64 calculated with the amounts of this month. The base does not depend on who pays condominium and IPTU. A fixed fee is whole in the first and last months. **The part already earned follows what the tenant paid:** fee × received ÷ amount of the month, to the cent, and the payment that completes the month takes the rest. Late charges have no fee and go to the owner. [Q2]
17. **"A repassar"** † = received + late charges − part of the fee − deductions − already transferred. A deduction has an amount and one of these kinds, without free text: "Condomínio", "IPTU", "Conserto", "Corretagem da locação", "Outro". The brokerage is offered from the contract, and only once.
18. **Day of the transfer:** the first day of transfer of the contract on or after the due date. Received after it, the transfer is expected on the day of the receipt. Without a day in the contract, "A repassar" shows with no date and no notice.
19. **"Registrar repasse"** †: day, today or earlier, amount, proposed as what is missing, and to whom. Transferring more than what was received asks for a confirmation of its own, `confirms_advance`: "Você ainda não recebeu este valor. Vai ficar como adiantado." † Then the month shows "Você adiantou R$ 2.250,00." † until the tenant pays. [Q3]
20. **Several landlords:** each transfer goes to one of them, chosen in it. With only one landlord, already chosen. The month shows how much each one received; it does not say how much is of each, because P4a does not keep the shares. Dividing by percentage is for later (rule in "Left for later").
21. **The tenant pays the owner directly:** 12 to 15 are the same, with "Pago ao proprietário". There is no transfer and no deduction. The part of the fee already earned is "Taxa a receber" †, and "Registrar taxa" † records day and amount, whole or in part. No notice, because the contract has no day for it.
22. **Changing who receives,** in "Corrigir": months with something recorded keep the way they had. With "Você administra este aluguel?" back to no, the recorded months stay, only to read, and there are no new ones nor notices.

### Where it shows

23. **On the rental,** "Meses" †, newest first: month, due date, amount, situation, and what is missing to receive and to transfer. The last three are open; "Ver todos".
24. **"Aluguéis do mês"** †, a page of Imóveis: every controlled rental in one month, with the filters "Em atraso", "A repassar" and "Todos", and three sums at the top: "A receber", "Em atraso" and, only for the first way, **"De proprietários com você"** †, the money received and not transferred yet of all months. Paginated. Property code and title, never the name of the parties in the list, in a URL, in a tab title or in a toast.
25. **Início:** "Aluguéis em atraso" † and "Repasses para fazer" † (from the day of 18 on), the first 5 of each and the number. They leave when it is recorded or dismissed. Failing or loading shows nothing. No e-mail, and nothing is sent to the tenant nor to the owner.

### Financeiro, in this slice

26. **P4c1 creates no entry.** The control says, once, where it is turned on: "O aluguel que passa pela sua conta não é receita sua. No Financeiro, lance só a sua taxa." † So nothing can be counted twice by Imobflix.

## P4c2. The fee in Financeiro

27. **Only the fee, and the brokerage when it was deducted, go to Financeiro, never the rent, the condominium, the late charges nor the transfer.** They wait in a review, as the commission of a deal: the person chooses book, category, account and day, confirms or discards.
    - **One review per record:** the receipt that earned the fee (first way), or the record "Taxa recebida" (second way). The key is unique, so an event delivered twice, or a second click, creates one entry.
    - The event has ids, date and amount, and never the name of tenant or owner. The text of the entry is "Taxa de administração, IM-0042, janeiro de 2027". †
    - Removing the receipt cancels a review not answered. One already confirmed becomes a pending issue, as a commission of a reopened deal, and no entry disappears alone.
    - **With the statement of the bank imported,** the rent that came in and the transfer that went out are left unticked, and the fee was already confirmed: 2.500,00 in and 2.250,00 out are the 250,00 of the entry. The import says, when the account has rentals of the first way: "Aluguel de inquilino e repasse não são seus: deixe desmarcados." † In the second way, the fee comes in alone and the import marks it as similar to the entry.
    - The one who sees the review follows Financeiro (`finance:access` and the book), and it shows the property only by its code.
    - A fee already typed by hand: "Já está no Financeiro" † closes the review without an entry.

## P4c3. Late charges, statement and receipt

28. **Calculated late charges:** two optional fields of the control, "Multa por atraso (%)" † and "Juros ao mês (%)" †, without a suggested number. Penalty: once, over what was missing at the due date. Interest: simple, over what is missing, by day, a month being 30 days, from the due date to the day of the payment. Never over each other. It is **a calculation, not a charge:** the person may change or give it up. No monetary correction. **[confirmar]**
29. **Statement of the owner and receipt of the tenant** in PDF, by month, each one with its own data only: the statement does not have the record of the tenant, and the receipt does not have the fee. The law asks for a receipt that says each amount (art. 22, VI). Nothing is sent by Imobflix. **[confirmar]**

## What erases, exports, joins and comes back

30. **Anonymizing.** The months follow their rental: while it holds a party (in force, or 5 years from the end, P 88), they are held too, and an open debt adds nothing to that period **[confirmar]**. After it, amounts and dates stay and **the transfers and fees lose to whom and from whom they were.** No field here has free text. A landlord who left the contract by "Corrigir" and has a transfer recorded is held as the ones of the contract are. **[confirmar]** The test that looks at every table of `properties` fails until the new ones are decided (ADR 0004).
31. **"Excluir registro"** of P 86 is refused (409) while the rental has a receipt, a transfer or a fee recorded: "Esta locação tem pagamentos registrados. Remova os registros antes." †
32. **Exporting a customer:** the tenant gets each month, its amounts and what they paid; the landlord, what was received, the fee, the deductions and only the transfers made to them; the guarantor, nothing of the months, and whether that is right is **[confirmar]**. Nobody gets the name of another party.
33. **Joining two customers** moves the transfers and fees with the parties of the rental, in the same transaction. Test: the same person receives twice in one month, and the sum does not change.
34. **Removing the property or its owner** is as in P4a: refused while in force. An owner with money still to be transferred, in a rental that ended, is held by 30.
35. **Coming back from a backup.** The new tables enter `grants.sql`, `restore-keep.sql` and its rehearsal.
    - Complete return (`docs/ops/restore-after-changes.md`): months, receipts, transfers and fees stay as they are today, with their rental, never as in the backup.
    - Simple return (`docs/ops/backup.md`): what was recorded after the backup is lost, and the guide says to compare with the statement of the bank **before charging a tenant or transferring to an owner,** because a paid month may show as late, and a transfer already made as still to be done.
36. **Audit:** who, when, the month and the kind of record, with the id of the rental. Never an amount, a name nor to whom. The amounts stay in the history of the rental. Nothing of it in a log or a database error. It stays out of the chat and of the MCP.

## Quality

37. Every record carries the version of the month and an action id: a second click or a lost answer gives one receipt. Two people recording at the same time: one gets 409 and sees the new balance. Test: 20 at once, one is stored.
38. **The API calculates everything:** amount of the month, situation, fee, "A repassar" and sums. The screen repeats no rule, and shows the calculation of a partial month: "16 de 31 dias de R$ 2.500,00". †
39. Money in cents, dates in `America/Sao_Paulo`, no `f64`. One rounding for each amount, half up.
40. Screens at 320, 360, 768, 1024 and 1280 px, by keyboard and with axe, with loading, empty and error states.

**Tests with numbers.** Rent of R$ 2.500,00, due day 10, fee of 10% over the rent, day of transfer 15, first way, "O mês que terminou":

| Case | Result |
|---|---|
| Entry on 16/01/2027 | January: 16 of 31 days, R$ 1.290,32, due 10/02/2027. Fee R$ 129,03, transfer R$ 1.161,29 on 15/02/2027 |
| The same with "O próprio mês" | January is due 16/01/2027, not 10/01 |
| Leaving on 12/02/2027 | February: 12 of 28 days, R$ 1.071,43. Paid whole in advance: "Pago a mais: R$ 1.428,57" |
| Adjustment to R$ 2.620,50 on 16/01/2028 | January 2028: 15 days of the old and 16 of the new, R$ 2.562,19. February 2028, R$ 2.620,50 |
| Due day 31, month due in February 2027 | due 28/02/2027, a Sunday: late from 02/03/2027 |
| Received R$ 1.500,00 and then R$ 1.000,00 | fee R$ 150,00 and R$ 100,00; to transfer R$ 1.350,00 and R$ 900,00 |
| January of R$ 1.290,32, received R$ 500,00 and the rest | fee R$ 50,00 and R$ 79,03, which add to R$ 129,03 |
| Condominium of R$ 480,00 "Vem com o aluguel" | the tenant owes R$ 2.980,00; fee R$ 250,00; transfer R$ 2.730,00, or R$ 2.250,00 when the broker paid the bill |
| The same with the fee over rent, condominium and IPTU | fee R$ 298,00; transfer R$ 2.682,00, or R$ 2.202,00 |
| Condominium "O inquilino paga direto", same base | the tenant owes R$ 2.500,00; fee still R$ 298,00; transfer R$ 2.202,00 |
| Received R$ 2.500,00 and R$ 260,00 of late charges | fee R$ 250,00; transfer R$ 2.510,00 |
| (P4c3) Penalty of 10% and interest of 1% a month, 12 days late | R$ 250,00 + R$ 10,00 = R$ 260,00 |
| Transfer of R$ 2.250,00 before receiving | asks for the confirmation, "Você adiantou R$ 2.250,00"; after the tenant pays, nothing to transfer |
| Second way, tenant paid R$ 1.500,00 of R$ 2.500,00 | "Taxa a receber: R$ 150,00", no transfer |
| Brokerage of R$ 2.500,00 deducted from February | transfer R$ 0,00 and R$ 250,00 that the owner still owes, shown as advanced |

Also: a rental registered today that started two years ago shows one month; the receipt of a stored month, and then an adjustment with a past date; the last transfer removed; a month dismissed and undone; both ways changed in the middle, with the old months as they were; reading every route with only `property:read`.

## Limits, written

- A company that is the tenant may withhold income tax and pay less than the rent: the month stays open until "Mudar valores do mês". **[confirmar]** with the accountant.
- Holidays are not known (5). IPTU paid in 10 parts is changed by hand in the other two months (8).
- "De proprietários com você" is what was recorded, not the balance of the bank.
- In the second way, a late month may only mean that the owner did not tell.

## Left for later

In no fixed order: dividing the transfer among landlords by percentage (it must add to 100%, and the cents that are left go to the first ones: R$ 1.161,29 in three is 387,10, 387,10 and 387,09); the transfer of several months at once; other charges of the month with a name; bank data or Pix key of the owner; monetary correction; fetching the index; deposit and its return; reminder to the tenant or statement by e-mail or WhatsApp; boleto, Pix and any movement of money; income tax and the yearly Dimob; tax invoice of the fee; agencies (with P3); a page for owner or tenant; importing receipts from the statement of the bank.

## For the backend

- New tables under `properties.rentals`, going with it: the control (first month, which month is charged, condominium, IPTU), the stored months, and the records (receipt, transfer, fee, deduction). A removed record keeps its row, marked.
- **Locks,** after the ones of ADR 0004: property, rental, month. Adjusting, correcting and ending do not touch a stored month: they only make it differ (7).
- The months not stored are calculated from the rental and its adjustments by one function, used by the list, the notices, the sums and the export. A rental of 30 years has 360 of them: the notices look at the open ones in one query for the whole account.
- P4c2 needs an event from `properties` to `finance`, as `deal.closed` and `deal.reopened` do. The rent never goes in it.

## For the legal review and the accountant [confirmar]

Charging in advance (4); weekend and holiday (5); the part of a month by its days (6); temporada out (3); late charges, their limits and who keeps them (16, 28); keeping the money of third parties, and whether it asks for a separate account; the receipt (29); the hold of months, debts and transfers (30); what the guarantor may ask for (32); tax withheld, invoice of the fee and Dimob.

## Perguntas para o Luan

1. **O condomínio e o IPTU: o inquilino paga por fora, ou paga tudo junto para você?**
   *Recomendação:* escolher em cada locação, sem resposta pronta. Se vier junto e você pagar a conta, o valor sai do repasse.
2. **Quando o inquilino paga atrasado ou só uma parte, como fica a sua taxa, e de quem são a multa e os juros?**
   *Recomendação:* a taxa sai na proporção do que ele pagou, e a multa e os juros vão inteiros para o proprietário, sem taxa.
3. **Você repassa ao proprietário só depois que o inquilino paga, ou garante o repasse no dia certo mesmo sem receber?**
   *Recomendação:* repassar só depois de receber. Se você adiantar alguma vez, o Imobflix aceita, pede para confirmar e mostra quanto você adiantou.
