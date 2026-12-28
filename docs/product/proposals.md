# Proposals

**Status, 2026-12-27: written with its code, waiting for review.** Behind `PROPOSALS_ENABLED`, on in production since PR 237. The list of Início (criteria 30 to 37) is behind `PROPOSALS_ON_HOME_ENABLED` too, also on.

Marks: **[R]** our choice, the most conservative one, for Luan to confirm. **[confirmar]** waits for a lawyer.

## Goal

In a deal, the broker knows which offer is open, for how much, on what conditions and until when, and which one was accepted, refused or answered with a counter-offer.

## What a proposal is

**The record "Proposta" of the timeline, with a state** [R]. It is the same line that exists today, in a deal, plus who made it, a deadline and a state. So the timeline, the access, the departure of a broker, the erasure and the export go on with one kind of record.

**It is a note of the broker about what the parties said.** The product sends nothing to anybody, asks nobody to sign, and no text of it says that the offer binds, holds or guarantees anything. Whether "Aceita" on the screen needs a notice of its own [confirmar].

## Out of scope

Sending, signing or a document of the proposal; a message that reminds of the deadline (Início only shows it, criteria 30 to 37); proposals of a customer without a deal; payment plan in fields; typing the day of the proposal; choosing which buyer or owner made it, when there are several; a page with the open proposals of every deal, apart from the block of Início; the state in the chat.

## Criteria

### Registering

1. "Registrar proposta", in the block "Propostas" of the deal, asks: who made it (buyer or owner), the amount, the conditions (optional, up to 2,000 characters) and the deadline (optional [R]).
2. The deadline is a day of São Paulo, and that day still counts. It is never before the day of the proposal.
3. More than one can be open at the same time [R]: a buyer may improve an offer before the answer. Nothing is withdrawn alone.
4. The proposal is of the moment it is registered. The form shows no date, so a device with a fast clock registers it at the time of the server. The same form sent twice, or without an answer, registers one proposal.
5. The state is **open**, **accepted**, **refused**, **withdrawn** or **countered**. An open one whose deadline passed reads as **expired**: this is calculated when it is read, and nothing writes it.

### Answering

6. "Registrar resposta" on an open one asks what happened: accepted, refused, withdrawn by who made it, or counter-offer. None comes chosen.
7. A **counter-offer** is another proposal, of the other side, with its own amount, conditions and deadline. Registering it and marking the first as countered is one thing: both are saved or none.
8. An expired one can still be answered, or have its deadline changed [R]: the answer may have come in time and been written down later.
9. **One accepted at a time** in a deal. Accepting another answers 409, also when two people accept two of them at the same moment. The first one has to be undone.
10. Two people answering the same proposal at the same time: the first counts, and the second reads 409 and the current state.
11. An answer sent again because the reply was lost is saved once and gives the same result, also when both arrive together. The same code on another proposal answers nothing: 404.
12. **"Desfazer resposta"** takes an accepted, refused or withdrawn one back to open. A countered one goes back only after its counter-offer was removed.
13. Who may register in the deal may answer and undo, also the proposal that a colleague registered [R]. Changing or removing one is still only of its author, the owner or an admin.
14. Only an open one is changed or removed. An answered one has to be undone first, also by a page from before this change. Who made it and the kind never change: remove it and register again.
15. **Accepting changes nothing else.** The deal is not closed, its stage and amount stay, and the other open proposals stay open. The screen offers "Usar este valor no negócio", and the person decides.

### Where it shows

16. "Propostas" is the first block of the deal: the accepted one, then the open ones, the newest first, then the expired. The others are behind "Ver as outras".
17. The timeline has each proposal with its state of now, and one line for each answer and each undoing, with who did it and when.
18. An answer counts as movement of the deal.

### The proposals of today

19. The lines "Proposta" already registered have no state. They stay in the timeline as they are, can be changed and removed as today, are not in "Propostas", and nothing converts them: nobody knows whether they are still open.
20. "Registrar contato" and the result of a follow-up still register such a line.

### Departure of a broker

21. Both kinds hold a deal in progress, once, for who registered them. **The state changes nothing in it** [R]: a refused, withdrawn, countered or expired one goes on holding as a line of today does, and undoing holds nothing anew. Removing it ends the hold of its author, as today. So the commission of a deal held by a proposal is asked and answered in the same way.
22. What goes with the broker is as in every record: theirs goes with amount, deadline and state, and with the conditions only when nobody of the deal is left out; the one of a colleague goes only as kind and day, without a state. An answer that the broker gave goes whole when the proposal is theirs. When it is of a colleague, or was removed, only its kind and day go, with neither amount nor outcome: "Proposta respondida" †. The answers given by the others stay. The tie between an offer and its counter-offer does not go: it is an id of the agency.

### Access, privacy and records

23. Who sees the deal sees its proposals, also without seeing the customer. Nothing in them names a customer, except what somebody types in the conditions. Another account never sees or changes any of it: 404.
24. The audit says who did what, with amount, state, who made it and deadline. Of the conditions, only that they changed.
25. The export of a customer brings the proposals as it brings the records of the deal, only when nobody else is in it, now with who made it, the deadline and the state.
26. Erasing the last person of a deal erases the conditions. Amount, dates and state stay, as the amount of the deal does. After it nobody answers or registers a proposal there: 409.
27. Merging two customers changes no proposal. Restoring a removed customer neither. A restored backup has them with the timeline.
28. The chat reads a proposal as today: kind, amount and text, without the state.

### Switch

29. With `PROPOSALS_ENABLED` off, the block is not there, `/api/me` has no `proposals_enabled`, the API refuses to register, answer or list proposals with a state, and the ones saved show in the timeline as plain lines, without a state. The answers already given stay in the history. The locks of criterion 14 still hold. Turning it off erases nothing, and turning it on again brings the states back.

### On Início

30. **"Propostas abertas"** †, a block of Início, lists the open proposals of the deals that the person sees, each with the customer, who made it, the amount, the deadline and a link to its deal. The person answers it in the deal: the block has no button for that.
31. **Which ones:** the proposals with a state, still open, of a deal in progress. A closed, lost or removed deal is out, and so is a proposal answered or removed. Reopening the deal brings its proposals back.
32. **Who sees:** the rule of the deals. In an agency, a broker sees the ones of the deals they attend, and owner and admin see all. Another account never sees any. It needs `customer:read`. The customer shown is the one on the card of the deal.
33. **Order** [R]: first the ones still in time, the nearest deadline on top; then the expired, the last to expire on top; then the ones without a deadline, the newest first. Why: an expired proposal that nobody answered never leaves alone, and old ones on top would hide the one that ends today.
34. An expired one says so with words and an icon, never only with a colour. Expired is as in criterion 5: the last day still counts.
35. Five at a time, with "Mostrar mais". The number of the block is of all of them.
36. With nothing to show there is no block. When the reading fails, the block says so and offers to try again.
37. **Switch.** The block needs `PROPOSALS_ENABLED` and `PROPOSALS_ON_HOME_ENABLED`. With either off, it is not there, nothing is asked for, `/api/me` has no `proposals_on_home_enabled`, and the API answers 404.

A deal whose people were all erased is out [R]: nobody can answer a proposal there (criterion 26). The chat does not read this list, as it does not read the state (criterion 28).

## To confirm with Luan [R]

- On Início, the expired proposals come after the ones still in time, and not on top.
- The deadline is optional, and an expired proposal can still be accepted.
- A refused proposal still holds the deal when the broker leaves the agency, as every proposal does today.
- A colleague who attends the deal may answer the proposal that another one registered.
