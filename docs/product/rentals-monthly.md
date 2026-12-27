# The month of a rental: P4c

**Status: P4c1 is approved to build by the product owner since 2026-12-25. P4c2 is approved to build since 2026-12-27, behind `RENTAL_FEES_ENABLED`, on in production since PR 237. P4c3 is only rules, for now. The percentage of each landlord (20.1 to 20.13) is approved to build since 2026-12-27, behind `TRANSFER_SHARES_ENABLED`, on in production.** It details P4c of `properties.md` and follows the rules of P4a there, criteria 64 and 83 to 88: what is not said here is as there. `security-qa` read it on 2026-12-25: its conditions are here, and the ones of P4c2 and P4c3 come before their code. The product owner answered the three questions on 2026-12-25 ("Decisions", at the end). Track: Full (migrations, isolation, money of third parties, and later a second module).

Goal: the broker who manages rentals knows, on any day, who did not pay, what has to be passed on to each owner, and what the fee of the month is.

**Imobflix moves no money and issues no boleto.** It keeps what the person says that happened. Every "Recebido" and "Repassado" is a note of a payment made somewhere else, and the screen says so.

**The amounts were read by the finance check on 2026-12-25.** They follow the decisions at the end.

Screens and their texts: `screens/rentals-monthly.md`, and `screens/phase-3-rental-fees.md` for P4c2.

Marks, as in `properties.md`: **[L]** decided by the product owner. **[R]** our recommendation. **[M]** left to the Maestro, reversible. **[confirmar]** legal or accounting reading. **†** a text of the screen that waits for review. "P 64" is criterion 64 of `properties.md`.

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
| Excess | "Pago a mais" † | what the tenant paid above the month |
| Return | "Devolvido ao inquilino" † | the part of the excess that went back |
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

1. Same module and schema, `properties`, only in an individual account until P3. **Reading a month needs `customer:document`; recording needs `customer:document` and `property:write`,** as P 64. So the assistant and Finance see and change nothing here. Whoever has only `property:read` gets nothing of it, not even that the control is on: **the history of the property gets no line of it,** and so nothing of 3 to 22. Account B gets 404 by id and nothing in lists, sums and notices. An agency still gets 404 in all of it. For when it opens, the list, the sums, the counts and the notices already come from one reading, only of the properties that the person sees whole (`properties.md`, 48): titular and admin have all of them, a captor only their own, and a colleague reads the same as in an account without rentals.
2. **`RENTAL_MONTHS_ENABLED`** [M], missing or empty is off, and a value that is not `true` or `false` stops the API at startup. It only counts with `PROPERTIES_ENABLED`. Off: the routes answer 404, and the rental is the one of P4a. What was stored is still erased, exported and restored by the rules below.

### Turning it on

3. **"Controlar o mês a mês"** † is turned on by hand in each rental with "Você administra este aluguel?" at yes. It never starts alone, and asks **from which month,** proposing the current one. **While the rental has any record not removed, in any month, which month the due date charges (4) does not change** (409): it would move the due dates of what was already paid. With every record removed it may change again, and the months already stored get the new due date and day of the transfer; their amounts and history stay. There is no button to turn the control off: "Você administra este aluguel?" at no stops it (22). The month is asked because a rental of two years registered today must not show 24 late months. The first month can be brought back, or forward up to the oldest month already stored, even if its records were removed, or its history would be hidden. Not offered for temporada, whose rent is usually paid at once **[confirmar]**.
4. **Which month the due date charges,** required and without a suggested answer: the screen asks about the rent due in February, "De janeiro" † (the month that ended) or "De fevereiro" † (the month itself). It decides the first and the last charge. Demanding the rent in advance is restricted by law (Law 8.245/1991, arts. 20 and 42), so the second one says "A lei só permite cobrar adiantado em alguns casos. Confira o contrato." † and does not block. **[confirmar]**
5. **Due date:** the due day of the contract, or the last day of a month that has no day 29, 30 or 31. The same for the day of the transfer. For the first month, never before the start of the rental. **One on a Saturday or Sunday may be paid until the Monday** with no delay, penalty or interest; after the Monday, the days count from the due date. Imobflix does not know holidays, and says so in the help. **[confirmar]**

### The amount of a month

6. **Rent of the month = the sum of the rent of each day ÷ the days of that month,** rounded once to the cent, half up. A whole month is always the whole rent. One rule serves the four cases:
   - **month of entry:** counted from the start, that day included;
   - **month of leaving:** until the last day in force, included;
   - **month of an adjustment:** the old rent until the day before it, the new one from that day on;
   - whole month: the rent; a whole month after the end: zero, and no fee.

   It is by the days of the month, and not over 30 as the penalty of P 86, so that a whole month never differs from the rent. **[confirmar]** It is a proposal: the person may change it (8).
7. **Nothing is created by a routine.** The months until today, and the next one, are calculated from the contract each time they are read. A month is stored when something is recorded in it, **and from then on its amounts and the way of the money do not change alone.** If the contract changes after it (adjustment with a past date, "Corrigir", "Encerrar", undoing), the month says "Pelo contrato, este mês seria R$ 2.620,50." † with "Usar este valor" †. Only that press changes it.
8. **"Mudar valores do mês"** †: rent, condominium, IPTU and fee of that month only, for a discount agreed, a repair paid by the tenant or an IPTU that is not equal every month. The history keeps old and new. It never changes the contract. The fee may not pass the rent of the month (422). **A month that goes below what was already received asks for a confirmation of its own,** because it creates an excess (11). Giving up what is left of a month is done here, with the amount that was paid. Zero is refused (422): that is "Dispensar o mês".
9. **Condominium and IPTU,** each one with a choice of its own, required when the contract has the amount: "O inquilino paga direto" †, and it is not in the month; or "Vem com o aluguel" †, and it is part of what the tenant owes, with the same proportion of 6. If the broker then pays the bill, it is a deduction of the transfer (17). [L]
   - **An amount that enters the contract by "Corrigir" while the control is on asks the same,** without a suggested answer, and the API refuses the correction without it (422). One that left the contract and comes back is asked again. The answer is saved with the correction. The question and the answer are only for a rental that goes on being managed. In another one the amount enters without a choice. Another amount of the same charge keeps the choice, which changes only in "Ajustar controle".
   - **A contract that already has an amount without a choice** keeps it out of the months, and says so in "Meses", with the way to choose. No month changes until somebody does.
   - **From which month a change counts.** With the control on, another rent, condominium, IPTU or fee in "Corrigir", also one that enters or leaves, and another answer to who pays in "Ajustar controle", count **from the current month on,** and the person may choose another one: from the first month of the control to the next one, or the one of the ending. A past month that is already stored cannot be chosen (422). The months before the chosen one stay as they were, whatever was changed, and in any order: each one takes what held in it. An amount and who pays it change apart: another answer to who pays, taken to an older month, finds there the amount of that month, and the other way round. The fee and its base are apart too. A fee in % follows the amounts of each month. What else is corrected (the start, the due day, who receives) goes on counting in every month without a record. One that is stored never changes: it only says what the contract gives now (7).
   - **When only the month was wrong,** choosing another one with the same amount changes nothing: "Nenhum mês muda ao salvar." † For now it takes two corrections: put the old amount back in "Corrigir", from the month chosen by mistake, save, and correct it again from the right month. Who pays, the same way in "Ajustar controle". These two steps are enough only when that amount had no other change that counts from the month chosen by mistake on. If it had, they undo it too: read the months that the screen shows before saving, and make those changes again, the oldest month first. If the month chosen by mistake is a past one that is already stored, choose the next one that the screen offers. A month recorded in between keeps its amounts, which "Mudar valores do mês" corrects.
   - **Before saving, the screen shows which months change,** from how much to how much, with the fee. The API calculates it, by the same rule that saves, and nothing is saved before it was on the screen.
   - **A fee over rent, condominium and IPTU counts the amount whoever pays it,** so it changes with the correction, and the form shows the new fee before saving.
10. **"Dispensar o mês"** †: nothing is owed, as in a grace period or a debt that was given up. It asks for a confirmation, stays in the list and may be undone. Refused (409) while the month has any record not removed: a receipt, a return, a deduction, a transfer or a fee.
11. **Paid in excess.** After the ending, there are no new months after the last day. One that has something recorded stays, and by the contract it is worth less, or zero (6). While nobody presses "Usar este valor", nothing changes. After it, what was received above the month is "Pago a mais: R$ 1.428,57" †: the fee stops at the one of the month, and the excess is neither in "A repassar" nor in "De proprietários com você". **"Registrar devolução"** † records "Devolvido ao inquilino", day and amount, up to the excess (422 above it). Months not paid stay open, with their notices. **While the contract of an ended rental asks less than the month has, the month is "A conferir"** †, paid or not, until "Usar este valor" or "Mudar valores do mês". It leaves "Em atraso", its sum and its notice only when what was paid already covers what the contract asks. If something is still missing by the contract, it stays late, and "A receber" and "Em atraso" count only that: no debt is hidden, and none is made up. What the month itself shows as late is the same number (`late_cents`); `missing_cents` stays the one of the amounts kept, which is how much may still be recorded in it.

### Received, in part, late

12. **"Registrar recebimento"** †: day, today or earlier, and amount, proposed as what is missing. A month accepts several. Beside the amount, "Multa e juros" (optional), counted apart: they never pay the rent of the month. **The amount may be zero when there are late charges,** also in a month already paid, where the button is in "Mais ações" †: the tenant may pay the penalty after the rent. Both at zero is refused (422). What is above the amount missing is refused (422): "Passa do que falta neste mês. Se houver multa e juros, informe ao lado." †
13. **The situation is calculated, never stored.** In 13, 16 and 17, "received" is always **what was received less what was returned to the tenant** (11):

    | Situation | When |
    |---|---|
    | "A vencer" | until the due date (5), with anything missing |
    | "Em atraso" | after it, with anything missing; it says for how many days, counted from the due date, also when it was a weekend |
    | "Pago" | receipts, without late charges, equal to the month or above it |
    | "Dispensado" | 10 |

    **"Pago em parte" is not a situation:** it is said beside one of the first two, "Faltam R$ 1.000,00" †, so that a late rest never looks solved.

    **The WhatsApp of the tenant,** with whether they are a person or a company, comes only in the reading of one month, while it is late and the money goes through the broker, to write to who is late. Not for a tenant who was removed or anonymized, nor for one whose record the person may not open, and the answer does not say why. It is not in the rental, in any list, on Início, in the assistant, in a log or in Auditoria.
14. **A record is not edited:** "Remover registro" † asks for a confirmation and the person records it again. The history keeps day, amount, author and that it was removed. The same for returns, deductions, transfers and fees. A receipt is not removed (409) when **the excess** would become less than what was already returned (11): the return goes first.
15. **Late charges in this slice are typed.** The screen does not calculate nor suggest any. The calculation is P4c3 (28).

### The fee and the transfer

16. **Fee of the month,** from the contract: the fixed amount, or the percentage over the base of P 64 calculated with the amounts of this month. The base does not depend on who pays condominium and IPTU: paid directly, they enter it with the proportion of the month (6). A fixed fee is whole in the first and last months, **up to the rent of the month.**
    - **The part already earned follows what the tenant paid until now:** fee × all that was received, less what was returned, ÷ amount of the month, to the cent, less what was already earned. Never receipt by receipt, which would leave a cent over. What is above the month earns nothing, so it never passes the whole fee.
    - Late charges have no fee and go to the owner. [L]
17. **"A repassar"** † = received, less what was returned, up to the amount of the month, + late charges − part of the fee − deductions − already transferred. A deduction has an amount and one of these kinds, without free text: "Condomínio", "IPTU", "Conserto", "Comissão da locação", "Outro". The brokerage is offered from the contract, **in one or more parts until its total,** and each part is never above what is to transfer in that month.
18. **Day of the transfer:** each receipt has its own, the first day of transfer of the contract on or after the due date; received after it, the day of the receipt. The screen and the notice show the oldest one still to be done. Transfers pay the oldest first. Without a day in the contract, "A repassar" shows with no date and no notice.
19. **"Registrar repasse"** †: day, today or earlier, amount, proposed as what is missing, and to whom. **Above "A repassar"** it asks for a confirmation of its own, `confirms_advance`: "Este valor passa do que há para repassar. O resto vai ficar como adiantado." † Then the month shows "Você adiantou R$ 2.250,00." † while what was transferred and deducted passes what there is to transfer: the tenant paying covers it, and a month that went down may create it. The same for a deduction above it, other than the brokerage. [L]
20. **Several landlords:** each transfer goes to one of them, chosen in it. With only one landlord, already chosen. The month shows how much each one received; it does not say how much is of each, unless the rental has the percentages of 20.1 to 20.13.
21. **The tenant pays the owner directly:** 12 to 15 are the same, with "Pago ao proprietário". There is no transfer and no deduction. The part of the fee already earned is "Taxa a receber" †, and "Registrar taxa" † records day and amount, whole or in part, and its kind: "Administração" or "Comissão da locação". **The brokerage does not reduce "Taxa a receber",** which is only of the administration; its total adds what was deducted in the first way and recorded in the second. A fee above what there is to receive, of its kind, is refused (422). No notice, because the contract has no day for it.
22. **Changing who receives,** in "Corrigir": months with something recorded keep the way they had. With "Você administra este aluguel?" back to no, there are no new months nor notices, and **what is missing in the months already recorded can still be recorded.**

### The percentage of each landlord

Approved by the product owner on 2026-12-27, switched off until he turns it on. It adds to 19 and 20 and changes nothing else of them.

20.1. **`TRANSFER_SHARES_ENABLED`** [M]: missing or empty is off, and a value that is not `true` or `false` stops the API at startup. It only counts with `RENTAL_MONTHS_ENABLED`, and only in an individual account. Off: no screen shows a percentage, no answer of a rental or of a month has one, sending one is refused (422), and 19 and 20 are as before. The export of a customer (20.11) still has what was saved, because it is still kept. What was saved stays, and shows when it is on again.

20.2. **What is kept.** In the rental, one percentage for each landlord, from 0 to 100 with up to 4 decimals, that together make **exactly 100%.** Another sum is refused (422) saying how much they make now. Four decimals because three equal parts are 33,3334, 33,3333 and 33,3333. Only when the rent goes through the account of the broker (`rent_receiver` = `broker`): in the second way there is no transfer to divide. Optional: a rental with none of them works as before.

20.3. **The proposal is of the API, in cents, and is never stored.** For each landlord of today the month answers what to propose now:
    - What is each one's of the month: the percentage over what the landlords of today already received in the month plus "A repassar". What went to who left the rental is not in it. **The cents that are left go one by one to the first ones,** in the order of the ids of the customers and never to who has 0%: R$ 1.161,29 in three equal parts is 387,10, 387,10 and 387,09.
    - What is missing for each one: that part, less what they already received in the month, and never below zero. Who received more than their part gets nothing more, and **what they received above it is taken off the parts of the others by the percentages,** from the last ones when a cent is left, again until nobody is above.
    - **The proposals always add up to "A repassar", and paying one as proposed never changes another.** With the three equal parts above, the first one paid and then a discount of R$ 300,00: 237,10 and 237,09, in any order.

20.4. **Each transfer is still confirmed by the person, one by one.** Choosing who receives fills the amount with the proposal of that landlord, and the person can type another one. Nothing is refused for not following the percentage, and 19 goes on counting over the whole "A repassar". A part paid today leaves the rest proposed for the next time.

20.5. **The past does not change.** A percentage never touches a transfer recorded. A month with a transfer from before the last change of the percentages proposes no amount by landlord, and says so: "As porcentagens mudaram depois de um repasse deste mês. Confira o valor de cada um." † A month with nothing transferred follows the percentages of now. Removing the transfers of the month brings the proposal back.

20.6. **One landlord only:** no percentage is asked, and the transfer proposes the whole "A repassar", as before.

20.7. **Landlords who enter or leave.** "Corrigir" with other landlords asks for the percentages again: the ones sent are for the landlords sent. A request that does not mention them keeps the ones saved while the landlords are the same and the rent goes through the broker; otherwise they are dropped, and never guessed. Who left, and received in the month, counts in what was transferred and gets no proposal.

20.8. **History and audit** say that "porcentagem de cada locador" † changed, by whom and when, never the numbers.

20.9. **Joining two customers** who are both landlords of a rental adds the two percentages, so they still make 100%. With only one of them as a landlord, the percentage goes along. **Undoing it** from a backup brings the landlord back without a percentage, and the rental works as without them until somebody types them.

20.10. **Anonymizing a landlord** erases their percentage with their place in the rental (30). Nothing more is recorded in that rental, and it proposes nothing.

20.11. **Exporting a customer:** a landlord gets their own percentage and never the one of another. With two landlords, the other one can be worked out **[confirmar]**. A tenant and a guarantor get nothing of it.

20.12. **The rest.** An agency has no months of rentals (1), so it has no percentages: none leaves with a broker who goes, nor arrives with a property. A member who leaves an individual account changes nothing in them. Closing the account erases them with the rental. A complete return from a backup keeps the ones of today, with the rental (35). No spreadsheet has a landlord or a transfer by landlord, so none changes. Out of the chat, for reading and for writing.

20.13. **Tests:** the numbers of 20.3; a part paid; more paid than the part; a sum that is not 100, one missing and one of 0%; a change after a transfer, and that transfer removed; landlords who enter and leave; the join; the export of each role; the switch; an agency; another account.

### Where it shows

23. **On the rental,** "Meses" †, newest first: month, due date, amount, situation, and what is missing to receive and to transfer. The last three are open; "Ver todos".
24. **"Aluguéis do mês"** †, a page of Imóveis: every controlled rental whose month **is due in the month chosen,** because it is what comes in then; the row says which month of use it is. The filters are "Todos", of the month chosen, and "Em atraso" and "A repassar", **of every month,** or an old delay would be hidden. So are two more: **"Taxa a receber"** †, the months that the tenant paid to the owner with a fee already earned and not received, with its own sum, and **"A conferir"** † (11). Three sums at the top: "A receber", of the month chosen, "Em atraso", of every month, and, only for the first way, **"De proprietários com você"** †, the money received and not transferred yet.
    - **It is the sum of what is missing to transfer in each month, by the calculation of 17, never below zero in a month.** What was advanced is another number, "Adiantado por você" †, and never reduces it: the money of one owner does not pay another. It has the ended rentals too.
    - What the tenant paid in excess (11) is not of the owner: it stays out and is said apart, "Pago a mais por inquilinos" †.
    - **In the second way, only the fee enters "A receber":** the rent never goes to the broker.
    - Paginated. The list has the code and title of the property, never the name of the parties in the list, in a URL, in a tab title or in a toast.
25. **Início:** "Aluguéis em atraso" † and "Repasses para fazer" † (from the day of 18 on), the first 5 of each and the number. They leave when it is recorded or dismissed. Failing or loading shows nothing. No e-mail, and nothing is sent to the tenant nor to the owner.

### Financeiro, in this slice

26. **P4c1 creates no entry.** The control says, once, where it is turned on: "O aluguel de um imóvel de outra pessoa, quando passa pela sua conta, não é receita sua. No Financeiro, lance só a sua taxa e, se houver, a comissão da locação." †, or, when the tenant pays the landlord, "O controle não lança nada no Financeiro. Quando receber a sua taxa ou a comissão da locação, lance lá só se ela não veio pelo extrato." † So nothing can be counted twice by Imobflix itself, but the person can: the same fee may come with the statement, or as the commission of a deal. The sheets say so, and nothing checks it before P4c2.

## P4c2. The fee in Financeiro

27. **Only the fee, and the brokerage when it was deducted, go to Financeiro, never the rent, the condominium, the late charges nor the transfer.** They wait in a review, as the commission of a deal: the person chooses book, category, account and day, confirms or discards.
    - **One review per record:** the receipt that earned the fee, or the part of the brokerage deducted (first way); or the record "Taxa recebida", with its kind (second way). The key is unique, so an event delivered twice, or a second click, creates one entry.
    - **Conditions of `security-qa`, before the code:**
      - The event has only the ids of the record, the rental and the property. Financeiro asks for date, amount and code by a port, when it shows the review.
      - A written exception to 1: whoever has `finance:access` sees the code of the property with its fee, and nothing else of the rental. The notice of the import is fixed: it does not look at any rental.
      - The return from a backup of the review and of its entry, when only one side comes back, is decided and rehearsed: never an entry twice, nor a fee lost in silence.
      - The brokerage has a unique key of its own, the record of its deduction, apart from the ones of the fee.
    - The text of the entry is "Taxa de administração, IM-0042, janeiro de 2027". †
    - Removing the receipt, **the deduction of the brokerage or the "Taxa recebida",** or changing the month, corrects or cancels a review not answered. With one already confirmed, it creates a pending issue **with the difference,** as a commission of a reopened deal, and the entry is not touched.
    - **With the statement of the bank imported,** the rent that came in and the transfer that went out are left unticked, and the fee was already confirmed: 2.500,00 in and 2.250,00 out are the 250,00 of the entry. The import already says, to every account with the control of the months on: "Desmarque os aluguéis de imóveis de outras pessoas e os repasses aos proprietários: esse dinheiro não é seu. Desses aluguéis, entram no livro só a sua taxa e a comissão da locação. Se a taxa foi descontada do aluguel, ela não tem linha própria: lance à mão." † The last sentence goes out with this slice, or the fee confirmed here would be typed again. In the second way, the fee comes in alone and the import marks it as similar to the entry.
    - The one who sees the review follows Financeiro (`finance:access` and the book), and it shows the property only by its code.
    - A fee already typed by hand: "Já está no Financeiro" † closes the review without an entry.

### How 27 is built

27.1. **`RENTAL_FEES_ENABLED`** [M]: missing or empty is off, and a value that is not `true` or `false` stops the API at startup. It only counts with `RENTAL_MONTHS_ENABLED`, and only in an individual account. Off: the routes answer 404, there is no menu item, the texts of P4c1 stay as they are, and no record goes to a review.

27.2. **What was recorded with it off never enters by itself.** The screens told the person to type that fee by hand, so bringing it now would count it twice. A review that already exists goes on following its month, also while the switch is off, or an amount would be wrong in silence.

27.3. **What each record is worth is asked, never stored in the event nor in a review not answered.** One function of `properties` answers, by the ids of the records: the kind (administration or brokerage), the code of the property, the month of use, the day and the cents. **It has no field for the rent, the condominium, the IPTU, the late charges nor the transfer,** so none of them can reach Financeiro by mistake. A removed record is worth 0.

27.4. **The fee of a receipt** is what 16 gives over everything received until it, in the order in which the receipts were recorded, less what it gives until the receipt before it. So the reviews of a month always add up to the fee earned of 16, to the cent, and a new receipt never moves the one of an older one. Money returned to the tenant leaves first the newest receipts recorded before it.

| Month: rent 1.290,32, fee of 10%, 129,03 | Worth |
|---|---|
| Receipt of 500,00 | 50,00 |
| Receipt of 790,32 | 79,03 |
| **The rent becomes 1.000,00, the fee 100,00, and 290,32 are returned** | 50,00 and 50,00 |
| **The first receipt is removed** (the rent is again 1.290,32, nothing returned) | 0 and 79,03 |

Of 1.290,32 received, 129,03 enter the finance and 1.161,29 never do.

27.5. **The five states of a review.**

| State | When | What the person may do |
|---|---|---|
| A revisar † | the record is worth something and nobody answered | "Confirmar", "Já está no Financeiro", "Descartar" |
| (not shown) | worth 0 before any answer: a removed record, or a month without a fee. If it is worth something again, it comes back to A revisar | nothing |
| Confirmada † | in the book, or said to be already there. It keeps the amount of that answer | see the entry. Without one in the book (said to be already there, or removed there), "Restaurar" |
| Pendência † | confirmed, and the record is worth another amount now | correct the entry by hand, then "Marcar como resolvida" |
| Descartada † | by the person | "Restaurar" |

27.6. **Pendência** says both amounts and the difference: "Você confirmou R$ 50,00 e agora a taxa é R$ 0,00. Diferença: − R$ 50,00." † Nothing changes in the entry. "Marcar como resolvida" takes the amount of now as the confirmed one, so that the next change is measured from there. If the record goes back to the confirmed amount, the pending issue closes by itself.

27.7. **The same month never enters twice:**
- one review for each record, by a unique key in the database, and one live entry for each review, by another one;
- the event says only that something changed, and who receives it asks for the state of now: repeated, late or out of order, it gives the same;
- confirming carries the amount that the person saw. If it is another one by now, nothing is saved (409);
- **while another fee or brokerage of the same rental is confirmed with an amount that is not the one of now, no other of that rental is confirmed** (409, "Antes, resolva a pendência desta locação" †, or, when that one is in a book the person does not open, "Esta taxa não pode ser confirmada agora. Fale com o titular da conta." †). It is the receipt removed and recorded again, which is another record: without this the same month would have two entries;
- the book already has an income with the same amount, up to 10 days from the day chosen, or 60 for the brokerage, which may also be the commission of a deal: nothing is saved until the person says that it is other money (409, as a commission does). The entry of a removed record of the same rental counts here too, once its pending issue was marked as resolved: "Marcar como resolvida" does not look at the book, and the entry may still be there;
- **when that removed record is of the same month and kind, its entry is always asked about,** also with another amount, on another day or in another book, and before any other income. In a book that the person does not open, the neutral refusal of above;
- two people answering at once: one answer stays, and the other gets the state of now or 409.

27.8. **The entry** is one income, settled on the day chosen (the one of the record is suggested, never after today), in a company book, with the category and, if they want, the account. Text: "Taxa de administração, IM-0042, janeiro de 2027" † or "Comissão da locação, IM-0042, janeiro de 2027" †. The month is the one of use. It is changed and removed in the book as any other. Its origin is of its own, `rental_fee`.

27.9. **Who sees it.** `finance:access`, and the book once it is confirmed, as a commission. The answer has the code of the property, the month, the kind, the day and the amount of the fee, and never a customer, an address, a rent, or a link to the rental. Whoever sees the rental without the finance sees nothing of the review, not even that it exists. Recording a receipt answers the same with the switch on or off.

27.10. **The texts of the slice, only with the switch on.** In the control (26), first way: "O aluguel de um imóvel de outra pessoa, quando passa pela sua conta, não é receita sua. A sua taxa e a comissão da locação vão para Financeiro, em Taxas de aluguel, e só entram no livro quando você confirmar." † Second way: "Quando você registrar a sua taxa ou a comissão da locação, ela vai para Financeiro, em Taxas de aluguel, e só entra no livro quando você confirmar." † In "Registrar taxa", with the administration fee: "Vai para Financeiro, em Taxas de aluguel, para você confirmar." † With the brokerage, there and in a deduction: "Vai para Financeiro, em Taxas de aluguel. Se você fechou esta locação em Negócios, a comissão já está em Comissões: confirme só uma das duas." † In the form of the rental, under "Comissão da locação (opcional)": "Com o controle dos aluguéis, ela vai para Financeiro, em Taxas de aluguel, quando você registrar que recebeu." † After a fee or a transfer the notice says nothing more of Financeiro. In the import, "Se a taxa foi descontada do aluguel, ela não tem linha própria no extrato: lance à mão." goes out, and "Confirme a taxa em Taxas de aluguel." † enters.

27.11. **Erasing, leaving and closing.** A review has ids, states, a date and cents: no person. Anonymizing changes nothing in it, and an entry keeps only the code and the month. Joining customers changes nothing. A rental or a property that is removed had its records removed first (31, 34), so its reviews are already closed or pending; what can no longer be read is worth 0 and is shown without a code. An agency has no months of rentals, so nothing of this leaves with a broker who goes, nor arrives with a property. Closing the account erases the table with the rest of the finance (`erase-account.sql`). The export of a customer never has a review.

27.12. **Coming back from a backup.** [decided for the condition of `security-qa`]
- *Complete return:* the months stay as today and the finance goes back, so only one side comes back. **Every review that existed today is asked for again by its event:** the script puts `rental.fee_recorded` in the queue for each one, and for the events that were still waiting. A review that the backup has keeps its answer, and is compared with the record of today: equal, nothing; different, Pendência. One that the backup does not have waits in A revisar again, because its entry was lost with it. So never an entry twice, and never a fee lost in silence.
- The version of the backup may not have this table: the events wait in the queue, and the reviews come when a version that has it is on.
- *Simple return:* everything goes back together, the entry, the review and the receipt. What was recorded after the backup is recorded again, and enters once.

27.13. **Audit:** each answer of a person, with the state, the book and the amount, as a commission. What the event changes has no author and is in the audit of the month. Out of the chat, for reading and for writing.

27.14. **Tests:** the sum of the reviews is the earned fee in every sequence of receipts, returns, removals and amounts, and never above the fee; the same event 3 times and in any order; 20 confirmations at once make one entry; a confirmation against a change of the month, 20 times; the receipt removed and recorded again; each role; another account; the switch; both returns.

**How each condition of `security-qa` is met:** ids only in the event, 27.3; the exception to 1 and the fixed notice of the import, 27.9 and 27.10; the return of one side, 27.12; a key for the brokerage, the id of its own deduction, 27.7.

## P4c3. Late charges, statement and receipt

28. **Calculated late charges:** two optional fields of the control, "Multa por atraso (%)" † and "Juros ao mês (%)" †, without a suggested number. Penalty: once, over what is still missing after the due date or, on a weekend, after the Monday of 5. Interest: simple, by day, a month being 30 days, over what was missing until each receipt, always counted from the due date, also on a weekend, or from the receipt before it, **rounded once in each receipt.** Never over each other. None of them when it is paid until the Monday of 5. It is **a calculation, not a charge:** the person may change or give it up. No monetary correction. **[confirmar]**
29. **Statement of the owner and receipt of the tenant** in PDF, by month, each one with its own data only: the statement does not have the record of the tenant, and the receipt does not have the fee. The law asks for a receipt that says each amount (art. 22, VI). **Conditions of `security-qa`:** made when asked and never stored, only with `customer:document`, in the audit without amount or name, and the name of the file has no name of a person. Nothing is sent by Imobflix. **[confirmar]**

## What erases, exports, joins and comes back

30. **Anonymizing.** The months follow their rental: while it holds a party (in force, or 5 years from the end, P 88), they are held too, and an open debt adds nothing to that period **[confirmar]**. After it, amounts and dates stay and **the transfers lose to whom they were.** A fee never keeps who paid it. No field here has free text.
    - **Who left the contract by "Corrigir" is found by the transfers too,** when anonymizing, joining, exporting and holding: with one recorded, they are held as the ones of the contract are **[confirmar]**. The erasure locks that property as well.
    - A removed record (14) holds nobody, and loses to whom it was in the same way. **The history of the month never keeps to whom.**
    - **After a party is anonymized, nothing more is recorded in that rental** (409): only "Remover registro" still works, also when the property lost the data of its owner, so that "Excluir registro" (31) has a way out. It leaves the notices, the late ones and the sums of 24. The preview says it before, of each rental of the person **and of each rental of a property of which they are the last owner, also without being in the contract** (the property was sold after it ended): erasing them closes the property, and nothing more is recorded there. When there is money to transfer: "Ainda há dinheiro a repassar nesta locação. Depois de anonimizar, nada mais pode ser registrado nela." †; and, when there is an excess not returned: "Ainda há dinheiro a devolver ao inquilino nesta locação. Depois de anonimizar, nada mais pode ser registrado nela." †
    - Every record locks the property, and checks under the lock that nobody was anonymized and that who receives is a landlord. Test: a transfer recorded during the erasure, 20 times: it is refused, or it is there without the person.
    - The test that looks at every table of `properties` fails until the new ones are decided (ADR 0004).
31. **"Excluir registro"** of P 86 is refused (409) while the rental has a receipt, a return, a deduction, a transfer or a fee recorded: "Esta locação tem pagamentos registrados. Remova os registros antes." † Removed records do not count. It is checked under the lock of the property. Limit: with `RENTAL_MONTHS_ENABLED` off it is still refused, and the records cannot be removed until it is on.
32. **Exporting a customer.** Removed records stay out, and nobody gets the name of another party. **[confirmar]**
    - The tenant gets each month, its amounts, what they paid and what was returned to them; never the fee, a deduction, a transfer nor what was advanced.
    - The landlord gets what was received, the fee, the deductions and only the transfers made to them. Who left the contract gets the transfers made to them, and nothing else.
    - The guarantor gets nothing of the months.
    - Of a landlord, the values are of the whole rental: without the day of each payment and never what is still to be transferred, which would tell what another landlord received. The file says "Recebido nesta locação. Estes valores são da locação inteira e podem não ser só a sua parte." † Limit: the rental does not keep since when each one is in it, so who entered by "Corrigir" sees what was received before **[confirmar]**.
33. **Joining two customers** moves the transfers with the parties of the rental, also the ones of who already left it, in the same transaction. Test: the same person receives twice in one month, and the sum does not change.
34. **Removing the property or its owner** is as in P4a: refused while in force. **Removing a property is refused (409, without names, and without saying that there is money to who has no `customer:document`) while there is money to transfer in it, or an excess not returned to the tenant,** also of a rental that ended. A property that lost the data of its owner is not refused: nothing more is recorded there. An owner with money still to be transferred, in a rental that ended, is held by 30. Limit: with `RENTAL_MONTHS_ENABLED` off it is still refused, and what is missing cannot be recorded until it is on.
35. **Coming back from a backup.** The new tables enter `grants.sql`, `restore-keep.sql` and its rehearsal.
    - Complete return (`docs/ops/restore-after-changes.md`): months and every record of 12 to 21 stay as they are today, with their rental, never as in the backup. **When there are months recorded and the version being restored does not have these tables, it stops with ERROR before changing anything,** or they would be lost in silence.
    - A merge that is undone, and a person erased after the backup, are treated in the transfers as in the parties of the rental.
    - Simple return (`docs/ops/backup.md`): what was recorded after the backup is lost, and the guide says to compare with the statement of the bank **before charging a tenant or transferring to an owner,** because a paid month may show as late, and a transfer already made as still to be done.
36. **Audit:** who, when, the month and the kind of record, with the id of the rental. Never an amount, a name nor to whom. The amounts stay in the history of the month. Nothing of it in a log or a database error. It stays out of the chat and of the MCP.

## Quality

37. Every record carries the version of the month and an action id: a second click or a lost answer gives one receipt. Two people recording at the same time: one gets 409 and sees the new balance. Test: 20 at once, one is stored.
38. **The API calculates everything:** amount of the month, situation, fee, "A repassar" and sums. The screen repeats no rule, and shows the calculation of a partial month: "16 de 31 dias de R$ 2.500,00". †
39. Money in cents, dates in `America/Sao_Paulo`, no `f64`. One rounding for each amount, half up.
40. Screens at 320, 360, 768, 1024 and 1280 px, by keyboard and with axe, with loading, empty and error states.

**Tests with numbers.** Rent of R$ 2.500,00, due day 10, fee of 10% over the rent, day of transfer 15, first way, "De janeiro":

| Case | Result |
|---|---|
| Entry on 16/01/2027 | January: 16 of 31 days, R$ 1.290,32, due 10/02/2027. Fee R$ 129,03, transfer R$ 1.161,29 on 15/02/2027 |
| The same with "De fevereiro" | January is due 16/01/2027, not 10/01. It is a Saturday: late only from 19/01/2027, a Tuesday, and then "há 3 dias" †. The transfer is on 15/02/2027: the 15th of January is before the due date |
| Leaving on 12/02/2027, February not paid | 12 of 28 days, R$ 1.071,43, due 10/03/2027 |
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
| Brokerage of R$ 2.500,00, deducted from February on | R$ 2.250,00 in February, with nothing to transfer, and R$ 250,00 in March, with R$ 2.000,00 to transfer |
| Two rentals: one with R$ 900,00 missing to transfer, another with R$ 2.250,00 advanced | "De proprietários com você: R$ 900,00", "Adiantado por você: R$ 2.250,00" |
| Two landlords, received R$ 2.500,00, transferred R$ 1.000,00 to one and R$ 500,00 to the other | R$ 750,00 with the broker, whoever it is for |
| "De fevereiro", February paid R$ 2.500,00, leaving on 12/02/2027 | until "Usar este valor", nothing changes and "Pelo contrato, este mês seria R$ 1.071,43." After it: fee R$ 107,14, to transfer R$ 964,29, "Pago a mais: R$ 1.428,57", out of both sums. Returned R$ 1.000,00: R$ 428,57 left; another return of R$ 500,00 is refused |
| The same month, with only R$ 100,00 paid | "A conferir", and late for R$ 971,43, not for R$ 2.400,00. With R$ 1.071,43 paid: "A conferir", and not late |
| The same, with R$ 1.000,00 returned, and the ending undone, "Usar este valor" back to R$ 2.500,00 | received R$ 1.500,00: "Faltam R$ 1.000,00", fee R$ 150,00, to transfer R$ 1.350,00 |
| Month of R$ 1.071,43, received R$ 1.500,00 and R$ 1.000,00, returned R$ 1.000,00 | removing the receipt of R$ 1.000,00 is refused: the excess would be R$ 428,57, less than what was returned |
| The same, with March paid too | by the contract, March is R$ 0,00: no fee, and "Pago a mais: R$ 2.500,00" |
| Fixed fee of R$ 250,00, entry on 31/01/2027 | January is R$ 80,65, and the fee R$ 80,65 |
| Two receipts of R$ 500,05 in a month of R$ 2.500,00 | fee R$ 50,01 and R$ 50,00, which add to R$ 100,01, not R$ 100,02 |
| Entry on 16/01/2027, condominium of R$ 480,00 paid directly, fee over rent, condominium and IPTU | base R$ 1.290,32 + R$ 247,74 = R$ 1.538,06; fee R$ 153,81 |
| Received R$ 1.500,00 and transferred R$ 1.400,00 | above the R$ 1.350,00 to transfer: asks for the confirmation, and "Você adiantou R$ 50,00" |
| Due 10/04/2027, a Saturday | paid on 12/04, a Monday: no delay, penalty or interest. On 13/04: 3 days |
| (P4c3) R$ 1.500,00 received 12 days late and R$ 1.000,00 after 8 more, interest of 1% a month | R$ 10,00 + R$ 2,67 |

Also: a rental registered today that started two years ago shows one month; the receipt of a stored month, and then an adjustment with a past date; the last transfer removed; late charges of R$ 260,00 alone, after the month was paid, with no fee and R$ 260,00 more to transfer; which month the due date charges, refused with one record and changed after it is removed; a month with only a transfer, not dismissed; a month dismissed and undone; both ways changed in the middle, with the old months as they were; reading every route with only `property:read`.

## Limits, written

- A company that is the tenant may withhold income tax and pay less than the rent: the month stays open until "Mudar valores do mês". **[confirmar]** with the accountant.
- Holidays are not known (5). IPTU paid in 10 parts is changed by hand in the other two months (8).
- "De proprietários com você" is what was recorded, not the balance of the bank.
- In the second way, a late month may only mean that the owner did not tell.

## Left for later

In no fixed order: the transfer of several months at once; other charges of the month with a name; bank data or Pix key of the owner; monetary correction; fetching the index; deposit and its return; reminder to the tenant or statement by e-mail or WhatsApp; boleto, Pix and any movement of money; income tax and the yearly Dimob; tax invoice of the fee; agencies (with P3); a page for owner or tenant; importing receipts from the statement of the bank.

## For the backend

- New tables under `properties.rentals`, going with it: the control (first month, which month is charged, condominium, IPTU), the stored months, and the records (receipt, return, transfer, fee, deduction). A removed record keeps its row, marked.
- **Locks,** after the ones of ADR 0004: property, rental, month. Every record takes the property, as the erasure does. Adjusting, correcting and ending do not touch a stored month: they only make it differ (7).
- The months not stored are calculated from the rental and its adjustments by one function, used by the list, the notices, the sums and the export. A rental of 30 years has 360 of them: the notices look at the open ones in one query for the whole account.
- P4c2 needs an event from `properties` to `finance`, as `deal.closed` and `deal.reopened` do, with ids only.

## For the legal review and the accountant [confirmar]

Charging in advance (4); weekend and holiday (5); the part of a month by its days (6); temporada out (3); late charges, their limits and who keeps them (16, 28); keeping the money of third parties, and whether it asks for a separate account; the receipt (29); the hold of months, debts and transfers (30); what the guarantor may ask for (32); tax withheld, invoice of the fee and Dimob.

## Decisions of the product owner

On 2026-12-27: P4c2 may be built, and comes switched off until he approves it. On 2026-12-25:

1. **Condominium and IPTU are chosen in each rental,** without a suggested answer. When they come with the rent and the broker pays the bill, it leaves the transfer (9, 17).
2. **With a part paid, the fee is in proportion to what was paid. The penalty and the interest go whole to the owner,** without a fee (16).
3. **The transfer is made after receiving.** An advance is accepted after a confirmation, and the month shows how much was advanced (19).
