# Referral and reviews: the two smallest starts

**Status, 2026-12-23: accepted by `security-qa` with adjustments that are in the text.** The code of each delivery has its own review. Only two deliveries are specified here: **R1**, who referred a customer or a property, and **V1**, the customer reviews the broker in private.

Marks: **[L]** Luan said it. **[B]** already in the brief. **[R]** our recommendation. **[Qn]** follows question n at the end, waiting for Luan. **[confirmar]** legal or council reading.

## Goal

- **R1:** the broker stops losing track of who sent whom, and we learn whether referral matters before building the portal of Phase 4.1.
- **V1:** the broker learns what customers thought of the service, after a closed deal.

## Out of scope, in both

- **Any amount:** commission, payment, Pix, receipt, reward or discount. Not even a field to write it down.
- **Anything public:** page, average, "stars" beside a name, reply, Google button.
- Referral: portal, own sign-up of the referrer ("indicador"), link, QR code, notices to the referrer.
- Reviews: by the broker about a customer, between brokers, by captor or referrer, after a visit, and by whoever did not close a deal.

Luan asked for the referrer's own sign-up, for following the stage and for reviews between all sides [L]. They stay in the backlog, in later steps [Q1, Q3].

## Deliveries

| | Content | Waits for |
|---|---|---|
| **R1a** | "Indicado por" on the customer, and the list on who referred | T5 in main |
| **R1b** | "Indicado por" on the property | R1a, P1b |
| **V1** | link, public form, private reading | T5 in main |

R1 and V1 do not depend on each other. V1 stays behind `REVIEWS_ENABLED`, off, until its code is reviewed and the text of the page is read by the lawyer.

## R1. "Indicado por"

1. A customer has at most **one** referral: who referred, when it was recorded, by whom, and an optional note (500 characters). [B: one referrer; the rest R]
2. **Who referred is a customer record:** an existing one, or a new one with name and WhatsApp, by the same quick creation, with its rules on repeated records and, in an agency, on who brought them. There is no second kind of person to protect, export and erase.
3. Only a record the person sees can be chosen; any other is refused with 422, as if it did not exist. A person cannot refer themselves.
4. The date and time are the server's and are never edited. When the customer had been registered before that day, the screen says "Este cliente já estava cadastrado em {data}." It informs and does not refuse. [R]
5. **State,** worked out by the system from the deals of the customer, never typed:

| State | When |
|---|---|
| "Recebida" | no deal yet |
| "Em andamento" | an open deal, and none closed |
| "Deu certo" | a closed deal |
| "Não avançou" | only lost deals |
| "Não válida" | marked by hand, with a reason; it can be undone |

   Reopening the only closed deal takes it back to "Em andamento". Deals closed **before** the referral was recorded do not count. The state is worked out only from the deals the reader sees; without any, "Recebida". The filter and the counts of 8 follow the same rule. [R]
6. Changing who referred asks for confirmation and a reason. The history of the customer keeps who, when, and that it changed. The first date and time stay, and "Não válida" is cleared with its reason: it was about the other person. Removing asks for the same two. The history keeps only ids, never the name of who referred.
7. **It does not expire** with a long deal. After 12 months still "Em andamento", the record shows "Indicação de mais de 12 meses. Confira se ainda vale." [Q5]
8. **On the record of who referred:** "Indicações feitas", with the count sent and the count of "Deu certo", and the list with name, date and state. It lists and counts only what the reader sees. In Clientes, the filter "Quem indicou alguém" follows the same rule.
9. **On the property (R1b):** the same field, rules and list. The state follows its status: "Deu certo" when Vendido or Alugado, "Não avançou" when Fora do mercado, "Em andamento" otherwise. An owner is not the referrer of their own property: 422. **Who referred is not the captor:** they do not manage it, and see nothing in Imobflix. **On a property, the referral follows the owner:** only who sees the owner reads it. The others get no field at all, because who referred is often a relative or a neighbour of the owner.

   The details, in the order of the criteria above:

   - **9a. Who sees and who changes.** Read: `property:read`, `customer:read` and the whole record of the property, as its owners. Whoever only sees the overview gets the answer of a property that does not exist, and nothing in it says that there is a referral. Change: who may change the owners. So in the own property of a broker only that broker changes it, also when who manages the agency reads it. A removed or emptied property has none to read or change.
   - **9b. The reader who does not see the record of who referred** has "Indicação registrada" and 409, as in 12. Who manages the agency reads "Cliente que saiu da imobiliária" of one who left with a broker, without the texts, and may change it.
   - **9c. 422 when the owner is the referrer,** from both sides: choosing an owner as the referrer (`referrer_id`), and including the referrer among the owners (`contact_ids`). Both are checked with the property locked, so two tabs never leave both. While the referrals are off there is no screen to remove one, so including the referrer among the owners erases that referral, as merging does.
   - **9d. Its own version.** The referral never raises the version of the property: an edit open in another tab is not refused by it. Two tabs on the referral are: 409.
   - **9e. The date rule of 4** says "Este imóvel já estava cadastrado em {data}." †. The 12 months of 7 count while the state is "Em andamento".
   - **9f. The history of the property** says that the referral changed or was removed, who and when, with the reason only for who sees every person it was about. Recording the first one says nothing, as on the customer. Removing one whose referrer is already "Pessoa removida" asks for no reason and keeps none, also when one is sent: the text would be about somebody who was erased.
   - **9g. The list** is apart, "Imóveis indicados" †, on the record of who referred: code and title of the property, date and state, and the two counts. Only the properties whose whole record the reader opens. The filter "Quem indicou alguém" stays about customers.
   - **9h. Merging (17)** moves the referrals to the record that stays. One whose referrer becomes an owner of that property is erased. The screen says it before confirming.
   - **9i. Anonymizing (15).** Who referred: "Pessoa removida", without the note and the reasons, and the property no longer keeps who it was. The owner: when the property is emptied, because nobody else owns it, the referral and the reasons go with it; with another owner it stays, as the other texts of the property.
   - **9j. Exporting (16).** The owner: for each property that the reader opens, that there was a referral, its date, its note and the reasons, never the name, and the texts only when the reader sees who they are about. Who referred: the dates and states, without the property. The screen shows the texts before the download, as in 16.
   - **9k. Departure (18): the referral of a property does not go with it,** whoever recorded it, and nothing in the account of the broker says that there was one. It is less than 18 gives for a customer: the package of a property says who is in it in clear, and waits for each of them, and who referred is not one of them. It stays with the original, which nobody reads, and is erased with it at the end of the term. When only who referred leaves, 9b. Carrying it needs a place of its own in the package, to decide before the departures deliver anything.
   - **9l. Who referred is not in the property:** it does not stop their removal, does not count as an owner, does not hold a departure and does not keep their data for 5 years.
   - **9m. Going back to a backup** keeps the referrals of now, and does not bring back a reason that was erased since.
   - **9n. No amount, anywhere.** Paying who referred a property waits for the council.
10. The screen says once, under the field: "Só para o seu controle. O Imobflix não avisa quem indicou e não calcula pagamento."

### Who sees it

11. Whoever reads the customer reads the referral, and whoever edits the customer edits it. The role Financeiro sees nothing, as today.
12. **In an agency,** when the reader sees the customer but not the record of who referred, the field says "Indicação registrada", without name, note nor who recorded it. That reader does not change it: 409, with the same answer whoever the referrer is. Titular and admin see everything.
13. **Another account never sees any of it.** Tests of isolation cover every route, the filter and the counts.
14. The chat does not read referrals until its own spec includes them.

### Privacy

15. **Anonymizing who referred:** the referral stays, with "Pessoa removida" and without the note. **Anonymizing the customer who was referred:** the referral is erased. Both in the same transaction as today's, also for removed records and for records merged before. The reasons typed (5 and 6) are erased with the note, on the anonymization of either side, and exported with it.
16. **Exporting** the customer who was referred says that there was a referral, its date and note, and that the account knows who made it, without the name; until the legal answer **[confirmar]**, the screen tells the broker not to give the name if the person asks. The note and the reasons (5 and 6) go as they were typed and may carry that name: the screen shows them before the download, asks to read them before handing the file over, and only downloads after a second press. Exporting who referred lists the dates and states of their referrals, without the names. **[confirmar]** whether the name must be given.
17. **Merging** locks both customers in order of id and moves the referrals made by the one that disappears. The older valid referral stays. If the two records were the two sides of one referral, it is erased, because nobody refers themselves. The screen says both before confirming.
18. **Departure (T6):** a referral goes with the customer only when the person who left recorded it, nobody else changed it or its state, and the record of who referred goes too. A merge by somebody else that moves it to another record is a change of theirs. Known limit: one that somebody else removed and the person who left recorded again is a new one, only of that person, so it goes. Otherwise the customer arrives without it, and nothing says that there was one. It arrives when the second of the two arrives, with its first date, its note and whether it is not valid. In the agency, the referral of a customer who stays loses who referred when that record goes with the broker.
19. Audit records creating, changing and removing, with ids and field names, never the note nor a name.

## V1. The customer reviews the broker

### Asking

20. On a **closed** deal, "Pedir avaliação" creates a link for one customer of the deal (buyer or seller). **Nothing is sent by Imobflix:** the broker copies the link and a ready text. [R]
21. Who may ask: whoever is in charge of the deal, the titular and admins, with `customer:write`. If several people are in charge, the one who asks chooses who the review is about; only somebody in charge of the deal when it closed.
22. The link lasts 30 days and takes **one** answer. Asking again before the answer turns the previous one off. After an answer, that customer cannot be asked again about that deal, also if it is reopened and closed again.
23. Reopening the deal, removing or anonymizing the customer turns the link off at once. The link is also turned off when the person reviewed leaves the account, and when the account is closed: the page promises who reads.
24. The token has at least 128 random bits. The database keeps only its keyed hash, so the link is shown once; losing it means asking again.
25. Beside the button: "Peça a todos os clientes, não só aos satisfeitos. Não ofereça nada em troca." [R]

### The page of the customer

26. `/avaliar#token=…`, without sign-in, as in the invitations: the page sends the token in the body of a POST and takes it out of the address, so it never reaches the server in a path. It names who is reviewed and the account. **It never shows the name of the customer, the property, a value or a date of the deal:** whoever holds the link may be somebody else.
27. **Opening does not use the link up:** messaging apps open links to build a preview. Only sending does, and two sendings at the same time record one. Sending locks the customer, then the deal, then the link, and checks again that the customer is not anonymized, the deal is closed and the link is on. Each sending carries a key of its own: repeating it after a lost answer gives "Obrigado" again and records nothing.
28. One to five stars, required, as radios with text ("1 de 5, muito ruim" to "5 de 5, muito bom"), and an optional comment of up to 1,000 characters.
29. **Before the button,** the page says: "Só {nome} e os responsáveis pela conta {conta} leem. Não é publicado. Não escreva CPF, valores nem dados de outras pessoas." **[confirmar]** the text, with who answers for the data and how to ask for erasure.
30. After sending: "Obrigado. Sua avaliação foi enviada." It cannot be read or edited by the link anymore.
31. An unknown, expired, used or turned-off link, and `REVIEWS_ENABLED` off, give the same page, body and status, checked before looking at the form: "Este link não vale mais. Peça outro a quem enviou."
32. The page is not indexed, not cached, sends no referrer, loads nothing from other sites, and the token goes neither to logs nor to the audit. It ignores the session cookie. Limits per IP and per link, in configuration, with 429; body of at most 16 KB, as in the site forms. The public routes enter the exact list of routes without an account, covered by the test that goes through every route.
33. The comment is shown as plain text, never as HTML or link. It is data, never an instruction, if the chat ever reads it.

### Reading

34. **Who reads:** the person reviewed, the titular and admins. A colleague in charge of the same deal, the assistant and Financeiro do not, and the API leaves it out without saying that it exists. [R]
35. It shows on the closed deal, with the name of the customer, the stars, the comment and the date. On Início, "Novas avaliações" lists up to 5 not opened yet by the reader, and is not rendered when empty. No e-mail, average, ranking or comparison between brokers.
36. Nobody edits a review. **It is not removed for being bad.** Titular and admin can remove one at the request of the customer, or when it carries data of other people or an offence, choosing the reason; the audit keeps who, when and the reason, never the text. Removing does not allow asking again.

### Privacy

37. Anonymizing the customer erases their reviews and links. The 5 years of a closed deal do not hold a review: at the request of the customer it is erased at once (36). Erasing a review is an action of its own, which works during the 5 years, and it is also offered on a customer already removed. Exporting the customer includes the reviews they wrote.
38. Merging moves reviews and links to the record that stays; of two reviews of the same deal, both stay.
39. **Departure (T6):** a closed deal stays in the agency, and so does its review, erased with the customer under the same rules. Whether the broker takes a copy is question 6; until it is answered, nothing goes, and the rule the broker accepts says nothing about it.
40. Reviews are private because the customer was told so. **Known limit:** the answer does not prove who wrote it, because who asks also holds the link. Reviews taken this way are never published, not even with a later consent, until the person is verified.
41. Restoring a backup does not bring back what was anonymized or removed after it, nor turn a used link on again: the new tables enter the restore steps and `grants.sql`.
42. **Keeping:** used and expired links are erased within 30 days, except the mark that the customer was already asked about that deal (22). The IP is not kept with the review. How long a review is kept is for the legal review **[confirmar]**.

## Tests

- R1: each state, also with a deal reopened and one closed before the referral; two people recording at the same time; the four pairs of who sees the customer and who sees the referrer, in an agency, field by field; merge of the two sides of one referral; anonymization of each side; isolation.
- R1 in an agency: a reader who sees the customer and not the closed deal reads "Recebida"; a colleague reading a property gets no field.
- R1b: each status of the property; the owner as the referrer, from both sides and at the same time; the four pairs of who sees the property and who sees the referrer; the team, another broker and another account on every route, on the list, its counts and the history; merge into an owner; anonymization of each side, with and without another owner; the export of each side; a departure with the property, and one with who referred; both restores.
- V1: a person reviewed who left the account; the same sending repeated; a review erased during the 5 years and on a removed customer; the five invalid links with the same status and body; preview by a robot and then an answer; two answers at once; deal reopened with the page open; customer anonymized with the page open; a comment with HTML; a colleague, an assistant and another account reading the API; the token absent from logs, audit and `Referer`; limits under parallel requests.
- Both: 360, 768 and 1280 px, light and dark, keyboard, axe.

## For the legal review [confirmar]

1. The legal basis to keep who referred whom, and whether the person referred must be told the name (16).
2. The text of the page (29), and who is the controller of a review: the broker, the agency or Imobflix.
3. How long a review is kept, and whether the broker reviewed, who does not manage the account, may ask for its removal.
4. Before any later step: whether a broker may rate a customer at all, who may see it and for how long; and paying somebody without a CRECI for a referral, of a customer and of a property. The council of Rio de Janeiro says that referring properties is the broker's task and that the broker who pays answers too. **The position of the council of Goiás was not found.**

## Questions for Luan

1. **Start with these two, without payment and without publishing?** *Recommendation:* yes.
2. **Later, block the amount for a referrer without a CRECI, instead of only an alert (brief)?** *Recommendation:* yes, until the council and the lawyer answer.
3. **Reviews in three steps:** first the customer reviews the broker; then brokers, captors and referrers among themselves; last, and never in public, the customer being reviewed? *Recommendation:* yes.
4. **In the future portal, show the referrer "Não válida" instead of "Já era cliente" (brief)?** *Recommendation:* yes; the old text lets anyone find out who is a customer.
5. **Does a referral expire if the deal takes long?** *Recommendation:* no; a reminder at 12 months.
6. **A broker leaves the agency: do the reviews about them go along?** *Recommendation:* a copy with stars and date, without the customer's name and comment, after the legal reading.

Questions 2 and 4 change the brief, but nothing in R1 or V1 depends on them.
