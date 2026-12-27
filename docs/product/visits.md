# Visits

**Status, 2026-12-27: written with its code, waiting for review.** Behind `VISITS_ENABLED`, on in production since PR 237.

Marks: **[B]** in the brief. **[R]** our choice, the most conservative one, for Luan to confirm.

## Goal

The broker schedules a visit to a property with a customer, sees it on the day, and writes down in a few seconds whether it happened and how it went.

## What a visit is

**A follow-up with a mark, not a second kind of commitment** [R]. The brief asks for the kind "visita" in the timeline and for the agenda, and for nothing else about visits. So a visit is in the same list, with the same person in charge, late mark, access and hand-over. In a page from before it, it reads as the follow-up "Visita: {lugar}" and nothing is lost.

## Out of scope

Reminder messages to the customer (the ones to the broker are in `reminders.md`); external calendar; route, map or duration; two visits at the same hour as an error; several properties in one visit; confirmation by the customer; scheduling from the page of the property; a list or a report of past visits; visits of who has no record as a customer; undoing a result already saved. The brief asks for none of them in this delivery.

## Criteria

### Scheduling

1. "Marcar visita" is in the Agenda, in the customer and in the deal. It asks: customer, property or place, day, hour, person in charge, deal (optional) and note (optional, up to 500 characters).
2. **The place** is a property of the account, chosen in a search, or a typed text. Without access to properties, only the text. In a deal, it starts with the property the deal already says, with its title cut to 191 characters; one that is leaving with its broker comes only as text. A property only for rent can be chosen too.
3. The hour is required [R]: a visit without one is a plain follow-up. It is the hour of São Paulo, as every day and hour of the product. A past day is accepted, as in a follow-up.
4. A property that is not of the account, that the person does not see, or that was removed, erased or is leaving with a broker is refused with 422, always with the same answer.
5. The title of the property is **copied** to the visit. Changing or removing the property changes no visit; the link goes when the property is removed or cannot be seen, and the text stays.
6. The same form sent twice, or without an answer, registers one visit.

### Changing

7. **Rescheduling** is editing the day, the hour, the place or anything else. With the visit changed elsewhere meanwhile, 409, and nothing is saved.
8. **Cancelling** asks for the reason (optional) and keeps the visit in the history as cancelled. A visit has no "Remover" on the screen [R]: a visit that was scheduled with a customer leaves a trace. The API still removes one, for the pages from before visits. **Limit:** "Desfazer" in such a page brings back a plain follow-up, without the property and the note.
9. A follow-up does not become a visit, nor the opposite [R].

### Result

10. "Concluir" asks what happened: "Aconteceu", "Não aconteceu" or "Foi cancelada". Required, with none chosen beforehand; and a short text, optional, up to 500 characters. "Aconteceu" is refused, on the screen and with 422, while the day of the visit has not come [R]: "O dia desta visita ainda não chegou. Se ela já aconteceu, corrija a data antes." On the day itself it is taken before the hour too. The other two are taken any day.
11. The result goes to the timeline of the deal, or of the customer when there is no deal, with place, day and hour. Only a visit that happened is of the kind "Visita"; the other two are notes [R], so that the timeline never says that a visit took place when it did not.
12. A result is saved once. A second one, or one over a visit that was rescheduled elsewhere, answers 409.
13. After it, the person can create the next follow-up, which is not a visit.

### Where it shows

14. In the Agenda, in the customer and in the deal, a visit is among the follow-ups, with the mark "Visita", the hour, the place and the note.
15. In "Para hoje" of Início, the visits of today come first and are never cut by the limit of the block.
16. As the "próxima ação" of a deal, it is the text "Visita: {lugar}".

### Access, privacy and records

17. Who sees, edits and receives a visit is exactly as in a follow-up. Another account never sees any of it.
18. The audit says who did what, which property by its id, and that the text or the note changed, never the words.
19. The export of a customer has the visit and the note. Erasing a person erases the text and the note; the id of the property stays, on no screen. Merging, restoring and the removal of a customer do as with follow-ups.
20. When a broker leaves with a customer, the visit goes with its text and note, without the link to the property, which stays with the agency.
21. The chat reads a visit as a follow-up, without the note.

### Switch

22. With `VISITS_ENABLED` off there is no button, `/api/me` has no `visits_enabled`, and the API refuses with 422 to schedule a visit. **It stops only new ones** [R]: a visit already scheduled goes on as a visit, with its mark, its required hour, "Cancelar visita" and its result, so that no edit nor "Remover" loses the property and the note. Turning it off erases nothing.

## To confirm with Luan [R]

- The hour is required.
- "Aconteceu" waits for the day of the visit.
- The switch stops only new visits.
- A cancelled visit stays in the timeline.
- The reminder before a visit is the one of every follow-up: `reminders.md`.
