# Rental funnel

**Status, 2026-12-28: written with the code of its first delivery. Luan has not read its texts yet.** On by itself; `RENT_FUNNEL_ENABLED=false` turns it off in an emergency. It is P4b of `properties.md` (criteria 62 to 64).

Marks: **[R]** our choice, the most conservative one, for Luan to confirm. **[confirmar]** waits for a lawyer. **†** a new text that Luan has not read.

## Goal

A broker who also rents follows the rentals on a board of their own, with the steps of a rental, and without mixing rents with sale prices.

## What a rental deal is

**A deal whose stage is of the rental funnel.** `customers.stages` says the funnel of each stage, `sale` or `rent`, and the deal has no field of its own for it. So a deal is always in exactly one funnel, and there is nothing to disagree.

Everything else is the deal of today: customer, participants, timeline, follow-ups, documents, checklist, labels, people in charge, access.

## Deliveries

1. **This one:** the second funnel, its board, its list, its settings, creating a rental deal, moving it, and ending it as Alugado or Perdido.
2. **Later:** criteria 40 to 45.

## Criteria of the first delivery

### The two funnels

1. An account has the funnel **Vendas** †, which is the one of today, and **Aluguel** †.
2. No stage, name, order, card or deal of today changes. Every stage that exists is of Vendas.
3. Aluguel starts with **Novo, Em contato, Visita, Proposta, Análise cadastral, Contrato, Alugado and Perdido**. They are created the first time that somebody reads the stages with the switch on.
4. Novo, Alugado and Perdido are fixed, as Novo, Fechado and Perdido are in Vendas. The others are renamed, reordered, removed and added.
5. Each funnel has its own limit of 20 stages, and its own names: both may have a "Visita".
6. A deal does not go from one funnel to the other: the API answers 422, and the screens never offer it. Who chose the wrong funnel creates the deal again.
7. For a captor (`properties.md` 55), Análise cadastral reads as Documentação, and so does Contrato. No rental deal has a linked property yet, so nobody reads it in this delivery.

### Board and list

8. Negócios has the choice **"Vendas" / "Aluguel"** †, and it is in the address, so a link and the back button keep it. Without a choice it is Vendas.
9. The choice is for the board and for the list. The filters of customer, person, label, source and property stay when it changes; the one of stage is cleared, because the stage is of the other funnel.
10. The board of each funnel has only its stages and its deals, with its own counts.
11. An account without a rental funnel sees no choice, and the page is the one of today.
12. Places that list the deals of a customer, of a person or of the day show the deals of both, each with the name of its stage: customer page, Início, chat.

### A rental deal

13. "Novo negócio", in Aluguel, creates the deal in the Novo of Aluguel, or in the stage of the column where it was typed. From any other place it creates a deal of Vendas, as today.
14. The customer wants **"Alugar"** † or **"Colocar para alugar"** †. The saved values are the ones of today (`buy`, `sell`).
15. The roles read **Inquilino, Outro inquilino and Proprietário** †. The saved values are the ones of today. The guarantor waits for the second delivery.
16. The value is the rent of a month: **"Aluguel por mês"** †. The screens show no field of fees in a rental.
17. **No link with a property, a development or a unit** [R]. The API answers 422, and the screen has no button for it. The property is typed. Why: a link takes the sale price, reserves a unit, makes the captor follow the deal, and is written in the closing. None of it is right for a rental before "Registrar locação" is part of it.
18. The proposal, the visit, the follow-ups, the documents and the checklist work as in Vendas. The proposal says "comprador" today, and in a rental it says **"inquilino"** † on the block of the deal and in the timeline of its page. The timeline of the customer and Início, which do not know the funnel, keep the words of a sale in this delivery.

### Ending

19. **Alugado** asks only for the day [R]. It asks for neither the title of the property, nor the documents of the people, nor the fee, and refuses them: 422. It needs `deal:close`, as Fechado does.
20. It registers **no rental** and creates **no commission** in Financeiro. The screen says both.
21. **Perdido** works as today. "Comprou com outra pessoa" reads **"Alugou com outra pessoa"** †.
22. An ended rental is reopened as a sale is, and goes back to a stage of Aluguel. No reversal goes to Financeiro, because nothing went there.
23. The people of a rental marked as Alugado are kept for the same five years as the ones of a sale [R] [confirmar]. It is the longer time, so nothing that has to be kept is lost while a lawyer has not answered.

### Settings

24. `/configuracoes/funil` shows **"Etapas de aluguel"** † under the stages of today, with the same actions and the same permission, except the choice of what the captor reads: no captor follows a rental deal yet (17). An account without a rental funnel does not see it.
25. The audit of a stage says that it is of Aluguel. The one of Vendas is as today.

### Departure of a broker

26. The rules of `accounts-and-team.md` are the same in both funnels. A deal of Aluguel in **Contrato** is held at a departure, as one in Documentação is [R]. One in Análise cadastral is not, by the stage alone.
27. The package of who leaves says the funnel of each deal. In the account that receives it, the deal goes into the stage of the same kind and name of the same funnel, or into Novo of it. **The rental funnel is created there also with the switch off**, because the deal has to arrive somewhere. A package from before this change is of Vendas.

### Numbers, chat, site and privacy

28. The cards of the dashboards count **only Vendas** [R] until the second delivery: a rent of R$ 2.000 in the same sum as a sale of R$ 500.000 would say nothing. The gallery says that these cards are of sales †, and a card offers no stage of Aluguel.
29. A visitor of the site always enters Vendas, as today. An open rental deal of the same person does not hold the new interest.
30. The chat reads the deals of both, and each stage and deal of Aluguel says so.
31. The export of a customer brings the rental deals with their funnel. The erasure, the merge and the closing of the account treat them as every deal.
32. Another account never sees a stage or a deal of this one: 404, or the 422 of a stage that does not exist.

### The switch

33. **Off and never used:** no rental stage is created, the API gives the answers of today, `/api/me` has no `rent_funnel_enabled`, the board of Aluguel answers 422 and no screen changes.
34. **Turned off after some use, it closes only the entrance** [R]. Nobody creates a rental deal: 422. The rental deals that exist keep everything: board, list, page, moving, ending, reopening, follow-ups, settings of the stages. Hiding them would leave customers without an answer, and moving them to Vendas would mix rents with sale prices.
35. When the account has no rental deal left, the funnel stops showing.
36. Nothing is erased. Turned on again, it comes back with the names and the order that the account gave it. A removed rental deal that is restored brings the funnel back with it.
37. **After the first use, the way back is the switch and never an image from before this change.** That image does not know the column, and would read both funnels as one. The migration itself is safe with the previous image running: a stage written by it is of Vendas.
38. A backup from before this change is restored as it is: every stage is of Vendas.

### Data

39. One column, `customers.stages.funnel`, `sale` by default. The unique kinds and the unique names are per account **and funnel**.

## Criteria of the second delivery

Not built. They wait for the approval of the first.

40. Dropping a card on Alugado opens **"Registrar locação"** of the property, with what the deal already has, and marks the deal as Alugado only when the rental is saved. "Só marcar como alugado" goes on being possible.
41. A rental deal links a property that is for rent. It takes the rent, never the sale price, and the captor follows it.
42. The guarantor is a role of the deal, and is a customer record.
43. An interest in renting that comes from the site enters Novo of Aluguel, linked with its property (`broker-site.md` 359, D2). With the switch off, it enters Vendas without the link, as today.
44. The cards of the dashboards choose the funnel, and rents and sales are never in the same sum.
45. The commission of a rental, with rules of its own (`properties.md`, P4c).

## Every place that assumed one funnel

| Place | What it does now |
| --- | --- |
| Unique kind and unique name of a stage | per account and funnel (39) |
| First stages of an account | the seven of Vendas, and the eight of Aluguel only with the switch on (3, 33) |
| Limit, order, new stage, "someone changed the funnel" | per funnel: changing one never answers 409 for the other |
| New deal without a stage | Novo of Vendas |
| Board | one funnel, Vendas without a choice; list and records of a customer read both (12) |
| Moving, losing, closing, reopening | stages of the funnel of the deal (6) |
| What is missing to close | nothing is asked in a rental (19) |
| Event of the closing, which makes the commission | not sent for a rental, also in the reopening (20, 22) |
| Conclusion in the history, retention of five years, notices to the owner, end of a hold | the same record as a sale, without an amount (23) |
| Site lead: Novo and the open deal that holds the interest | only Vendas (29) |
| Departure: what holds, package and arrival | 26 and 27 |
| Dashboards | only Vendas (28) |
| Export of a customer, audit, chat | say the funnel of Aluguel (25, 30, 31) |
| File with the customers and deals of the account | says the funnel of each deal, in the words of a rental (`account-export.md`, 19) |
| Restore scripts and `columns.txt` | the new column; an old backup is Vendas (38) |
| Captor who follows a deal, reservation of a unit | need a link, which a rental does not have (17) |

## To confirm with Luan [R]

- The second board and the names of its stages.
- A deal in Contrato is held when its broker leaves the agency.
- Turned off after some use, it closes only the entrance.
- The dashboards count only sales until the second delivery.
- Alugado only marks the deal: neither the rental nor the commission is registered.
