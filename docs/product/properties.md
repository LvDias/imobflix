# Properties for sale and for rent, and the captor

**Status, 2026-12-23: P1a is closed and may be built.** P1b has its server built (`docs/adr/0004-owned-properties-transaction.md`), and P1c waits for T5 in main. P2 is closed: P2a may be built after P1a, and P2b after P1b. **P4a is approved to build, and P7 to be detailed** (Luan, 2026-12-24); publishing still waits for him. P3, P4b, P4c, P5, P6 and P8 are not approved to build. `security-qa` accepted P1 and P2 with adjustments that are in the text; the code of each part has its own review. Where a recommendation is needed to build P1, it is assumed by Maestro, Luan may revisit. The **[confirmar]** points wait for the legal review. Track: Full in every delivery (migrations, the owner's personal data, isolation).

Goal: a broker or an agency keeps its properties in one place, links them to deals, and whoever captured a property keeps control of it.

Sources: Luan's request of 2026-12-22 and his later answers, relayed; brief, sections 6, 8, 9 and 13; `accounts-and-team.md`; `phase-2.md`.

Marks: **[L]** Luan said it. **[B]** already in the brief. **[R]** our recommendation, not confirmed by him. **[M]** decided by the Maestro, reversible. **[Qn]** follows question n at the end. **[confirmar]** legal or council reading.

## What Luan said

1. Properties for sale now, already thinking of rent. We may build a proposal for rent, and he corrects it later.
2. The captor has a registration of their own and manages the properties they captured. A broker can also be a captor.
3. Only the captor decides whether each property appears to other agencies and brokers.
4. The captor follows the stage the customer is in, as the referrer does.
5. Properties stay with the agency when the sales authorization is the agency's. What the broker captured as a captor follows the captor.
6. Individual brokers and agencies have the same features.

## Words

- **Captor ("captador"):** the person who brought the property and looks after it. It is a role in a property, not a new role of a member.
- **Owner ("proprietário"):** the person or company that owns the property. Never the owner of the account, which the screens call "titular".
- **Authorization:** the owner's written permission to offer the property, and to whom it was given.

## Deliveries

| | Delivery | Useful alone because | Depends on |
|---|---|---|---|
| **P1** | Register, list, link to a deal. Individual accounts | the broker stops retyping the property in each deal and finds it by filter | nothing |
| **P2** | Photos, files and the authorization | a property can be shown and its authorization does not expire unnoticed | P1a for the photos, P1b for the rest |
| **P3** | Agency: who captured, who sees what, the captor follows the stage, departure | the team works on one stock without exposing the owner | P1, P2, T3, T6 (after its copy, T6c) |
| **P4** | Rent: P4a contract, dates, adjustment and ending; P4b funnel; P4c the month | an adjustment or an end of contract is not forgotten | P1b for P4a; P1c for P4b; rules of its own for P4c. Files after P2b |
| **P5** | Captor's own sign-up, and sharing with other accounts | the captor offers a property outside their account | P2, CRECI reading |
| **P6** | The captor follows the stage in another account | Luan's item 4, across accounts | P5, simplified stages of `referrals` |
| **P7** | Developments and floor plans (launches) | launches stop being typed text | P2 |
| **P8** | What publishing on portals asks of the property | the same property goes out without typing it again | P1, P2, the phase of the portals |

P2 and P4 can run in parallel. **P3 is a condition to turn agencies on** (`AGENCY_CREATION_ENABLED`), besides T6, the legal review and Luan's GO [Maestro]. Without it the properties stay hidden in agency accounts (criterion 3). P7 is in the brief and gets its own spec; its place in the order is question 1.

Only P1 to P3 are detailed enough to plan. P4 to P6 and P8 fix the rules that P1 cannot contradict, and are detailed again before their code.

## Who sees what

| | Property and photos | Exact address | Owner's name and contact | Owner's CPF and RG | Files and authorization, beyond its situation and dates |
|---|---|---|---|---|---|
| **Individual account** | | | | | |
| Titular, admin, broker | yes | yes | yes | masked, revealed with audit, as today | yes |
| Assistant | yes | yes | yes | no | no |
| Finance | no | no | no | no | no |
| **Agency** (P3) | | | | | |
| Titular, admin | all | yes | yes | masked, revealed with audit | yes |
| Captor of that property | theirs | yes | yes | masked, revealed with audit | yes |
| Other broker, agency's property | yes | no [Q3] | no | no | no |
| Other broker, broker's own property | only if the captor opens it to the team [Q2] | no | no | no | no |
| Assistant | as the other broker | no | no | no | no |
| **Another account** (P5) | only if the captor shares it [L] | no | no, until the captor releases it | never | never |

"Registry number" follows the column of CPF and RG. Private notes: whoever has `property:write` in an individual account; in an agency, only titular, admin and the captor.

"Exact address" is street, number, complement, block, unit, postal code and the reference points. Everybody who sees the property sees the city, the neighborhood and the name of the condominium.

## P1. Register, list, link to a deal

### Three parts

| | Content | Criteria | Starts |
|---|---|---|---|
| **P1a** | module, permissions, registration, code, price with history, list, status, remove and restore | 1 to 12, 14, 22 to 25, 34; 13 by address; 18 for what is kept in history, audit and logs; 33 without the deal | now |
| **P1b** | owners, registry number, export, anonymization, merge | 13 by registry number, 15 to 21 | after T5 is in main |
| **P1c** | the link with the deal | 26 to 32, 35, 33 with the deal | after T5 is in main, before or after P1b |

- **P1a has no owner, no registry number and no deal,** in the API or on screen.
- **If P1c comes first,** `PROPERTIES_ENABLED` still waits for P1b, and P1b proves that closing a deal records the owners.
- **`PROPERTIES_ENABLED`,** missing or empty is off, and a value that is not `true` or `false` stops the API at startup. Off: the routes answer 404 and the menu entry does not appear. It is only turned on in production with P1b delivered. Before that, people would write the owner in free text, which an anonymization does not reach. [M]
- Journey of P1a: register a flat with only what is required, complete it, change the price twice, find it by filter, mark it as sold, remove and restore it.

### Fields by category

The screen and the API use this table.

| | Apartamento, studio, flat, loft, cobertura | Casa, sobrado, casa em condomínio | Sala, loja, laje, ponto comercial | Lote, terreno | Chácara, sítio, fazenda |
|---|---|---|---|---|---|
| Private or built area | m² | m² | m² | no | m² |
| Total or land area | m² | m² | m² | m² | **hectares** |
| Bedrooms, suites | yes | yes | no | no | yes |
| Bathrooms | yes | yes | yes | no | yes |
| Private bathroom, rooms, floors | no | no | yes | no | no |
| Parking spaces | yes | yes | yes | no | no |
| Floor (0 is the ground floor) | yes | no | yes | no | no |
| Year built, furnished | yes | yes | yes | no | yes |
| Name of the condominium | yes | only casa em condomínio | yes | yes | yes |

Square metres have up to two decimal places, hectares up to four, and no area is zero or negative. Suites are never more than bedrooms. Yes or no fields also accept "not informed". Accepting financing and exchange are for sale, in every category.

### Rules of access

1. Module `properties`, schema `properties`, with every read and write filtered by the `Actor`'s `workspace_id`. Tests prove that account A cannot list, open, edit, link or count a property of account B: 404 by id, 422 inside a body.
2. Permissions: `property:read` and `property:write` for titular, admin, broker and assistant; `property:manage` (remove and restore) for titular and admin, and for the person who registered it. Finance has none. A test covers each role.
3. In an agency account, the menu entry does not appear and the routes answer 404 until P3 is delivered, after the check of the account that the tab shows (409 `workspace_changed`, 422 `page_outdated`). Agencies are off today, so nobody loses anything. A `property_id` in a deal of an agency is refused, and "Imóveis" does not appear in the customer's record there. A test uses a person with one account of each kind.

### Registering

4. Only this is required: purpose, category, state (UF), city and neighborhood. The rest shows as "Falta preencher" and never blocks saving. [R]

    **Known limit:** on an iPhone, while the text of "Bairro" matches a suggestion, Enter on the keyboard may not save. "Salvar" works and nothing is lost. This comes from reading the code of WebKit and was not tested on a device: check it on a real iPhone.

5. **Purpose:** Venda, Locação or Venda e locação [L: both]. Sale has a price. Rent has monthly rent, accepted guarantees and the date it becomes available. Both have condominium fee and IPTU (monthly or yearly); in a sale they show apart, never added to the price [R]. Only the fields of the chosen purpose show. Money is in cents.
6. **Category:** the 17 of the brief (apartamento, studio, flat, loft, cobertura, casa, sobrado, casa em condomínio, sala, loja, laje, ponto comercial, lote, terreno, chácara, sítio, fazenda) [B]. It decides the fields, as in "Fields by category". The API refuses with 422 a field that the category does not have; changing the category asks before dropping what no longer fits. When the unit of the total area changes (m² to hectares, or back), the recorded number leaves with it and is typed again: nothing is converted, and "500 m²" never becomes "500 hectares".
7. Every category has address (street, number, complement, block, unit, postal code), three reference points (120 characters each), description (5,000) and private notes (2,000). All optional. The title has up to 200 characters. Accepted guarantees: caução, fiador, seguro-fiança, cessão fiduciária de quotas de fundo de investimento, and título de capitalização, which the law of tenancy does not list by name **[confirmar]**. [B, R] A new one enters later without breaking anything.
8. The title is written by the system from the fields ("Apartamento de 3 quartos, Setor Bueno") and can be changed. One fact, one place: when it was not changed by hand, it follows the fields. [B] The automatic title never has the address nor the name of the condominium, because it is copied to the deal, where other features read it. Without bedrooms it is category and neighborhood; without neighborhood, category and city. On a title changed by hand: "Não escreva nome, telefone nem o número do imóvel."
9. **Private notes** warn "Não escreva senhas nem códigos de alarme aqui." They are never shown outside the account, in any later delivery. The description may be shown outside one day, so it warns "Não escreva nome, telefone nem o número do imóvel."
10. Each property has a short code, unique in the account and never reused ("IM-0042"), for conversation and search. [R]
11. Changing a price keeps the history: old value, new value, who and when. [B] The first price is a line of its own ("Preço informado"), so a price informed and then changed twice has three lines.
12. When the description has a price, the screen warns that it will get old. It does not block. [B]
13. **Possible duplicate:** same postal code, number and complement, or same registry number ("matrícula"), as another property of the account. Block and unit are compared too when both properties have them, without accents or case, or every flat of a building would be a duplicate. So is the street, only where the postal code ends in 000, the single one of a town: elsewhere the code already is of one street, and "R. das Flores" is "Rua das Flores". The screen warns with a link; saving is allowed. [R] The registry number goes in the body of the request, never in the address, and the warning does not show it. The warning by registry number arrives with the owners (P1b).
14. Editing carries the version seen; a conflict returns 409 and nothing is overwritten, as in deals. **Kept from the start, for P3 and P5:** the membership, not only the login, of who registered the property and of who linked each owner, and who set each price.

### The owner of the property (LGPD)

15. The owner is an existing or new **customer record**, not a second registry: one person, one record [B]. A property has 0 to 10 owners. The form asks only for name and WhatsApp to create one, with the possible matches of today. Purpose and legal basis are chosen as for any customer; the origin gains the option "Captação".
16. Being an owner does not create a lead or a deal. The record shows "Imóveis" with the ones the person owns. A search of properties by the owner's name was left out of P1, and is criteria 16.1 to 16.8.

    **Search by the name of the owner**, approved by the owner of the product on 2026-12-27, behind `OWNER_SEARCH_ENABLED`, off:

    16.1. The search box of Imóveis also finds the properties with an owner whose name has the typed text, besides title, district, city, condominium and code. The other filters, the order, the pages and the total are the ones of the list, over the two together.
    16.2. The name is compared as the search of Clientes does: any part of it, without difference of accents, case or repeated spaces. Not by phone or e-mail.
    16.3. **Only an owner that the person sees in Clientes, of a property that they see whole.** So a property is never found by an owner when the person reads only its overview, which does not say the owner, not even when that owner is a customer of theirs. An owner brought by another broker finds nothing, not even in a property that names them to its captor [R]. One in Clientes removidos finds nothing. Without access to customers, the search is the one of before.
    16.4. **Nothing tells that there is a hidden one:** the answer, the total and the texts are the same for a name that nobody has and for one that the person does not see.
    16.5. No name goes to `properties` (criterion 17): the names are compared in the module of customers, which answers only ids, and nothing is stored.
    16.6. **The typed text is in no address:** it goes in the body of the request, and not in the address of the API nor of the page, because any text may be a name. So, with the switch on, a search does not come back with the page, in a link, in a reload or on returning from a property [R]; the other filters do. An address from before, with the text in it, still searches.
    16.7. The other places that list properties (the choice of a property in a deal, a visit or a message, the dashboards, the exports) go on as they are, and do not search by the owner.
    **Known limit, to be measured before the switch is turned on:** the search first reads the id of every customer the person sees with that name, without a maximum, because a cut would give a wrong total. A short text in a large account finds thousands. `DATABASE_URL=... cargo test -p app --release measure_the_search_by_owner -- --ignored --nocapture`, from `backend/`, prints the time of a page with 20,000 customers and as many properties, for a text that all of them have, one that a few have and one that nobody has.

    16.8. With the switch off, the search is the one of before, `/api/me` has no `owner_search_enabled`, and the route does not exist (404).
17. The data of the owner follow the rules of the customer record that exist today: CPF and RG masked, revealing audited, origin and legal basis recorded, export and anonymization. No copy of these data is stored in `properties`; a test looks for them in the schema and in the audit. The only exception is criterion 59, with an end date.
18. **The registry number is treated like a CPF:** with it anyone can ask the registry office for the certificate and read the owner's CPF and marital status. Only with `customer:document`, stored encrypted with a keyed search hash (HMAC), whose key is not in the database, masked, revealed with audit; the assistant never sees it. The history keeps price and status with their values; a change of address, registry number, notes or owner keeps only the name of the field and the ids. None of these values goes to the audit, the outbox, a log, a database error or a URL.
19. **Exporting** a customer includes the properties they own, removed ones too: address, registry number, prices, description, private notes and authorization data. Never the name, contact or data of another owner.
20. **Anonymizing** an owner removes the link in the same transaction. **If nobody else owns the property,** only this stays: code, purpose, category, city, status, prices with their history, and the deals. Everything else is erased, also title, description, reference points, condominium, neighborhood, areas and features, and in P2 every photo, original included, file and authorization. The title becomes the automatic one, the status becomes Fora do mercado, and the property takes no more edits, photos or files. **If another owner stays,** only the link and what is about the person alone are erased; address and registry number stay, because they are about the other owner too, and the confirmation lists these properties so that texts are reviewed by hand. It also covers removed properties and owners merged before. It also covers authorizations given by the person, in properties they no longer own. **Given by this person alone:** erased, data and file. **Given with others:** the person becomes "Pessoa removida" in it, and the signed file stays because it is the proof of the others; the confirmation lists every file that stays, to be reviewed by hand: all the files, Planta and Outro too, and all the signed files, also the ones given only by somebody else, of the properties that the person owns or gave an authorization for. It does not say who gave them, and marks the ones of removed properties, which do not open. The photos that stay are only counted, by property ("12 fotos"). It also counts, by property, the authorizations that will be erased, with how many of them have the signed file, and the ones given with others, that stay without the person. **Only what was shown is erased:** the preview has the ids of the properties that nobody else owns and of the authorizations that go, and anonymizing takes them back. When it would erase a property or an authorization that is not among them, it answers 409 `conflict` and nothing changes, after the role, the customer and the name are checked; the screen reads the preview again. One less than the list is accepted, and a missing list counts as an empty one. **Limit:** a signed file replaced in the same authorization after the preview goes with it, without a new notice, because the id is the same. So does a photo, a file or a text put in the property after the preview. **A request to erase has no such answer:** the routine applies what is true on its day, and the screen of the request says so. The screen says "Se precisar, troque antes estes arquivos por uma cópia sem os dados desta pessoa." It says it also when the property is about to be left without an owner: it closes then, and nothing can be replaced any more. **Limit:** a former owner who gave no authorization is not found, and neither are the files of the property they sold. When an authorization that stays loses who gave it, its signed file is renamed "Autorização assinada", with its extension, because the name may have the one of who left; so are all the ones of a property left without an owner. "Others" are the people who gave it and were not anonymized yet; one merged into another customer counts as the customer that stayed. This rule prevails over the one of the property that nobody else owns: the authorization and its signed file stay when another person who gave it is no longer an owner. When the last person who gave it is anonymized, data and file are erased, even if the property has today other owners, who did not give it. A test goes through every column of the schema and fails when a new one is not decided. **[confirmar]**

    **The 5 years:** whoever owned a property when a deal linked to it closed is held for 5 years as a party of that deal is, also after leaving the property or the deal being reopened. The closing records the ids of the owners, and warns when no owner is in the deal. **[confirmar]**

    **The lock:** every write that adds an owner locks the customer first (`FOR SHARE`) and refuses one who is removed, merged or anonymized; the anonymization locks customers, then deals, then properties, in this order, in one transaction. Every edit of a property carries the version, and the anonymization moves it, so an old form cannot write the address back. A test does both at the same time. The erasure at the request of the person concerned (T5) follows the same path.
21. Merging two customers moves the properties, and the authorizations they gave, to the one that stays, in the same transaction. Removing a customer who owns a property is refused (409), as with deals and files today: take them out of the property first. Anonymizing and exporting work from Clientes removidos too.

    **Known limit:** removing the property, then its owner, and then restoring the property leaves an active property with a removed owner. The screen marks the owner as removed (`is_removed`), and anonymizing that customer still works.

    **History without an author:** a null `changed_by` means that the person left the account or that the owner of the property was erased, and the screen says "Autor não disponível".

### Status and list

22. **Status:** Disponível, Reservado, Vendido, Alugado, Fora do mercado. Changed by hand, with date and author in the history. Vendido needs a purpose with sale and Alugado one with rent: otherwise 422. [R]
23. The list is paginated and shows title, code, neighborhood, price or rent, main features and status. Filters: purpose, category, status, city, neighborhood, price range, bedrooms, and text over title, code, condominium, neighborhood and city, never over the street, the number or the postal code. They live in the URL, with the rule of the customers' list that keeps a CPF or CNPJ, whole or in part, out of it. The search inside a deal follows it too.
24. The default list shows Disponível and Reservado. Sorting: last change, price, area. The filter and the order by price need Venda or Locação chosen, so that the two amounts are never mixed.
25. Removing is a soft delete, with "Imóveis removidos" and restore. Nothing is erased by date.

### In the deal

26. A deal may be linked to one property, by searching inside the card or by "Criar negócio" on the property. Linking is optional: typing the property as today keeps working, and **no existing deal changes**.
27. Linking fills title, use and type of the deal, and the value only if it is empty. They stay as a **copy** in the deal: changing or removing the property later does not rewrite a deal, and a closed deal stays locked (criterion 45 of Phase 2). The deal only knows residential and commercial: for lots, land and rural properties the use stays empty.
28. Linking never adds the owner to the deal by itself. The screen offers "Incluir proprietário como vendedor". [R]
29. A property shows its deals: stage, main customer and people in charge, only those the person may already see.
30. A property may have several open deals. When one closes, the property shows "Este imóvel tem um negócio fechado." with "Marcar como vendido"; one also for rent adds "Se foi uma venda, marque como vendido." † It never changes by itself. [R] Reopening the deal does not change it either.
    **In an agency,** only a property that the person sees at least in the overview can be linked. One they do not see gets the same answer as one that was removed or never existed: "Este imóvel não está mais cadastrado." One that waits to leave with its broker is linked to no other deal either: an owner or admin, who still reads it, gets "Este imóvel vai sair com o corretor e não pode ser ligado a outro negócio." †, and the others the answer above; a deal that already had it keeps the link until it leaves. The deal copies nothing outside the overview. When the property was removed, or the person does not see it any more, the deal keeps the copied text and says only that the link is not available, without the code or the reason, and they may take the link away.
    **Closing it when an owner of the property asked to be erased** follows criterion 36 of `accounts-and-team.md`, as for who is in the deal: the 5 years count only after an owner or admin of the agency who did not bring that customer confirms, and reopening ends the question. Whoever closes reads nothing about it, unless they may answer. The question and the notice say that the customer took part in the deal **or owned the property**, never only that they are in the deal.
31. A property only for rent cannot be linked before P4: 422, with the explanation on screen.
32. The property of interest of a lead stays as text; a link in it waits for the public form to know the properties (later).

### Migration and quality

33. The migration only adds: a new schema, and `property_id` in `customers.deals`, empty. A test runs it over a filled database and compares every existing row. Going back is a new version over it, never dropping the tables. The new schema enters `grants.sql`, the restore after a backup (`restore-keep.sql`) and its rehearsal; otherwise the property of an anonymized owner would come back with the address. The restore also brings the counter of the codes (criterion 10), never lower than the highest code already used: a code is never given twice. Test in the rehearsal: restore and register one more property.
34. Screens at 360, 768, 1024 and 1280 px, by keyboard and with axe. An empty account sees what a property is for and one button.
35. Journey: register a flat with an owner, find it by filter, create a deal from it, close the deal, mark it as sold.

**Tests with numbers:** a rent of R$ 2.500,00 with condominium fee of R$ 480,00 and yearly IPTU of R$ 1.200,00 shows "R$ 3.080,00 por mês com condomínio e IPTU"; a farm of 12,5 hectares; a price informed and changed twice, with three lines in the history; a house of 500 m² that becomes a chácara, with the area empty; two flats at the same address, with different units (no warning) and one without a unit (warning).

## P2. Photos, files and the authorization

### Two parts

| | Content | Starts |
|---|---|---|
| **P2a** | photos: 36 to 38 | after P1a |
| **P2b** | files and the authorization: 39 to 43 | after P1b, because the authorization names the owners |

Both stay behind `PROPERTIES_ENABLED`. Whichever of P1b and P2a comes second makes the anonymization (20) erase the photos.

**Building P2a does not wait, turning it on does.** Before photos are turned on in production: the disk of the server and the time of the file backup are measured, the two limits of space (37) get their real numbers, and the backup of files copies only what changed, because the storage is paused while it runs.

### Photos (P2a)

36. **Preparing.** JPG, PNG and WebP. HEIC is refused with a clear message, until Luan decides on the patent question (ADR 0002). A job makes the WebP versions of 320, 640, 1024 and 1920 px, never enlarging, fixes the rotation, converts the color and removes metadata, location included [B]. A photo much taller than wide gets narrower versions, and what is transparent becomes white (`docs/delivery/decisions.md`).
    - The original stays private and **no route serves it** in P2, because it keeps the location. No later delivery serves or publishes the original either: the JPG for portals is made without metadata, in the publishing phase.
    - A photo that cannot be prepared keeps the original, shows the error and can be tried again. Preparing twice does not duplicate files.
    - A decoder that breaks fails one photo, never the API. Width, height and memory have limits, and few photos are prepared at a time.
    - Tests: a photo with GPS, whose served versions are searched byte by byte; a rotated one; a file that lies about its type; an image of enormous dimensions; the job interrupted in the middle.
37. **Sending and organizing.** Up to 40 photos per property and 20 MB each [R]; the type is checked by content.
    - Several at once, each in its own request, with progress: one that fails does not lose the others.
    - Each request carries its place in the batch and a key of its own. Repeating it after a lost answer gives one photo, and the order is the one the person chose. The key only counts for the same person and the same property; from another account it is as if it did not exist.
    - The same photo twice **in the same property** is refused. The API never says that it exists in another property.
    - **The first photo is the cover.** One order, and no second choice. A photo still in preparation, or that failed, is not shown as the cover: the next ready one is.
    - Changing the order carries a version; 409 if a photo came in or left meanwhile.
    - Caption up to 120 characters, with the same warning of the title. **Known limit:** a caption carries no version, so with the same photo open in two places the last one saved stays. It is the same for a development and its floor plans. Removing a photo erases it and all its versions; there is no restore.
    - The property removed, or without its owner after an anonymization, takes no more photos (409).
    - **Photos in transit:** receiving a photo and recording its versions lock the property and check again that it takes photos; if not, nothing is recorded. The anonymization erases the rows in its transaction and the objects after the commit. A cleanup erases every object that no row points to, also when the first try fails.
    - Thumbnails and captions follow the stopped page and the erasure in another tab, as the other data of a customer do.
    - Photos open for whoever has `property:read`, through signed addresses that last 10 minutes. The screens keep an address while it is valid, also in the lists: a new one makes the browser download the same photo again. They are not audited one by one. The key in the address is random and says nothing about the property. The page asks the browser for the photo directly, never through the image cache of Next. [R]
    - **Space:** a limit per account, `PROPERTY_PHOTOS_MAX_GB`, 10 GB to begin with, counting originals and versions. Above it, sending is refused with a message and nothing is erased. The files share the server's disk with the database. Also a limit for the whole server, `PROPERTY_PHOTOS_TOTAL_GB`, and sending is refused when the disk has less than 20% free. Both are checked under a lock, so that simultaneous uploads do not pass them. The operator is told at 80%. There is also a limit of uploads per person and per hour. [M]
38. Beside the button: "Evite fotos com pessoas, placas de carro ou documentos." [R]

**The logo of the account on the photos:** `photo-logo.md`.

### Files (P2b)

39. Matrícula, IPTU, Planta and Outro: same formats, limits, signed address and audit of each opening as customers' files. Seeing needs `customer:document`; changing needs `property:write` too. Without it the section is not shown and the API answers 403. A plan to be shown with the photos is sent as a photo.

### Authorization (P2b)

40. **What it records:** who authorized (one or more of the owners of the property), to whom it was given, for sale, rent or both, exclusive or not, start, end, agreed fee (amount or percentage, optional, with no suggested rate) and the signed file, which may come later [B, R]. **The term is either an end date or "Prazo indeterminado",** and one of the two must be chosen, because the models of the council of Goiás have no end date [M]. The end is never before the start. When exclusive, **"Exclusividade até"** is a field of its own, optional: the exclusivity may end and the authorization go on. An authorization without an end stays in force until "Encerrar". A property without owners asks to add one first. Data and file go in one request, all or nothing.
    - A property without one works normally and shows "Sem autorização para anunciar"; one without the signed file shows "Falta o arquivo assinado."
    - **One in force per purpose:** a property for sale and rent may have two. A new one for the same purpose takes the place of the current one from its start.
    - **Who sees:** `customer:document` sees everything. With only `property:read`, the situation, the start and the end of the authorization: no names, fee, file, exclusivity nor its end.
    - Situation by calendar days in `America/Sao_Paulo`: the last day is still in force.
41. **Notice,** only for an authorization with an end date, on Início from 30 days before it, stronger in the last 7 and after it. Not for a property Vendido, Alugado or Fora do mercado, nor for one that was ended by hand. An expired one does not change the status of the property. The list gains the filter "Autorização": em vigor, vencendo ou vencida, sem autorização. No e-mail. [R]
42. **History.** A new one does not erase the previous one. [R]
    - **"Corrigir"** fixes a mistake in the current one; the history keeps who, when and the names of the fields, never the values. Replacing the signed file asks for confirmation and erases the old one; the history keeps who and when. The signed file can be sent or replaced also when another authorization took the place, while the property is open.
    - Taking somebody out of who authorized, with the file already sent: the screen warns that the file stays and has to be replaced if it has the data of that person.
    - **Limit:** an authorization registered by mistake is not removed. The way out is "Corrigir" until it is right, and replacing the file.
    - **"Encerrar"** sets the last day, for when the owner gave up before the end. The file stays. One that has not started is corrected, not ended.
    - Taking an owner out of the property does not change an authorization already given, and the screen says so.
    - Exporting an owner includes the data of the authorizations they gave and lists the photos, by caption and date, the matrícula, IPTU, Planta and Outro, by kind and date, and the signed files, by date, without the content. The name of a file is left out, because it may have the one of another owner. Other owners are left out of the data. The screen says to open each file and to cover the data of other people before handing it over. **[confirmar]**
43. Later, publishing is blocked without a written authorization in force [B]. P2 only records and shows it.

    Tests: an authorization without an end, which never gives a notice and is in force until it is ended by hand; one whose exclusivity ended and which goes on; an authorization that ends today, ended yesterday, in 30, 31, 7 and 8 days, and across the turn of the year; two in force, one per purpose; a new one that starts before the end of the current one; an assistant reading the API answer field by field; the owner anonymized while a photo is being sent and while one is being prepared, with nothing left in the storage; a former owner anonymized, with an authorization given alone and one given with somebody else; simultaneous uploads at the limit of the account and of the server.

### The agreed fee at the closing

Written on 2026-12-27 with its code, waiting for review. Behind `AUTHORIZATION_FEE_HINT_ENABLED`, off.

- **F1.** In "Fechar negócio", when the property linked to the deal has an agreed fee in its authorization, and the deal has no fee saved, a line under the fee says "Honorários na autorização: 5%" † or "Honorários na autorização: R$ 9.100,00" †, with a button, "Usar 5%" † or "Usar R$ 9.100,00" †.
- **F2.** **Nothing is filled by itself.** The button fills the field of what was agreed, percentage or amount, and the other one is calculated from the sale value, as when somebody types. It takes the place of a fee that was typed, because the person asked for it. Nothing is saved before "Fechar negócio", and the checks of the closing are the same.
- **F3.** **Which authorization** [R]: the closing is a sale, so only one for sale, or for sale and rent, counts. For sale and rent, the line says so: "Honorários na autorização, para venda e locação: 5%" †. Among them, only the one in force today, also in its last days.
- **F4.** **Expired, ended, replaced or not started yet: no line** [R]. What it says may not be what is in force now, and the fee of an earlier one is never used in its place. The person still sees it in the page of the property, and types it if it is the agreement.
- **F5.** **A deal that already has a fee, also zero, has no line,** and neither has one without a property, with a removed one, or whose authorization has no fee.
- **F6.** **Who sees:** who already reads the authorization, with `property:read` and `customer:document`, and in an agency only in the properties whose documents they may see. For anybody else nothing shows. The reading is the one of criterion 40: no new route, and the switch gives nobody anything new to read.
- **F7.** When it cannot be read, no line shows, and the closing goes on.
- **F8.** **Switch.** With `AUTHORIZATION_FEE_HINT_ENABLED` or `PROPERTIES_ENABLED` off, the line is not there, the closing asks for no authorization, and `/api/me` has no `authorization_fee_hint_enabled`. There is no route for the API to refuse.

## P3. In an agency

### Whose property it is

44. Whoever registers says to whom the owner gave the authorization, with nothing preselected: **"Imobiliária"** or **"Eu, como captador"**. Without a choice, 422. Titular and admin may choose the agency or themselves, never another broker. [L: item 5; the way R]
45. The captor is who registered it. Titular or admin may correct the captor of an agency's property, with history. The captor of a broker's own property does not change, because the broker brought its owners (47). To pass it on, it first moves to the agency's side (46), and then titular or admin choose the captor. [R]
46. Changing from one side to the other needs both to accept, with the same mechanism as the customer's origin (T5). [R]
    - The captor asks, and another owner or admin answers. When an owner or admin who is not the captor asks, the captor answers. Without anybody to answer, 409. A property has one open request at a time. Who sees only the overview gets the answer of a property that does not exist.
    - It is refused, asking and accepting, while an owner of the property has an open request to erase their data or is in a deal kept after a departure. To the broker's side it is also refused when anybody that the property names was not brought by that broker. The answer is always the same, to the owner of the account too, and never says why: "Este imóvel não pode mudar de lado agora. Fale com o titular ou um administrador."
    - No screen and no guide for the people who use it lists the reasons.
    - Only accepting asks whether the property still has the captor and the side of the request. One that no longer matches, after a restore for example, is refused or cancelled as any other, and then a new one can be opened.
    - Changing the captor, removing the property and erasing its owner cancel the open request. Asking, refusing and cancelling do not move the version of the property. Accepting does, and it enters the history.
47. **A property and its owner can have different origins.** A broker's own property only takes owners that the broker brought; otherwise 422, with the way to ask for the change. An agency's property takes owners of either side. [R] A captor who does not see the owner's customer record reads only name and WhatsApp in the property, and only while they are the captor: no e-mail, CPF, RG, personal address or labels, no link, and no id of the customer in the answer of the API, with a test field by field. A change of the customer's origin, or a merge, that would leave a broker's own property with an agency's owner is refused (409). It names the property only to who sees it; to the others: "Esta mudança não pode ser feita agora. Fale com o titular ou um administrador."

**Required before P3 opens:**

- `PUT /api/properties/{id}/owners` (`usecases/owner/set.rs`) replaces the whole list. It has to refuse, or keep, an owner that the person does not see, so that nobody takes one out without knowing.
- Closing a deal while there is a request to erase asks somebody else to confirm it only about the parties of the deal. The question has to reach the owners of the linked property too, because closing keeps their data for 5 years (`docs/delivery/decisions.md`, P1c).
- **A rental with a customer that a held deal keeps after their broker left** (built): nobody registers one with them, or adds them in "Corrigir", not even an owner or admin, as they enter no other deal either, because a new rental would keep them for longer. Who sees the customer gets 422 in the list where they are, and nothing is saved: "Este cliente está em um negócio retido e não pode entrar em uma locação agora." † It comes before the refusal of an open request to erase. Who does not gets the neutral 409 of the next line. A rental they already were in is corrected, adjusted, renewed and ended as before, and its ending is undone.
- **A rental with somebody who asked to be erased** (built): while a request to erase the customer, or one item of them, is open, only the titular or an admin who did not bring the customer registers a rental with them, or adds them in "Corrigir". The others get 422 in the list where the person is, and nothing is saved: "Há um pedido aberto para apagar os dados deste cliente. Só o titular ou um administrador que não trouxe o cliente pode colocar esta pessoa na locação." † Of a customer they do not see they get only the neutral 409, the same one as when that customer was removed, left or is kept by a held deal after their broker left. It is read with the customer held, in the same transaction, so a rental and a request at the same time are never both saved by who may not decide it. Limit: correcting the dates, or undoing the ending, of a rental where the person already was keeps their data without this check, and stays in the history. Adding an owner has no check of its own, because three refusals stop anybody from becoming the only owner of a rented property without being in the contract: a landlord has to own the property, a landlord of a rental in force is not taken out of its owners, and an ending is not undone when a landlord no longer owns it. If one of them changes, adding an owner needs the same refusal.
- `save` in `postgres_owner_repository.rs` has to take the lock of the membership (ADR 0003), in the order of ADR 0004.

### Who sees it

48. The table "Who sees what" holds in every place: list, search, counts, possible duplicate, the search inside a deal, timeline, notices and export. What a person cannot see behaves as nonexistent. Tests by titular, admin, captor and colleague. The API has one rule for it, `Scope` in `crates/properties`: it answers that the property does not exist, its overview or everything. Until it is told otherwise [Q2, Q3], it gives the most closed answer: a colleague reads only the overview of the agency's property, on a route of its own, and nothing of a broker's own. The assistant reads as a colleague, also of a property they were the captor of, and does not register one, because who registers becomes the captor and sees the owner.
49. **Agency's property:** the whole team sees it, without the owner and the exact address [Q3]. "Peça ao captador" shows who the captor is. Only titular, admin and the captor edit it; a colleague reads it and links it to a deal of their own. [R]
50. **Broker's own property:** titular and admin see it, as with customers. Colleagues only see it if the captor turns on "Mostrar para a equipe", off at first; turning it off hides it at once. Titular and admin see and edit it, and the captor is told which parts changed (data, price, status, registry number, photos, files, authorization, rental), never a value, in one notice a day for each person who changed it until it is seen; only the captor removes it, shows it to the team and adds owners. [L: the captor decides, about others; inside the team R, Q2]
51. The possible duplicate of 13 never tells a colleague about a property they cannot see. Titular and admin see the mark. In the record of a customer, "Imóveis" lists only the properties whose owner the reader may see, without a count of the rest; totals and searches follow the same rule. What titular and admin export or anonymize is complete, because they see all of them. Whoever starts an erasure and does not see every property reads, always with the same words, that everything the account keeps only of that person is erased too: it never tells whether there is a property they cannot see.
52. A linked deal that a person may see, of a property that they may not see any more, keeps the copied text without the link.

### The captor follows the stage

53. The captor of a property sees the open deals linked to it by others, with the simplified stage, the date it entered the stage, and the customer as first name and last initial. [L: item 4] The people in charge of the deal see that the captor follows it. The captor loses this when they leave or stop being the captor. An ending, Fechado or Não avançou, shows for 30 days. [R]
    - Only the captor of now reads them, in the property and, the last 5 that moved, in "Início"; a colleague and who manages the account do not. A captor who sees every deal of the agency gets an empty list.
    - Only deals in which the captor is not in charge, not removed nor gone with a broker. The date changes only when the simplified stage does, and the 30 days count from it, not from the typed date of the closing. A deal without the date shows none, and one that ended without it does not show.
    - The name is the buyer's, never another party's; without a buyer whom the account still shows, there is none.
    - The deal says who follows it, by name. When its property is not available to who reads the deal, a fixed sentence says that the captor may follow it, without the name.
54. They never see telephone, e-mail, documents, value, fee, notes, loss reason, nor who else is in the deal. This is an exception to criterion 22 of `accounts-and-team.md`, on its own route with its own answer, and a test checks its fields one by one.
55. The simplified stages are the brief's: Recebida, Em contato, Visita, Proposta, Documentação, Fechado, Não avançou. Each stage of the funnel points to one, also after the funnel is edited. Novo, Fechado and Perdido are fixed; the agency chooses among the other four for the rest, and a new stage starts with the one of the stage before it. An individual account neither sees nor sends it.

### Departure

56. **Agency's property:** stays, with its owner, files and authorization. The departed captor stays in the history, and titular or admin choose who looks after it. [L]
57. **Broker's own property:** goes with the captor to the individual account, with photos, files, authorization, price history and owners, by the same path as the customers (T6): frozen at the departure, copied with new keys, and waiting 90 days for whoever has no individual account. [L: goes; the way R] The owners follow the rules of the customers at a departure: what the broker recorded, the kept value and the 30 days. The original leaves the agency in 30 days too, with the photos, the files, the private notes and the ended rentals, once its copy was checked: only an empty row stays, for the deals that point to it. What happens to a property that nobody received after the 90 days is question 8.
58. The deals of the agency linked to a property that left keep the copied text and lose the link, also a deal held at that departure, which goes on until its own end. The owner, when a party of the held deal, follows the hold.
59. **An owner the broker brought, of a property authorized to the agency:** the customer goes with the broker. The agency keeps the name and the contact only while the authorization is in force or there is an open deal, and then erases them, except for the 5 years of a closed deal. The signed authorization stays for the same time, and it has CPF and RG in it: the screen says so. An authorization without an end, or with an end more than 90 days ahead, counts for this for at most 90 days from the departure: until then the agency gets a new one from the owner, who becomes its customer, or the data is erased. Tests: an authorization without an end, one that ends in 91 days and one that ends in 30. [R, Q4] **[confirmar]**
60. The departure page lists the properties that go and the ones that stay, before confirming.
61. **The rule that the broker accepts says this,** in version 2, which is only published with P3 delivered **[confirmar]**. The daily e-mail changes with P3 too, because a notice may be only about a property: subject "Avisos sobre clientes e imóveis"; sentence "Na conta {conta}, há avisos novos sobre clientes que você trouxe, imóveis seus ou pedidos sobre eles."

## P4. Rent (proposal, for Luan to correct)

Three parts, in this order [M]. **P4a, the contract and its dates,** is useful alone and moves no money. **P4b, the funnel,** comes after it. **P4c, the month,** is the next slice after P4a, because Luan manages the rental after it starts (question 11), and gets its own rules before its code. Before P3, only in individual accounts.

62. **(P4b)** A second funnel, editable as the first: Novo, Em contato, Visita, Proposta, Análise cadastral, Contrato, Alugado, Perdido. The current one becomes "Venda", with no change in its stages, cards or order. [R] Detailed in `rent-funnel.md`, which calls them Vendas and Aluguel.
63. The parties are landlord, tenant and guarantor, all customer records, with their rules. The landlord is an owner of the property. **(P4b)** A deal is of one funnel and does not move to the other.
64. **The contract** is recorded from the property ("Registrar locação") and, in P4b, also by dropping the card on Alugado. The property becomes Alugado. One contract in force per property. [R, Q5]
    - **Required:** kind (residencial, comercial or temporada), landlord, tenant, start, rent, due day, and either an end date or "Sem prazo". A temporada has at most 90 days, counted from the start also when renewed (Law 8.245/1991, art. 48); it may go on without a term (art. 50) **[confirmar]**. A temporada needs an end when it is registered, and the first day counts in the 90. Up to 10 landlords, all of them owners of the property, 10 tenants and 10 guarantors.
    - **Condominium and IPTU of the contract,** optional, proposed from the property and kept in the contract, because the base of the fee may use them.
    - A contract may start later; the property becomes Alugado at once, and the screen says from when.
    - **Guarantee:** "Sem garantia" or **one** of those of criterion 7, with an end date of its own, optional. A second one is refused, because the law makes it void (art. 37, sole paragraph). Not informed is different from "Sem garantia". "Fiador" asks for at least one.
    - **Adjustment, optional:** index, only as a name, and **the date of the next adjustment,** a field of its own, since a new agreement may restart the year.
    - **"Você administra este aluguel?"** is optional in the API, where nothing sent means no. The screen starts with nothing chosen and asks for an answer. With yes, **who receives the rent is required** [L]: "Passa pela minha conta" or "O inquilino paga direto ao proprietário". The monthly fee, as an amount or a percentage, with its base (rent only, or rent plus condominium and IPTU), is optional in both cases. The day of the transfer is optional in the first and refused in the second. The brokerage of the rental is **another field.** Neither has a suggested number. The brokerage is only an amount. The percentage of the fee has up to two decimal places. A fee above the rent is refused, when the contract is registered and when it is corrected.
    - Files, sent after the contract, by a route of their own: contract and inspection report ("vistoria"), read only by whoever has `customer:document`, because they have CPF and RG in them.
    - **Who sees and who changes** [security-qa]: reading the contract needs `customer:document`, and every write needs `customer:document` and `property:write`, or 403. So the assistant, who has `property:write` and not `customer:document`, changes nothing. Whoever has only `property:read` reads that the property is Alugado, from when and until when or without a term, from a route of its own, never the contract with empty fields: no names of landlord, tenant or guarantor, no fee, no due day and no amount to the owner. Of the notices of 83 they get only the ones of the end, filtered by the server.
65. The document asks nothing about credit score or income in this delivery: the analysis is a stage and a file, not a new kind of data. [R]
66. Out of P4a: boleto, receiving and transferring the rent, receipts, tax invoice, fetching the index, automatic adjustment, reminders to the tenant, a form for the inspection and issuing the contract. The system does not move money. [M]
83. **Notices on Início** [M]: next adjustment and end of the guarantee, from 30 days before; end of the contract, from 60; and, for comercial, one year before the end, that the period in which the tenant may ask for the renewal in court begins and until when it goes (six months before the end; art. 51, § 5), saying that it depends on the conditions of the law **[confirmar]**. No e-mail. A contract that was ended gives none. The one of the renewal asks for nothing and leaves with "Entendi", for the whole account, until the end of the contract changes.
84. **"Reajustar"** [M]: the person types the percentage or the agreed rent, sees before and after, and confirms. Nothing changes alone.
    - The percentage has up to four decimal places. It may be negative, and then the screen asks for one more confirmation. The result is rounded to the cent, half up. The request carries the rent it started from, and is refused (409) when that one changed.
    - A percentage before one year from the start or from the last adjustment shows a warning, and saving asks for a confirmation **[confirmar]**. An agreed rent is accepted at any time (art. 18).
    - Each confirmation is a field of its own (lower rent, before one year, new date of an ended contract), and the API answers 422 in the one that is missing.
    - An adjustment may be recorded before the day it starts: until that day the rent is the old one.
    - The next date is proposed one year ahead, and can be changed. The history keeps old and new rent, percentage, date and author. The rent advertised in the property does not change.
    - **"Desfazer reajuste"** undoes only the last one, and the history keeps both.
    - A contract with somebody anonymized is only read: it does not change any more, so nobody has to put another person in it, and its ending is not undone.
    - **"Corrigir"** fixes a mistake in the contract; the history keeps who, when and the names of the fields. Replacing a party keeps the ids of both in the audit, without names. The person taken out by a correction is not held by the contract; the one put in is. Correcting the date of an ended contract moves the 5 years with it, and asks for a confirmation **[confirmar]**.
85. **The end date** ends nothing alone. When it passes, the screen asks: "Renovar" (a new end), "Segue sem prazo" or "Encerrar". Until the answer, the contract is in force and the notice stays. "Renovar" is accepted from 60 days before the end, and "Segue sem prazo" only after it.
    - While a contract is in force, the property can only be Alugado or Vendido, cannot stop being for rent and cannot be removed (409, with the reason and without the names of the parties).
86. **"Encerrar"** asks for the date, today or earlier, and an optional reason. The reason is free text: it is erased with the person (88), only shows with `customer:document` and never goes to the audit. Before the end of a contract with a term, it shows the penalty in proportion to the time left (art. 4), from the penalty agreed, which the person types: penalty × time left ÷ total time, in months of the contract, a part of a month counted in days over 30. The last day is in force, so 01/01/2026 to 30/06/2028 are 30 months; so are 01/01/2026 to 01/07/2028, because the law ends a term in months on the same day of the month. After a renewal, the total is the current term, from the renewal to the new end **[confirmar]**. It is **a calculation, not a charge,** and the screen says so. The property goes to "Fora do mercado", unless it was sold, and the screen offers "Disponível". Ending can be undone by hand only while no other contract was recorded.
    - **"Excluir registro"** is for a contract recorded by mistake [security-qa]: with `property:manage` and `customer:document`, after a confirmation, it erases the contract, its history and its files, and nothing undoes it. The audit keeps only ids. It does not hold its parties any more. The property goes to Fora do mercado when the contract was in force, unless it was sold. The one before it, if it ended, can be undone again. In a removed property, bring the property back first. A removed property that lost the data of its owner does not come back: remove the wrong record before removing the property.
    - **Undoing an ending** needs every landlord to own the property still: "O proprietário desta locação não está mais neste imóvel. O encerramento não pode ser desfeito." Otherwise it would be in force with nobody able to answer for it.
    - A rental that ended keeps the last rent that was in force: an adjustment that starts after the end never was the rent. Each date that a correction gives to the ending stays in the history and in the audit, because the 5 years are counted from it.
    - **Known limits:** a renewal by mistake is not undone: remove the record and register it again. Correcting the date to the end of the term, or later, takes the agreed penalty out, and correcting it back does not return it. A rent that goes down can leave a fee in reais above it, and then "Corrigir" asks for the fee first. "Entendi" moves the version of the property too, so a page of it that was open in another tab answers 409.
87. **The money of the owner stays out of Financeiro** until it has a place of its own [M]. The contract shows, only to read, the rent, the fee and "Aluguel menos a taxa". It is never called the transfer, because who pays condominium and IPTU changes what the owner receives. P4a creates no entry and no commission: whoever wants the fee in Financeiro records only the fee.
88. **Erasing** a party of a contract in force is refused. After it ends, the contract counts for them as a closed deal does: 5 years from the end **[confirmar]**, counted from the last ending when one was undone. It also holds for the guarantor. The only owner of a property with a contract in force is refused too, even without being a party: without an owner the property takes no change, and nobody could end the contract.
    - When somebody asks for erasure and the end date has passed, the screen asks first for the answer of 85. A contract in force refuses with the reason and the property, never with the name of the other parties.
    - The 5 years keep only what proves the contract: names, documents, dates, amounts and the signed files. The rest of the record of tenant and guarantor (notes, e-mail, address of today, labels) can be erased at the request of the person **[confirmar]**, above all for the guarantor.
    - The signed contract and the inspection have the documents of every party. They stay for the 5 years; after that, the first party to be erased takes both files, and the reason and the index with them. The preview lists the files **[confirmar]**.
    - Whoever has no `customer:document` reads only that the customer, or the owner, cannot leave now: neither the property nor the word rental, because it would say who the parties are.
    - Two records are not joined while they are the landlord and the tenant of a contract in force: 409, and the person fixes the contract first. In an agency, who sees only their own customers reads that the two cannot be joined, without a word about a property. After it ended they are joined, the contract keeps the same person on both sides, and its ending can only be undone after "Corrigir" fixes the people.

**P4c, not detailed:** for each contract and month, "Recebido" and "Repassado", late rents, receipt and statement, and only the fee going to Financeiro through a review. It shows who owes and what each owner receives, so it needs a security review of its own.

**Tests with numbers:** rent of R$ 2.500,00 with a fee of 10%: R$ 250,00, and R$ 2.250,00 of rent minus the fee; with R$ 480,00 of condominium in the base: R$ 298,00 and R$ 2.202,00; adjustment of 4,82%: R$ 2.620,50; adjustment of -1%: R$ 2.475,00, with one more confirmation; penalty of R$ 7.500,00 in 30 months, leaving after 12: R$ 4.500,00. Also: a start on 29 February and on 31 January; a contract without a term, with no penalty; a second contract in force refused, also at the same instant; a temporada of 91 days refused; the contract and its notices read field by field with only `property:read`; an erasure asked with the end date passed and without an answer; one refused without the name of the other parties; a contract ended, undone and ended again, with the 5 years from the last ending.

## P5. The captor's own account, and sharing

67. The captor signs up as today and opens an **individual account**. There is no third kind of account: captor is a way of using it, with the menu starting at Imóveis. [L: own registration; the way R]
68. **Every property starts private.** The captor opens it to all accounts, to chosen ones, or to nobody, and can go back at any time [L: the captor decides]. The API has no way for titular or admin of an agency to do it for a broker's own property.
69. **Another account never reads the property itself.** It reads a separate copy, with an allowed list of fields, without owner, exact address, registry number, private notes, files or authorization. A new field stays out until someone adds it to the list, and a test fails if it is not decided. Closing the share removes the copy at once. Title, description and captions are free text: the copy has a text of its own, which the captor checks when opening the share, never the internal one. Photos go without metadata.
70. To ask for the owner's data or a visit, the other broker sends a request, and the captor answers. Releasing the address or the contact is per request, recorded, and requires marking that the owner agreed. Requests have a limit per account and per day. **[confirmar]**
71. Only a CRECI "Ativo" shares or sees shared properties, as for publishing. Without it, the person registers and manages, and does not share. [R, Q6] **[confirmar]** with the council whether capturing requires a CRECI.
72. The commission of the captor is a field of the property: amount, or percentage **of the total fee of the deal,** and the screen says this base ("% dos honorários totais"), with no default. It is recorded and shown; nothing is paid here. [R, Q7]

## P6. Following the stage across accounts

73. As 53 to 55, when a deal of another account is linked to a shared property. **Until the legal reading, only the stage goes, without name or initial:** first name, initial, property and date are enough for the captor to recognize the person. The other broker is told, before linking, that the captor follows the stage. [L: sees the stage; the rest R]
74. With a favorable reading, the first name and last initial may go too, if the customer was told. **[confirmar]**

## P8. What publishing on portals asks of the property

It is built with the phase of the portals of the brief, never before. It starts with the VRSync file, which ZAP, Viva Real and OLX read. Nothing here changes P1 or P2: **the limits of a portal are checked when publishing, never when registering.** [M]

75. **What to show of the address:** "Só o bairro", "Até a rua" or "Completo", chosen per property, starting at "Só o bairro". **Only what was chosen is sent,** plus what the portal requires. For ZAP, Viva Real and OLX that is the postal code; the full address is recommended there, not required, and the number is announced as required soon for some types (their page, read on 2026-12-23). The screen says what the portal receives and does not show, because a postal code may lead to the street, and the authorization of the owner must cover it **[confirmar]**.
76. **Contact of the ad:** name, e-mail and WhatsApp with country code. It belongs to the **account**, not to the property, and is never the owner's.
77. **Land says whether it is residential or commercial,** a field of lote and terreno, asked only when publishing. The other categories already tell.
78. **Limits per channel,** each kept with its source and date. For ZAP, Viva Real and OLX: title from 10 to 100 characters, description from 50 to 3,000, postal code, price, area, and at least 5 photos in JPG of up to 7 MB. The screen says what is missing in one sentence: "Falta para o ZAP: CEP e 2 fotos." A long text is never cut in silence: the channel gets a text of its own. The CRECI goes at the end of the description, written by the system, and counts in the limit.
79. Money goes in whole reais and areas in whole square meters, by one rounding rule written in the channel. The property keeps the exact value.
80. **Photos at a stable address** [accepted by `security-qa`]. The portal downloads hours later and takes the address as the identity of the photo, so the signed address of 10 minutes (37) does not serve. There is a public copy in JPG, only of the published photos, without metadata, at an address that changes when the photo changes. The original stays private (36).
    - The address is random and says nothing of the account or the property. The copies live apart from the private files, in a place where only published copies are, and nobody can list it.
    - Taking the property out, removing the photo, anonymizing the owner or leaving the account erases the copy, not only the address. The screen says that the portal and whoever downloaded it may keep theirs.
81. **The file of the portal** [accepted by `security-qa`] has only published properties, and never the owner, the registry number, private notes, files or authorization.
    - It may have the exact address of a published property, also when the portal shows only the neighborhood. So its own address is treated as a password: at least 128 random bits, shown again only to the owner and admins, never in a log or the audit, replaced by one button, turned off when the account stops publishing.
    - If the portal accepts a password or a fixed list of IPs, that is required. Grupo OLX publishes the IPs it reads from; a password was not found in its page. If the portal accepts the neighborhood alone, only that is sent.
    - Not indexed, not cached, limited per IP; an unknown or replaced address gives the same 404.
    - Test: read the whole file and look for the owner's name, WhatsApp and CPF, the registry number and the notes.
    - Before the code, confirm with each portal the password, the list of IPs and which parts of the address it requires.
82. **New categories only when brokers use them.** Portals also have warehouse, kitnet, whole building, garage, village house, medical office and hotel. P1a accepts a new one later; which ones is question 9.

## For the backend

- **An ADR before P1b.** `security-qa` requires the anonymization to write in `properties` in the same transaction, without an asynchronous event. The backend proposed an event, because modules talk by events and ADR 0003 allows one transaction only for `auth` and `customers`. This spec follows `security-qa`; the ADR says who calls whom.
- `property_id` has no foreign key between schemas; a port in `app` checks it, and there is no `JOIN` between modules. At a departure it stays in the agency, and the copied text goes.
- P3 adds a third module to the transaction of the departure, a package for properties, and the same terms of day 90.
- P4 has the riskiest migration: `customers.stages` has one funnel per account, with unique kinds and fixed ends. It must also say whether a stage of the rent funnel holds a deal at a departure.
- Properties stay out of the chat and of the MCP, `property_id` included. Including them needs a new version of the accepted text.

## For the legal review [confirmar]

What stays after anonymizing an owner (20); the 5 years for an owner who is not a party of the deal (20); the authorizations given by an anonymized owner and the export of signed files (20, 42); whether the export of a customer must bring the contract and the inspections of their rentals, which today it only lists, by kind and day; what the agency keeps (59); **keeping the brokerage contract:** the council of brokers has it kept on file for one year after its term (COFECI Resolution 146/82, art. 15, § 2), and erasing the authorization at the request of the owner (20) or after the departure (59) may come before that: which one prevails, and from when the year counts when the authorization has no end. **Until the answer, erasing prevails,** and the confirmation says to keep the signed contract outside Imobflix if the council requires it; releasing the owner's contact (70); the customer followed by a third party (74); whether capturing requires a CRECI (71); título de capitalização as a guarantee (7); for rent, how long to keep the contract, the inspection and the data of the guarantor (88), adjusting before one year (84), the notice of the commercial renewal (83), and whether a broker who is a person needs anything besides the CRECI to manage rentals. For the accountant: the tax invoice of the management fee, and the yearly Dimob.

## Out of scope

Publishing itself, on portals and on the site (P8 only says what it needs from the property), the marketplace, content production and ads, map search, valuation, key control, electronic signature, importing properties (Phase 5), the referrer and the reviews.

## Questions for Luan

1. **Launches come before or after rent?** *Recommendation:* photos first, then launches if most of what you sell is new, then rent.
2. **In an agency, a property that the broker captured for themselves: do colleagues see it?** *Recommendation:* only if the broker turns it on. The titular always sees it.
3. **Do colleagues see the owner and the house number of the agency's properties?** *Recommendation:* no; they ask the captor. It protects the owner and avoids going around the captor.
4. **The broker brought the owner, but the authorization is the agency's, and the broker leaves.** *Recommendation:* the property stays with the agency, which keeps only the owner's name, contact and authorization, and the broker also takes the customer.
5. **Rent: is recording the contract, with its dates, the adjustment and the ending, enough at first,** without the monthly charge and the transfer? *Recommendation:* yes. **[confirmar]**
6. **Can someone without a CRECI be a captor?** *Recommendation:* they register and manage, but only share with others after the CRECI is active, until the council answers.
7. **How much does the captor earn?** *Recommendation:* no standard; each property says the amount or the percentage of the fee.
8. **A broker without an individual account leaves, and 90 days pass: what happens to the properties that waited?** *Recommendation:* the same as the documents of the customers: photos, files and authorization may be erased, with the same notices, and the erasure starts turned off. **[confirmar]**
9. **Do you work with a category that is not in the list,** such as galpão or kitnet? *Recommendation:* add only those two, if you do.
10. **Where do you advertise today, and which portal brings the most contacts?** *Recommendation:* start with ZAP, Viva Real and OLX, which read the same file.
11. **Rent, the two that decide:** do you manage the rental after it starts, or only find the tenant? And does the rent go through your account, or does the tenant pay the owner directly? *Recommendation:* build P4a now, and P4c only if you manage and the money goes through you.

    **Answered by Luan, 2026-12-24, relayed:** he manages the rental after it starts, and the money may go either way, through his account or straight from the tenant to the owner. P4a records which one (64) and still moves no money. P4c, with the charge of the month, the transfer and the fee, is the next slice.
12. **Rent, details, all [confirmar]:** what you already forgot and lost money with (adjustment, end, guarantee, transfer); how you charge and over which base; which index you use and what you do when it is negative; which guarantees you accept and who keeps the deposit; whether you work as a person or a company; whether you rent commercial or holiday properties; who pays condominium and IPTU, the tenant or the owner, because it changes what the owner receives. Until then the screen shows only "Aluguel menos a taxa". *Recommendation:* no answer holds P4a; they decide the first notice and what P4c needs.
