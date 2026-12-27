# Catalogue between brokers: release 6

**Status, 2026-12-27: to be built switched off.** Turning it on waits for the product owner, the parts of section 11, the reading of `security-qa` and the answers marked [confirmar]. Second step after the site of a broker (`broker-site.md`), and first time that an account reads something of another one. What a lawyer or the council has to read is marked **[confirmar]** and is never decided here. `security-qa` reads this text before its code, and each part before it is turned on. Track: Full (migrations, isolation, address of a person's home). Screens: `screens/catalogue-shared.md`, `catalogue-list.md`, `catalogue-property.md`, `catalogue-offer.md` and `catalogue-requests.md`. The percentage of a partnership is release 7 and is not in this text.

Goal: a broker offers a property to other brokers without giving away the owner nor the address, finds properties of others by filter, and asks the captor for the address when there is a reason.

**Only sales.** A property for sale and for rent enters with its sale side alone. The split of a rental has no rule yet.

Marks: **[L]** decided by the product owner. **[B]** in the brief. **[R]** our recommendation. **[Qn]** follows question n, at the end. **[confirmar]** legal or council reading. **†** a text that waits for review: every text of the screens is new and has it, also where the mark is not repeated. "P 69" is criterion 69 of `properties.md`, and "S 17" is criterion 17 of `broker-site.md`. "Release 5" is the check of the CRECI by our team, which does not exist yet; what this text needs of it is in criterion 38.

## Words

| Here | On screen | What it is |
|---|---|---|
| Catalogue | "Catálogo" | the properties that brokers offer to each other. It has no public page |
| Copy | not shown | the published copy of a property, `properties.site_listings` of the site. One for each property |
| Offer | "no catálogo" | the decision to show the copy to other accounts |
| Audience | "Quem vê" | every account of the catalogue, or only the chosen ones |
| Captor | "quem captou" | the account that owns the property |
| Asker | "quem pediu" | the account that asks for the address |
| Release | "endereço liberado" | the answer that lets one account read one address, for some days |
| Block | not shown | our team closes the catalogue to one account, and nothing else |
| Gate | not shown | the rule that decides, at each reading, whether an account may see an offer |

## What it keeps and what it changes

- **P 68 stays:** every property starts private, and the captor opens it to all, to chosen accounts or to nobody, and goes back at any time. [L]
- **P 69 stays, with one exception:** another account reads a copy, never the property. **A released address is the exception:** it is read from the property itself, only the columns of criterion 25, and only by the account it was released to.
- **P 70 is narrower here:** a release gives the address. The name and the contact of the owner are never given: the other broker talks to the captor. **[Q3]**
- **The product vision** has every property of a broker always in the catalogue. Here publishing brings the option already marked, and the broker may take it off. **[Q1]**
- **`multi-tenancy.md`** has a single exception to "an account never writes in another". And no other place lets one account read another. This release does both, and criterion 44 has the closed list of them. It is recorded there with the code.

## Deliveries

| | Delivery | Useful alone because | Depends on |
|---|---|---|---|
| **K1** | Offer, choose who sees, take out | the captor prepares and checks what others will see | the copy, the gate and the photos of the site (parts B of `broker-site.md`) |
| **K2** | Find, filter, open | brokers see each other's properties, and talk outside | K1 |
| **K3** | Ask for the address, answer, record | the address stops going around in chats | K2 |

K1 to K3 go on the air together: without K3 somebody asks for the address in a chat, with no record. [R] The site itself does not have to be on: a captor without a page may offer.

## 1. Who takes part

1. **An account takes part only when all of this is true, checked at each request and never kept, not even for seconds:**
   - `CATALOGUE_ENABLED` and `PROPERTIES_ENABLED` are on;
   - it is individual, not suspended, not closed, and its owner is still in it, with a login that is not closed;
   - the profile of its owner has "Nome profissional" and nothing in `missing_publishing_items`: so the CRECI is "Ativo" and is not of an intern (P 71) **[confirmar]**;
   - **the list lets it in** (criterion 38): the account is in `CATALOGUE_WORKSPACES` and the CRECI of its profile is the one of its item there. Until release 5 exists that is the proof, with the steps of S 50: our team looks at the public page of the council and does not open the card. **[Q5]**
   - **the check of the CRECI does not bar it** (`creci-review.md`): our team neither suspended nor refused it, and the data is the one that was approved. Who was never checked is not barred. Who is barred reads the missing item `creci_check`;
   - it is not **blocked** (criterion 33).
2. The same rule serves to offer and to look. Who offers nothing may look. **[Q4]**
3. **Not taking part:** no link, no request from the screens, and every route answers 404. An account that is in the list, and whose CRECI is not the one of its item, or that lacks an item of the profile, or is barred by the check, or is blocked, keeps only `GET /api/catalogue/participation`, which says what is missing, and nothing of anybody.
4. **First time:** the person gives the "WhatsApp para parceiros" and accepts the rules of the catalogue, in one step. Both are asked once; a new version of the rules asks again, and until an account accepts it, its offers are out for the others too. That ends no release and cancels no request. **[confirmar]** Text of the rules in `screens/catalogue-shared.md` **[confirmar]**.
    **Before `RULES_VERSION` 2, decide what happens to a chosen broker who did not accept it yet:** they come only as a number in "Quem vê", and saving keeps only the ones sent (criterion 13), so it would take them out and end their release, against this criterion.
5. **Permissions:**

| Action | Needs |
|---|---|
| Look, filter, open | `property:read` |
| Offer, take out, choose who sees, accept the rules | `workspace:write` |
| Ask for the address, open a released one | `workspace:write` |
| Answer a request, end a release | `workspace:write` |

   So the assistant looks and does not ask, and finance does not enter. In an individual account `workspace:write` is of the titular and the administrators.

## 2. What another account sees

6. **It reads the copy, never the property.** One copy serves the site and the catalogue: one title, one description, one choice of photos. Nobody keeps two texts of the same property. [R]
7. **Field by field.** A column is in the catalogue only when it is in this table with "yes". A test compares it with the schema and fails while a new column is not decided. **The same test covers the other tables that another account reads,** by the table below.

| Column of `properties.properties` | Another account | How |
|---|---|---|
| `code_number` | yes | "IM-0042", to talk to the captor. It is a sequence of the account, so it tells about how many properties the captor registered |
| `purpose` | no | only the sale side opens. The catalogue does not inform that it is also for rent. The site of the captor, when it is on, shows the rent to anybody |
| `category` | yes | copied |
| `status` | only "Reservado" | checked |
| `title`, `description` | no | the own ones of the copy (S 20) |
| `title_is_manual` | no | |
| `sale_price_cents` | yes | copied, required |
| `accepts_financing`, `accepts_exchange` | when true | copied |
| `condominium_fee_cents`, `property_tax_cents`, `property_tax_period` | yes | copied |
| `rent_cents`, `guarantees`, `available_from`, rental contracts and months | **never** | |
| `private_area`, `total_area`, `bedrooms`, `suites`, `bathrooms`, `parking_spaces`, `rooms`, `floors`, `built_in`, `furnished`, `private_bathroom` | yes | copied |
| `floor` | only released | with the neighbourhood and photos, helps to find the door |
| `state`, `city`, `district` | yes | copied |
| `street`, `street_number`, `complement`, `block`, `unit`, `zip_code`, `condominium_name` | only released | read from the property at each opening, never copied (criterion 25) |
| `reference_points` | **never** | free text that nobody checked for others |
| `private_notes` | **never** | |
| `registry_number`, `registry_number_hash` | **never** | with it, anyone finds the owner |
| `belongs_to`, `captor_member_id`, `registered_by_member_id`, `removed_by_member_id` | **never** | |
| `id`, `workspace_id`, `action_id`, `version`, `photos_version`, `search_text` | no | the offer has a random id of its own |
| `created_at`, `updated_at` | no | the catalogue shows since when it is there |
| `deleted_at`, `anonymized_at`, `leaving_since`, `transferred_at` | no | checked |

| Related data | Another account |
|---|---|
| Owners: name, contact, documents, how many | **never**, also with the address released |
| Authorization: who gave it, dates, exclusive, agreed fee, file | **never**. Only the effect: the offer is there or not |
| Files, registry certificate, floor plans sent as files | **never** |
| History of prices | **never**, not even "baixou de preço" |
| Photos chosen for the copy | yes, prepared versions up to 1,024 px, without metadata, by a key of the catalogue (criterion 37) |
| Caption of a photo | the one of the copy, checked with its texts (S 20). The internal one, **never** |
| Original of a photo, its name, its `sha256` | **never** |
| Deals, visits, customers, how many asked | **never** |
| That it is on the site of the captor | the catalogue does not inform. Who opens the site sees the same code, texts and photos: it is public |

   The other tables that are read for another account. What is not here is "no":

| Table | Another account reads |
|---|---|
| `properties.site_listings` | the copied columns of the first table, `code_number`, `title` and `description`. **Not** `is_chosen`, `is_checked`, `highlight_position`, `checked_at`, `checked_by_member_id`, `published_at`, `changed_at`, `version`, `source_text_hash`, `rent_cents`, `guarantees`, `available_from`, `property_id`, `workspace_id`. The query names the columns one by one, never by the list that the site uses |
| `properties.site_listing_photos` | `caption` and the order. **Not** `public_key`, `photo_id`, `property_id`, `workspace_id` |
| `properties.catalogue_offers` | `id`, the day of `offered_at`. **Not** the audience, the authorization, who offered or `held_at` |
| `properties.catalogue_offer_photos` | `catalogue_key` |
| `auth.broker_profiles` | professional name, CRECI number, state and whether it is of a company, and cities. **Nothing else** |
| `catalogue.participants` | the WhatsApp for partners, by criterion 9. **Not** who accepted the rules nor when |

   **Limit, said to the captor when offering:** neighbourhood, area, condominium fee, property tax and photos, together, may let somebody who knows the place find the building, even without the address. "Quem conhece a região pode reconhecer o prédio pelas fotos e pelos valores." † The captor may take photos of the front out, and offer only to chosen ones.
8. **Of the captor, before anything is asked:** professional name, CRECI (number, state, "-J" for a company **[confirmar]**) and cities. Of the profile, nothing more. **The photo of the captor is not in this version:** the one that is stored has the metadata of the file, the place included (S 27).
9. **WhatsApp para parceiros:** a field of the catalogue, typed there and never filled with another number. The captor reads the one of the asker in the request; the asker reads the one of the captor when the address is released. So nobody collects the phones of every broker.
10. **"Meus no catálogo"** opens the same page that the others see, with the same output type: what is wrong there is wrong for all. It opens also while the offer is out, but not without a price or a ready photo: then there is no page to show, and the list says why.

## 3. Offering

11. **An offer is shown while all of this is true, checked at each reading:**
    - the captor takes part (criterion 1);
    - the property is not removed, not anonymized, not leaving or gone to another account;
    - its purpose includes sale, it has a sale price, and its status is Disponível or Reservado;
    - it has at least one chosen photo that is ready, and the texts of the copy were checked (S 20). **The gate of the catalogue reads `is_checked` and the chosen photos as they are stored,** never by the shortcut that the site has for a property not chosen;
    - it has a **written authorization in force for sale, with the signed file** (S 17, the same `Standing` in SQL, last day still in force, day of `America/Sao_Paulo`);
    - the captor confirmed that **this** authorization covers other brokers (criterion 12);
    - our team did not hold it (criterion 34);
    - it is not waiting for the captor to confirm it after a plain restore (criterion 42);
    - the reader is in its audience.
12. **"A autorização assinada permite que outros corretores ofereçam este imóvel."** The captor marks it when offering, never marked before. It is kept with the id of the authorization **and its signed file** (the `storage_key` of that day, never in an answer), the person and the day. Another authorization in its place, **or another file in the same one,** asks for it again, and until then the offer is out. **It also ends every released address and cancels the open requests** (criterion 29): the owner agreed under the other one. **[confirmar]** what the authorization has to say.
13. **Audience:** "Todos os corretores do catálogo" or "Só quem eu escolher", up to 30 accounts for each offer. An account is chosen by its CRECI, number and state, both whole, compared by the one rule of the check of the CRECI (`creci-review.md`): without spaces, dots, hyphen, case and the zeros on the left, and the letters count, and the answer is only the professional name. The same answer for a CRECI that does not exist, is not in the catalogue, or appears twice; twice counts only accounts that take part. 20 searches a day for each account. **Each CRECI that is new in "Quem vê" counts as one of the 20, also when saving and when confirming (criterion 42);** the ones already there do not, nor one that this account already searched that day, so searching for somebody, saving, and saving again after a refusal count once. The day of each one is kept only as a hash, by the limiter of `auth`. More than 20 new ones at once are refused before anything counts: "Você pode adicionar até 20 corretores novos por dia. Salve com menos e adicione os outros amanhã." † There is no list of brokers to look through. Who was chosen and does not take part now comes only as a number, and saving keeps only the ones sent.
14. **In the step that publishes on the site** (S 20) the sheet gains "Onde aparece": "No meu site" and "No catálogo". For a property that was never published, both come marked, and the text says who sees each one before saving. **[Q1]** The confirmation of criterion 12 still has to be marked by hand, or "No catálogo" taken off.
    - **Each place is its own choice:** what is marked only "No catálogo" is not on the public site, neither its page nor its photos.
    - **Nothing that exists enters alone:** a property already on the site when the catalogue is turned on stays out of it until somebody offers it.
    - An account without a site has only "No catálogo".
15. **Changing the text or the photos of the copy changes both places,** and the sheet says so when both are on. Taking it off the site does not take it out of the catalogue, nor the other way.
16. Up to 200 offers in an account [R], as the site. Each place counts its own 200.

## 4. The copy follows the property

17. **Refreshed in the transaction of the property,** by the function that S 32 already has. An event would leave a wrong price, or the data of an anonymized owner, in front of other brokers for as long as it waits (ADR 0004). **A new city or district takes the check away from every copy, on the site or not:** what was typed there may be an address.
18. What happens, at the next request:

| Happened | In the catalogue | When it is solved |
|---|---|---|
| Price or a feature changed | the new one shows | |
| The city, the district or the state changed | a new city or district is out, until the texts are checked again (criterion 17). **Released addresses end** and open requests are cancelled (criterion 29) | checked, it appears again; the addresses do not open again |
| Street, number, complement, block, unit, floor, CEP or condominium changed | stays. **Released addresses end** and open requests are cancelled: nothing opens from that instant (criterion 29) | who needs the address asks again |
| Reservado | stays, with the mark, and takes no new request | |
| Vendido, Alugado, Fora do mercado | out | back at Disponível, it appears again |
| Sale authorization ended, expired, or lost its file | out | with it in force, it appears again |
| Another authorization took its place, or the signed file of the same one was changed | out until criterion 12 is marked again. **Released addresses end** and open requests are cancelled: nothing opens from that instant (criterion 29) | marked again, the offer appears; the addresses do not open again |
| An owner entered, left or was changed | stays. **Released addresses end** and open requests are cancelled: nothing opens from that instant (criterion 29) | who needs the address asks again |
| Lost the price, the sale purpose or the last photo | out | filled again, it appears again |
| Captor stops taking part: suspended, CRECI not active or not the one of the list, out of the list, blocked | every offer of the account is out. **Released addresses end** (criterion 29) | the offers come back as they were; the addresses do not |
| `CATALOGUE_ENABLED` off | everything is out, for everybody, and **no released address opens.** Nothing ends by it: it is our decision, and nobody stopped taking part | everything comes back as it was. A released address, only if its date did not pass (criterion 29) |
| An account left "Quem vê" | out for that account. **Its released address ends** and its open request is cancelled, at once (criterion 29). The others keep theirs | chosen again, it sees the offer; the address does not open again |
| Plain restore of a backup | every offer is out. **Every released address ends** and every open request is cancelled (criterion 42) | the captor confirms, and the offer appears; the addresses do not open again |
| Taken out of the catalogue | the offer is **closed** | only by offering again, with another id |
| Property removed, or left the account | **closed**, with the copy erased. One that our team holds stays held, out of everywhere, and its requests and releases end the same (criterion 34) | restored, it does not come back alone |
| Only owner anonymized | **closed**, erased in the same transaction | never |
| Account erased | **closed** | never |

19. **Closed or out, the others get the same 404** of an offer that never existed. It never says why: "vendido" is news of the captor.
20. The captor sees why each one is out and how to solve it, in "Meus no catálogo".
21. **Closing an offer** writes `property.offer_closed` in the outbox, with ids only. Its consumer cancels the open requests and ends the releases, with the cause `offer_closed`. An offer that is held and whose property is removed (criterion 34) keeps its id, so instead of that event the number of every reader goes up (criterion 29), with the same cause: what is asked after it comes back is never ended by an event that is late. The event is late by a second or more and nothing leaks meanwhile, because every reading passes the gate first.

## 5. Finding

22. **List:** 12 for each page. **State and city are required:** without them nothing is listed. The options are the cities with something that the reader may see. Reading them passes every offer of the catalogue through the gate, which is good for some thousands; before 10,000, measure it.

| Filter | In the address | Rule |
|---|---|---|
| "Cidade" | `cidade`, as "Goiânia-GO" | required. Starts with the first city of the profile that has something |
| "Tipo", "Bairro" | `tipo`, `bairro` | what exists in that city |
| "Preço de", "até" | `preco-de`, `preco-ate` | whole reais |
| "Quartos", "Vagas" | `quartos`, `vagas` | "1 ou mais" to "4 ou mais" |
| "Ordenar" | `ordem` | `recentes` (default, by the day of the offer), `menor-preco`, `maior-preco`, `maior-area`, this one only with one "Tipo" |
| page | `pagina` | 1 to 10 |

    A value that is not in the list is ignored. No search by text, by captor or by code: with them the catalogue would be copied broker by broker. The own offers are not in the list. The order favours nobody and is never sold.
23. **The page** has the fields of criterion 7, the captor, "Pedir endereço", and nothing that lets it be advertised elsewhere.
24. **Possible repetition:** two accounts may offer the same property. The system does not compare them, because an answer would tell one account what the other keeps. Both appear. "Avisar sobre um problema" writes to the support, and our team decides by the authorizations, outside the screen.

## 6. The full address, by request

25. **The address is never copied.** When released, it is read from the property at each opening, after the gate, by a port that answers only the columns of criterion 7. So removing or anonymizing the property takes effect at once. **Changing the address ends the release** (criterion 29): the owner agreed about the other one.
26. **Asking.** The person chooses one of three reasons: "Tenho um cliente interessado", "Quero marcar uma visita", "Quero conhecer o imóvel antes de oferecer". **No free text:** it would carry the name of a customer to another account. The screen says what the captor will read: name, CRECI, WhatsApp for partners and the reason.
    - One request open or released for each offer and account. Asking again with the same key gives the first one.
    - **10 requests a day for each account, and 5 waiting for the same captor.** After a refusal, 7 days before asking for the same offer.
    - Without an answer in 7 days it expires, by the date and without a job. A property Reservado takes none.
27. **Answering.** The captor reads who asks and answers:
    - **"Liberar endereço"** needs the mark "O proprietário concordou em mostrar o endereço a este corretor.", never marked before, and a term: 7, 15 or 30 days, 30 at most [R]. **[confirmar]** the mark, the legal basis and the term.
    - **"Não liberar"** asks for no reason. The other side reads "Não liberado", and nothing more.
28. **The record of a request,** kept for both sides:

| Kept | Captor reads | Asker reads |
|---|---|---|
| Who asked: professional name and CRECI of that day | yes | its own |
| WhatsApp for partners of the asker | yes, until the request ends, and never after `expires_at` or `released_until`, also before the routine of criterion 29 writes the end | its own |
| Reason, day and time | yes | yes |
| Code of the property | yes, with the link | yes |
| Answer, day, until when | yes | yes |
| Cause of the end, `end_cause` | yes | **no,** but for `restore` and `date` |
| Who answered, inside the account | yes | no: only the account |
| Mark that the owner agreed, with the version of its text | yes | no |
| Each day that the address was opened | yes: "Abriu o endereço em 27/12/2026" | yes |
| The address itself | **never stored in the request** | |

29. **Opening it** is an action with a record of its own, one line for each account and day, and an audit record in the account of who opens. The screen shows the address with "Endereço liberado para você até 26/01/2027. Não repasse." It leaves the memory of the page after 5 minutes, as the registry number does.
    - **The day and the audit record are stored before the address is answered:** if storing fails, no address leaves. In this order: (1) the address is read, in **one** statement with the gate, the number of the reader in the offer and the authorization of every day since the request, and with any of them old there is no address; (2) in one transaction, the row of the request is locked, its state and its three numbers are checked again, and the day and the audit are stored; (3) after the commit, the answer.
    - **The release ends, and never opens again,** by: its date; "Encerrar acesso" of the captor; the closing of the offer; another authorization in the place of the one confirmed, or another signed file in it; a change of the owners; **a change of any part of the address that a release shows** (the columns of criterion 25, `floor`, `district`, `city` and `state`), also of a corrected typing; the asker taken out of "Quem vê"; or when either account no longer takes part. Who still needs the address asks again.
    - **At once, without any tolerance:** another authorization or another file in it, a change of the owners, a change of the address, leaving "Quem vê", and what **our team** does to either account: suspending the account, suspending or refusing the CRECI (release 5), blocking the catalogue. Undone one second later, the address still does not open. Two numbers do it, both only of the server:
        - **of the reader in the offer,** `epoch` of `properties.catalogue_accesses`: a line for each account that asked for that offer. It goes up, in the same transaction, for **every** reader when the owners change, when a part of the address changes, `floor` too, when another authorization becomes the one in force for sale, when its signed file changes or when it is confirmed (criterion 12); and for **each one who is out of the new audience** when "Quem vê" changes, also from "Todos os corretores" to chosen ones;
        - **of the account,** `access_epoch` of `auth.workspaces`: it goes up in the transaction of the suspension of the account, of the suspension or refusal of the CRECI and of the block, also when a script does it. Lifting any of them does not bring it down.
      The request keeps the three numbers of when it was made: reader in the offer, captor and asker. It is only released, and only opens, while the three are equal. `property.offer_access_ended` in the outbox, with `offer_id`, `reader_workspace_id`, `epoch` (the number after it went up) and `cause`, lets its consumer write `cancelled` or `ended` afterwards. **It ends only the requests whose number of the reader is smaller than `epoch`:** the event may be late, and a request made after it is valid.
    - **An authorization that takes the place by its first day** has no transaction. So opening and releasing also ask, `ReleasedAddress` and `OfferAccess::current` from the day of the request, that the authorization confirmed was the one that counted on every day since the request: one that took its place, even for a day, ended the release. The same one that only ended, expired or is without its file ends nothing: the gate closes the address meanwhile, and it opens again when the authorization does (criterion 18).
    - **With a tolerance of up to 5 minutes, only for who leaves by their own will or for an item missing in the profile:** changing the profile or the situation of the CRECI, changing one of the checked data, or asking to close the account. A routine of `catalogue`, when the API starts and every 5 minutes, writes `cancelled` in what is open and `ended` in what is released with an account that does not take part now. The same routine closes what is past its date, an open request after `expires_at` and a release after `released_until`, with the cause `date`. Who leaves and is back between two rounds keeps the release, **also when somebody tried to open meanwhile:** that attempt reads the 404 and writes nothing. While they were out, nothing opened.
    - **Out of the list** (`CATALOGUE_WORKSPACES`) only changes when the API starts, and, with the catalogue on, the first round of the routine ends **before the API answers anything**. When that round fails, or takes more than 30 seconds, the catalogue stays off until the API starts again, the rest works, and `ALERT_EMAIL` is told. With the catalogue off, nothing waits for that round.
    - **With `CATALOGUE_ENABLED` off, no released address opens,** by any route. Nothing ends by it: when it is on again, the address opens if its date did not pass and nothing above happened meanwhile. The days that it was off are not given back. While it is off, the numbers go on going up and the routine goes on running, without counting the switch as a reason: otherwise who left and came back would have the whole time off as tolerance, and not 5 minutes. **Only while `CATALOGUE_WORKSPACES` is kept:** with an empty list, every request and release ends at the next start, also with the catalogue off. Two servers on one database need the same list, because each one ends what is of an account out of its own.
    - **While the gate is only shut** for another reason, as a missing price, the address does not open, and opens again when it is solved.
    - **Each end keeps its true cause,** `end_cause`, written by who ends it. **The captor reads the cause,** and "autorização ou proprietário" is one cause only, without the name of anybody. A change of the address has its own, `address`. **The asker reads only that it ended or was cancelled,** as in criterion 19: another authorization or another owner is news of the captor and of the owner. The asker reads two causes: the restore, which is ours, and the date, which they already know.
    - **Limit, said to the captor before answering:** who read an address may have written it down.
30. **Two accounts in one row.** `catalogue.address_requests` has the captor and the asker, one of the lines of the closed list of criterion 44:
    - the asker is the active account of the `Actor`. The captor comes **from the offer**, found by the server, never from the request;
    - each account reads only the rows where it is one of the two, by its own column, and only the fields of its column in the table above. Two output types, two routes;
    - only the asker creates and withdraws; only the captor answers and ends;
    - no id of an account, a member, a person or a property of the other side is ever in an answer;
    - the audit record goes only to the account of who acted. The other side has the request itself.

## 7. Against copying the whole catalogue

31. No single measure stops who types by hand. These make it slow, visible and tied to a checked CRECI. **The card of the list already has price, title, neighbourhood, area, broker and cover,** so what counts is what was **shown**, not only what was opened:

| Measure | To begin [R] **[Q6]** | Variable |
|---|---|---|
| Pages of the list and options of its filters, together | 30 a minute for each person | none, in the code |
| Pages of the list | **40 a day** for each account | `CATALOGUE_PAGES_PER_DAY` |
| Different properties **shown** in lists | 300 a day for each account | `CATALOGUE_SHOWN_PER_DAY` |
| Different properties **shown** in lists | 3,000 in 30 days for each account | `CATALOGUE_SHOWN_PER_30_DAYS` |
| Different properties opened | 60 a day for each account | `CATALOGUE_OPENED_PER_DAY` |
| Different properties opened | 400 in 30 days for each account | `CATALOGUE_OPENED_PER_30_DAYS` |
| Results for a search | 120: page 11 does not exist, and the total above it is "mais de 120" | none |
| Cover | only of a property shown or opened to the account that day or the day before, so a page opened just before midnight keeps its photos | none |
| Photos beyond the cover | only of a property that the account opened that day or the day before | none |
| Largest photo | 1,024 px | none |
| Photos sent at a time | **10, of the catalogue alone.** The 20 of S 38 are of the sites: visitors of a site never stop the catalogue, nor the other way | none |
| Export, print page, list by captor, file | do not exist | |

    - The same property again, in the day or in the 30 days, does not count twice. The own ones never count.
    - **A page counts before it is sent.** One that would pass a number is refused whole: 429 with `Retry-After`, by the errors that exist (`rate_limited`, `daily_limit_reached`), and nothing of it is counted.
    - **Known point:** a refusal by the 30 days shows the shared text "Você atingiu o limite de hoje. Tente de novo amanhã.", and the next day may still be refused. `Retry-After` has the true wait. A text of its own needs another error in `shared_kernel`: write it before the catalogue opens to more than the first accounts.
    - Each variable has the number above when it is missing. Zero, a negative one, a text, or a day larger than its 30 days stops the API.
    - The first line uses the limiter of `auth`, by a port. The others count `catalogue.showings`, `catalogue.readings` and `catalogue.daily_totals`, under a lock of the account.
32. **What is recorded:**

| Table | What | Stays |
|---|---|---|
| `catalogue.showings` | account, offer and day: what the lists showed. Not who | 31 days, only to count |
| `catalogue.readings` | account, person, offer and day: what was opened | 90 days |
| `catalogue.daily_totals` | account and day: pages, different properties shown, different ones opened | 90 days |

    It is for our team, when somebody complains or copies. The captor does not see who looked, only who asked. **[Q7]** The cleanup that already runs erases them. **[confirmar]** the terms.
33. **Warning and block.**
    - At 80% of **any** number, of the day or of the 30 days, the API writes one line in the log, once for each account, number and day, with the id of the account, the name of the number and the total. So who stays every day just under the number of the day is seen by the one of the 30 days. `docs/ops/catalogue-totals.md` lists the accounts by the total of the 30 days.
    - **Who copies is blocked in the catalogue alone:** `catalogue.blocks`, written only by a script of `docs/ops/`. The API may only read it. A blocked account does not take part (criterion 1): it looks at nothing, its offers are out and its released addresses end. It does not depend on the list, does not touch the site nor the check of the CRECI, and ends only by the script. The person reads "O catálogo está fechado para você. Fale com o suporte." †
34. **Holding one offer:** `held_at` in the offer, written only by a script of `docs/ops/`, as the suspension of an account: the API has no permission to change it. The captor reads "Fora: em análise pelo Imobflix." and the way to the support. **While it is held the captor does not take it out,** by any way: offered again, it would be another offer without the hold. The answer is "Este imóvel está em análise pelo Imobflix e não pode sair do catálogo agora." † Removing the property is always possible, and restoring it finds the offer still held, with the texts to check again; while removed, it takes none of the 200 places. **The same property registered again is not offered either,** with the same answer: one with the same registry number (`registry_number_hash`), or with the same postal code and address, as the warning of repeated properties compares them, as one of this account that is held, removed or not. Who changes the address, or leaves out the postal code, still gets by it: the answer of our team is then the block of the account. **Holding and letting go each update, at once, the list of offers held kept outside the database** (criterion 42), with the id, the day and the last step. Applying it after a restore repeats the last step: it also lets go the one let go after the copy. **Letting go an offer whose property was removed closes it,** with its copy: removing had left it only for the hold.

## 8. Server

### Where things live

35. **A new crate `catalogue`, schema `catalogue`:** participation, requests, readings and every route. It depends on no other module. **The offer and its audience live in `properties`,** beside the copy, so the gate and the list are one query without crossing schemas.

| Port of `catalogue` | Implemented over | Answers |
|---|---|---|
| `BrokerDirectory` | `auth` | for a list of accounts: who takes part, professional name, CRECI, cities; what an account still lacks; and the `access_epoch` of each |
| `OfferReader` | `properties` | page, options of the filters, one offer, photo, whose offer it is. Everything after the gate, for one reader |
| `OfferDesk` | `properties` | for the captor: texts and photos of the copy, offer, audience, why something is out, closing |
| `ReleasedAddress` | `properties` | the columns of criterion 25, for one offer and one reader, after the gate |
| `OfferAccess` | `properties` | makes the line of `catalogue_accesses` of a reader, and reads its number and its cause (criterion 29) |
| `CatalogueLimits` | the limiter of `auth` | the 30 pages a minute of criterion 31 and the 20 searches of criterion 13 |

    **How the gate knows who takes part without a `JOIN`:** `catalogue` asks `BrokerDirectory` for the accounts of the list that take part now, and takes out the ones in its own `blocks`, and gives the ids to `OfferReader`. **The answer is never kept,** not even for seconds: a suspension has to work at the next request (criterion 1, S 12). Limit: it is good for some hundreds of accounts. Before 1,000, measure it, and change how the question is asked, not how long the answer lasts.

### New texts of the API †

They wait for the review of the owner, as the ones of the screens.

| Where | Text |
|---|---|
| Accepting the rules, with an old page | "As regras do catálogo mudaram. Atualize a página e leia de novo." † |
| WhatsApp para parceiros | "Informe um WhatsApp válido." † |
| Offering without a place | "Escolha pelo menos um lugar." † |
| Só quem eu escolher | "Adicione pelo menos um corretor." † "Escolha até 30 corretores." † "Este é o seu CRECI." † "Confira o estado e o número inteiro do CRECI." † "Não encontramos um destes CRECIs no catálogo. Confira com a pessoa." † |
| Confirming after a plain restore | "Confirme de 1 a 200 imóveis." † |

### Tables

```
properties.catalogue_offers
  id UUID PK (random, v4) · workspace_id · property_id UNIQUE
  audience TEXT CHECK ('everyone', 'chosen')
  partners_authorization_id UUID · partners_file_key TEXT · partners_confirmed_at · partners_confirmed_by_member_id
  held_at NULL · offered_at · offered_by_member_id · version BIGINT
  restored_from TIMESTAMPTZ NULL             -- hour of the backup of a plain restore. Filled: out until the captor confirms
  UNIQUE (workspace_id, id) · UNIQUE (workspace_id, property_id, id)
  FK (workspace_id, property_id) → properties.site_listings, without a cascade
  -- every write of the offer raises site_listings.version too, and that is the only `version` of the screen

properties.catalogue_audiences
  offer_id · workspace_id (the captor) · reader_workspace_id
  PK (offer_id, reader_workspace_id)
  FK (workspace_id, offer_id) → properties.catalogue_offers ON DELETE CASCADE
  INDEX (reader_workspace_id)               -- to erase the account of a reader

properties.catalogue_accesses               one line for each account that asked for that offer
  offer_id · workspace_id (the captor) · reader_workspace_id · epoch BIGINT
  epoch_cause TEXT NULL                      -- why it went up: 'authorization_or_owner', 'address', 'audience' or 'offer_closed'
  PK (offer_id, reader_workspace_id)
  FK (workspace_id, offer_id) → properties.catalogue_offers ON DELETE CASCADE
  INDEX (reader_workspace_id)

properties.catalogue_offer_photos
  catalogue_key UUID PK (random, v4) · workspace_id · offer_id · property_id · photo_id
  UNIQUE (offer_id, photo_id)
  FK (workspace_id, property_id, offer_id) → properties.catalogue_offers ON DELETE CASCADE
  FK (workspace_id, property_id, photo_id) → properties.site_listing_photos ON DELETE CASCADE
                                             -- so a photo of another property or account is refused

properties.site_listings                    INDEX (state, search_key(city)), for the list of a city

catalogue.participants
  workspace_id UUID PK · partner_whatsapp TEXT (E.164)
  rules_version SMALLINT · rules_accepted_at · rules_accepted_by_member_id · version BIGINT

catalogue.address_requests
  id UUID PK · action_id · offer_id · property_code INTEGER
  captor_workspace_id · asker_workspace_id NULL (null: that account was erased) · CHECK (they differ)
  asked_by_member_id NULL · asker_name · asker_creci · asker_whatsapp NULL
  reason TEXT CHECK ('customer', 'visit', 'evaluation')
  status TEXT CHECK ('open', 'released', 'refused', 'withdrawn', 'cancelled', 'ended')
  asked_at · expires_at · answered_at · answered_by_member_id
  owner_agreed_version SMALLINT NULL (required when released) · released_until DATE NULL
  reader_epoch · captor_epoch · asker_epoch BIGINT   -- the three numbers when it was asked (criterion 29)
  ended_at · captor_seen_at · asker_seen_at · version BIGINT
  end_cause TEXT NULL CHECK ('captor', 'offer_closed', 'authorization_or_owner', 'address', 'audience', 'participation', 'account_erased', 'restore', 'date')
  CHECK ((status IN ('cancelled', 'ended')) = (end_cause IS NOT NULL))
  UNIQUE (asker_workspace_id, action_id)
  UNIQUE (offer_id, asker_workspace_id) WHERE status IN ('open', 'released')

catalogue.address_openings
  request_id · opened_on DATE · opened_by_member_id NULL · PK (request_id, opened_on)

catalogue.readings
  workspace_id · offer_id · read_on DATE · member_id · first_read_at
  PK (workspace_id, offer_id, read_on)

catalogue.showings
  workspace_id · offer_id · shown_on DATE · PK (workspace_id, offer_id, shown_on)

catalogue.daily_totals
  workspace_id · day DATE · pages INTEGER · shown INTEGER · opened INTEGER
  PK (workspace_id, day)

catalogue.blocks                            only read by the API
  workspace_id UUID PK · blocked_at
```

- `address_requests` has no address, no title and no district. The code is what the anonymizing of an owner also keeps (P 20).
- An expired request, open past `expires_at`, is not in the way of a new one: asking changes it to `cancelled`, with the cause `date`, in the same transaction. One released with its date gone changes to `ended`, with the same cause. One with any of its three numbers old changes to the one of the two that fits, with the cause of that number.
- `asker_whatsapp` becomes null when the request ends: the database refuses a number in a request that is not open or released.
- `end_cause` keeps the first cause that is written: who arrives later does not change it. An old number of the reader gives `epoch_cause`; an old number of an account gives `participation`. **Every statement that ends a request has `WHERE status IN ('open', 'released')`,** also the ones of a script: without it a second end would write over the first. The one exception is `erase-account.sql`, which empties the rows of the asker in every state and, by a `CASE`, ends only those two.
- `restored_from` is filled only by the script of criterion 42. The API only empties it, by the confirmation of the captor.
- **Asking** makes the line of `catalogue_accesses`, or reads the one that is there, before the request is written. A line without a request does nothing.
- `auth.workspaces` gains `access_epoch BIGINT NOT NULL DEFAULT 0`. The API may update that column. `suspend-account.sql` and the script of the block raise it too. **It only goes up:** the only write is `access_epoch = access_epoch + 1`, never a value that somebody read or sent. The same with `epoch`.
- Erasing a copy closes its offer first, in the same function (`site_listing_copy::erase`), so `property.offer_closed` is always written. There is no `ON DELETE CASCADE` from the copy: an erasure that forgot the offer fails in a test instead of closing it in silence.
- **Saving the copy takes where it appears.** It only changes `is_chosen` when "No meu site" changed, and photo rows that stay chosen keep their keys while the copy is on the site **or** offered. While it is offered, a photo that enters the copy by either screen gets its key of the catalogue in the same transaction. No column is added. The key of a photo in the catalogue is in a table of its own. A row with `is_chosen` false is a copy that is not on the site, which that table already accepts.
- Locks: property, copy, offer, in this order, after the ones of ADR 0004. A request locks only its own row.
- Three migrations, one for each module (`catalogue`, `auth` and `properties`), only with additions. The new schema enters `grants.sql`. `held_at` is out of the columns that the API may insert or update, and `catalogue.blocks` has only `SELECT`. Of a request, the API may update only what changes: never the offer, the code, the two accounts, who asked, the reason nor when.

### Routes

36. All with `Actor`, `Cache-Control: no-store`, the header `X-Workspace-Id`, and 404 for who does not take part (criterion 3). None is public. Until the rules are accepted, only the participation answers.

| Route | Does |
|---|---|
| `GET /api/catalogue/participation`, `PUT` the same | whether the account takes part, what is missing, WhatsApp, rules |
| `GET /api/catalogue/places` | cities, and types and districts of one city |
| `GET /api/catalogue/offers` | one page, with `total` up to 120 and `has_more` |
| `GET /api/catalogue/offers/{offer_id}` | one offer, `is_mine`, and the own request to it |
| `GET /api/catalogue/offers/{offer_id}/photos/{catalogue_key}/{width}` | WebP, after the gate. Read whole: 1,024 px at most, and 10 at a time (criterion 31) |
| `GET /api/catalogue/desk` | the own properties: offered, out with the reason, and what may be offered |
| `GET`/`PUT`/`DELETE /api/catalogue/desk/{property_id}` | texts, photos and audience; offer or change; take out |
| `POST /api/catalogue/desk/confirm` | after a plain restore, puts back the offers **to all** of the list sent, each with its `version`. One to chosen ones in the list: 422, and nothing changes |
| `POST /api/catalogue/desk/{property_id}/confirm` | the same for **one** offer to chosen ones, with its `version` and the whole audience that the captor saw and left. The audience sent is written before the offer appears, in the same transaction |
| `POST /api/catalogue/brokers/search` | the name for one CRECI. In the body, never in the address |
| `POST /api/catalogue/offers/{offer_id}/requests` | ask |
| `GET /api/catalogue/requests/sent`, `…/received` | the two sides, 20 for each page |
| `POST /api/catalogue/requests/{id}/withdraw`, `…/release`, `…/refuse`, `…/end` | the actions of each side |
| `POST /api/catalogue/requests/{id}/address` | opens the released address, and records it |
| `GET /api/catalogue/notices` | the numbers for Início |

    `PUT`, `DELETE` and the actions carry `version`: an old one is 409. `GET /api/me` gains `catalogue_enabled`, true when the switch is on, the account is individual, and the list has its id. What else is missing is said by the participation (criterion 3). The routes stay out of the chat and of the MCP (`channel_routes.rs` keeps them closed).
37. **A photo has a key of its own in the catalogue,** `catalogue_key`, random and new at each offer. **It is looked for together with the offer:** the key of a photo of another offer is 404. The width is one that the photo has, up to 1,024. It never is the `public_key` of the site, whose route answers anybody: with the same key, who left the audience would go on opening the photo there, and one key would say that the property is on the site. The route of the site does not know the ones of the catalogue, nor the other way. Photos answer `private, no-store`: a signed address would go on opening for minutes after the gate shut. The photo route never shows a path of the storage.

### Switches

38. The first two start off, and a value that is not valid stops the API:

| Variable | Effect |
|---|---|
| `CATALOGUE_ENABLED` | needs `PROPERTIES_ENABLED`. Off: routes 404, nothing on screen and no released address opens; back on, the ones whose date did not pass open again (criterion 29). What was stored is still refreshed, closed, erased and restored |
| `CATALOGUE_WORKSPACES` | the accounts of the list, separated by commas, each as `id:UF-number`, for example `…:GO-12345`, with the CRECI that our team looked at. **A company goes with "-J",** `…:GO-12345-J`, as the screens show it: without it the company does not take part, and with it a person of the same number may too. A number of only zeros is refused. **An account whose CRECI is not the one of its item does not take part:** the profile is typed by the person. Empty: none. **`*` is refused, and the API does not start with it,** until release 5 is on. The same CRECI in two accounts is refused too: one of the two was not checked. An account enters after the steps of S 50, without opening the card |
| the five of criterion 31 | the numbers to begin with |

### Personal data

39. **Copy of one's own data:** the participation, what the person opened in the last 90 days, the requests that the person made or answered, and the offers. The other side appears as professional name and CRECI. **Of a captor, only while the screen of who asked would name them:** when the offer is not seen now, or the catalogue is off, the file leaves the name out. **Of a request, the file has only the column of the table of criterion 28 for that side:** for who asked, the cause of the end is empty, but for `restore` and `date`.
40. **Erasing an account:**
    - its offers close, with their audiences and keys of photos;
    - **as a reader,** its lines in `properties.catalogue_audiences` and `catalogue_accesses` of other accounts are erased, by `reader_workspace_id`: those tables have the captor in `workspace_id`, and the script of today erases only by it. An offer to chosen ones that is left without anybody goes on, seen by nobody;
    - the requests **to it,** as captor, are erased with their openings;
    - the requests **that it made,** as asker, stay with the captor, who gave out data of an owner and may have to say to whom: **professional name, CRECI, reason, and the days of the answer and of each opening.** The rest is emptied: WhatsApp, ids of the account and of the members. An open one is cancelled, and a released one ends. **[confirmar com advogado]** whether to keep it, the basis and for how long. Until the answer, it is kept;
    - its lines in `showings`, `readings`, `daily_totals` and `blocks` are erased. Whether a block has to outlive the login **[confirmar]**.
41. **Anonymizing an owner** erases copy and offer. The requests stay with the code, the accounts and the days. **[confirmar]**
42. **Restore:** every table of `catalogue`, and `catalogue_offers`, **`catalogue_audiences`**, `catalogue_accesses` and `catalogue_offer_photos` of `properties`, and `access_epoch` of the accounts, come back as they were in the database being left, not as in the backup. **Then every release that was live ends and every open request is cancelled,** with the cause `restore`: the address of a property may be the one of the backup again, and the owner agreed to show the other. The offers do not wait for the captor here. This is the restore that keeps the data of now (`restore-after-changes.md`). Otherwise an offer taken out would show again, who was taken out of "Quem vê" would see again, or an ended release would open. A backup older than the tables: no offer comes back. `docs/ops/` keeps two lists outside the database, with ids, days and, for the offers held, the last step, as the one of suspended accounts: the **blocked accounts** and the **offers held** by our team (criterion 34). Both are applied before the site opens. All of it is in the rehearsal.
    - **The plain restore** (`backup.md`) goes back in time and does not know who was taken out of "Quem vê", which address was ended, nor which offer left the catalogue after the copy. So **it comes back shut:** every open request is `cancelled` and every release `ended`, with the cause `restore`, and every offer waits for its captor, with `restored_from`.
    - **By a script,** `docs/ops/catalogue-after-restore.sql`, with the hour of the copy, in one transaction and with the API stopped. It needs nothing of the old database, so it also serves on a new server. It raises `access_epoch` of every account, so a request of before cannot open even if a row was forgotten. It ends with `CHECKED`, after counting that no request is open or released and no offer is without `restored_from`. With a copy older than the tables, it says so, changes nothing, and **also ends with `CHECKED`:** there is no offer to shut. Run twice before the site opens, it gives the same.
    - **Turning the catalogue off does not take its place:** the step is done also with `CATALOGUE_ENABLED` off.
    - **The captor confirms,** and only then the offer appears. The audience that came back is the **old** one, so:
        - **offers to all:** one button confirms them all at once. One that was limited to chosen ones after the copy came back as "a todos": the screen says so above the button, with "Quem vê" in each row;
        - **offers to chosen ones:** one at a time, with the names in sight, and each may be taken off before confirming. No button and no route confirms two of these together;
        - the offer still passes the rest of criterion 11: an offer held or of a blocked account does not appear by being confirmed;
        - changing the text, the photos or "Quem vê" of a waiting offer does not confirm it.
    - **The addresses do not come back in either case.** Who needs one asks again.
    - **Limit:** what was shown and opened after the copy is lost, so the totals of criterion 31 start lower.
    - **An obligatory step in `docs/ops/backup.md`,** written by part G with the code, in step 5 of "Restore", after the lists of closed and suspended accounts and **before the Deploy of step 7**:

      > **Shut the catalogue, still before step 7, also when it is turned off.** […] type the day and time of the copy, as `2027-01-15 03:00-03`, and press Enter:
      >
      > ```
      > read -r COPY
      > ```
      >
      > ```
      > docker exec -i <postgres container> psql -qAt -v ON_ERROR_STOP=1 -v copy="$COPY" -U imobflix -d imobflix < catalogue-after-restore.sql
      > ```
      >
      > **It must end with `CHECKED`. Without it, nothing was shut: do not open the site, and ask for help.** […] Then apply the list of blocked accounts and the list of offers held.

      The transaction is inside the script, so `CHECKED` is only said after it was kept. It refuses to run with the API connected: after the site opens it would take out what the captors already confirmed.
    - **A copy from before the catalogue** has no table where to put a block, and the Deploy brings them empty. So the Deploy goes with `CATALOGUE_ENABLED` out, the list of blocked accounts is applied, and only then the variable comes back. The offers held do not exist any more: they are held again as each captor offers the property again. The same after going back to a version from before the catalogue and forward again.

      And in step 8, the same day: "tell each account that had something in the catalogue that its offers are out until it confirms them, and that who had a released address has to ask again".

### What crosses two accounts

43. **Nothing else of the product reads or writes in two accounts.** Every other query goes on filtering by the active account.
44. **The closed list,** the second exception of `multi-tenancy.md`:

| Port or code | Table | What it reads or writes of another account | When |
|---|---|---|---|
| `OfferReader` | `properties.site_listings`, `site_listing_photos`, `catalogue_offers`, `catalogue_offer_photos`, `catalogue_audiences` | reads the columns of criterion 7 | after the gate |
| the gate of `OfferReader` | `properties.properties`, `properties.authorizations`, files of the authorization, photos | reads status, purpose, price, dates and whether there is a file, **only to decide.** Nothing of it is in an answer | at each reading |
| `ReleasedAddress` | `properties.properties` | reads the columns of criterion 25 and nothing else | with a release in force, after the gate |
| `BrokerDirectory` | `auth.broker_profiles`, `members` and `workspaces` | reads what criterion 8 shows, and whether the account takes part | at each request |
| the search by CRECI, only among who the entrance let in: neither blocked nor without the rules | none: over the answers of `BrokerDirectory` | reads the professional name of one account | criterion 13 |
| the copy of the own data (`own_catalogue`) | `catalogue.participants`, `readings`, `address_requests`, `address_openings` | reads what the person did, by its own memberships, with the columns of criterion 28 for its side; the captor only as `BrokerDirectory` answers | criterion 39 |
| the entrance of `catalogue`, over the answers of `BrokerDirectory` | `catalogue.blocks` | reads whether the captor, the reader or the account searched by CRECI is blocked, **only to decide.** Nothing of it is in an answer to another account | at each reading |
| the audience, by the captor | `properties.catalogue_audiences` | writes a line of the captor with the id of the reader | criterion 13 |
| asking for an address | `properties.catalogue_accesses` | writes a line of the captor with the id of the reader, and reads its number | criteria 26 and 29 |
| `BrokerDirectory` | `auth.workspaces` | reads `access_epoch` of the captor and of the asker, only to decide | criterion 29 |
| requests and openings | `catalogue.address_requests`, `address_openings` | one line for two accounts, by criterion 30 | sections 6 and 9 |
| WhatsApp for partners | `catalogue.participants` | reads the number of the other side | criterion 9 |
| consumer of the events, and the routine of criterion 29 | `catalogue.address_requests` | writes `cancelled` or `ended`, and the cause, by the id of the offer or of the account, never by one of a request | criteria 21 and 29 |

    - The functions that receive a reader other than the owner take a type of their own, `CatalogueReader`, which only the entrance of `catalogue` makes, after criterion 1. A repository that takes `workspace_id` never takes it. `properties` does not know that type, so it has its own, `CatalogueViewer`, which only the adapter of `app` makes, from a `CatalogueReader`.
    - **A test reads the source with two closed lists:** the files that name a table of the catalogue, `CatalogueReader` or `CatalogueViewer`, or that make one of the two, and the functions that take one of them. Adding a line to one of them is read by `security-qa`. The filter by account is proved by the tests of section 9, because many queries are put together while running.
    - A second test compares the columns that each function above asks for with criteria 7, 8 and 25.

## 9. Isolation tests

Accounts A (captor), B and E (chosen), C (in the catalogue, not chosen) and D (out of the list), each with an IM-0042 of its own.

45. **Every route of criterion 36** with each account: D gets 404 in all, once it passes what is common to every route, which answers first: suspended account 403, terms to accept 403, other account in the tab 409, old page 422, other channel 403, and method that does not exist 405. C gets for an offer only to B the same status, body and headers of an offer that never existed, in page, photo and request, and it is not in the list, the total nor the options of the filters.
46. **Marked text:** every column of the property, owner, authorization, file and note of A filled with a mark. No answer to B, header, log, audit, outbox or error has any, before, during and after a release. With the release, only the columns of criterion 25 appear, only in the route of the address, and only to B.
47. **Exact names of each JSON,** one by one: the offer for others, the request for the asker, the request for the captor.
48. B sends the id of A, of C or of a property in every body and address: nothing changes, and the captor of the request is still the one of the offer.
49. B cannot answer, release or end a request; A cannot ask for its own offer, withdraw for B, nor open the address by the route of B; C cannot read, by id, a request between A and B.
50. The request of B is in no audit, history, notice, search or export of C, and the audit of A has nothing written by B.
51. **Each row of criterion 18** changes the state by the real route, and B reads list, total, options, page, photo and address in the next request.
52. An offer closed at the same time as a release: whatever the order, the address does not open after the closing.
53. Turning the switch off, leaving the list, suspension, block and a CRECI that is not the one of the list, of A and of B: nothing of A opens, also with a photo address that was already known.
    - **At once (criterion 29).** With the routine and the consumer of the events stopped, B has a released address, and each of these is done **and undone in the next request:** suspending the account of A, and of B; blocking each; confirming another authorization, and going back to the first; another signed file in the same one; changing the number of the street, and putting it back; taking an owner out, and putting back; taking B out of "Quem vê", and choosing B again; the same from "Todos os corretores" to a list without B, and back to all. In every one the address does not open, a request made before cannot be released, and a new request works. E, who stayed in "Quem vê", goes on opening.
    - **With tolerance (criterion 29).** B changes the situation of the CRECI, tries to open the address, reads the 404, and puts it back without a round of the routine: it opens. With a round in between: it ended. The same with A, and with a missing item of the profile. Out of the list and in again, with two starts of the API: it ended, and no request was answered before the first round.
    - **Catalogue off (criterion 29).** With `CATALOGUE_ENABLED` off and the list kept, the route of the address is 404 for B. On again before the date: it opens, with the same date. On again after the date: it does not. Off, with A suspended and lifted meanwhile, and on again: it does not. Off, with B out by its own will for a round of the routine and back, and on again: it does not.
    - Another authorization confirmed, and an owner added, removed or changed: the address released before does not open at the next request, with the consumer of the event stopped, and a request made before cannot be released. An authorization that takes the place by its first day: at 00:00 nothing opens, and after the confirmation it does not come back.
    - The test of criterion 44, with a file added on purpose that names a table of the list: it fails.
    - **Only in the catalogue (criteria 11, 14 and 17).** A property offered and not on the site: its page and its `public_key` are 404 on the public site. With the texts not checked, or no chosen photo, B does not see it. Its district changed: the next request of B is 404. Its texts saved again with the same photos: the photos that B has open go on opening.
    - The key of a photo in the catalogue is 404 in the route of the site, and the one of the site is 404 in the catalogue.
    - B erased: no audience has its id, and A reads name, CRECI, reason and days of the request, without WhatsApp. A backup from before B left the audience, by the restore that keeps the data of now: B does not see the offer.
    - **Plain restore (criterion 42).** The backup has an offer of A to all, one to B and E, a released address of B and an open request of E. After it, A takes B out of "Quem vê", ends the address and takes a third offer out of the catalogue; our team holds a fourth and blocks F, another captor with an offer to all. The backup is restored by the commands of `backup.md`, as they are written there, up to step 7. In the first request after it:
        - no account sees any offer, in list, total, options, page or photo, and the address does not open for B nor for E;
        - A confirms all at once: only the ones to all appear. The same call with the one to chosen ones inside is 422, and none appears;
        - A opens the one to chosen ones, reads the names of B **and** E, takes B off and confirms: E sees it, B gets the 404;
        - the addresses of before go on shut, and a new request works;
        - the one held and the ones of F do not appear, even confirmed;
        - the same with `CATALOGUE_ENABLED` off during the restore and on after it, and on a new server without the old database.
    - **The step is there:** a test reads `backup.md` and fails when the call of `catalogue-after-restore.sql` is missing, or is after the Deploy. Without the script, the test of the plain restore fails.
    - **The true cause (criterion 29).** Each value of `end_cause`, by the real route: the captor reads its text, and the bytes that the asker receives are the same for every cause but `restore` and `date`, in the screen, in the routes and in the file of criterion 39.

## 10. Acceptance criteria

Beside the rules above, which are criteria too:

54. **Journey:** Ana Exemplo offers a flat for sale to all, with the texts checked and the authorization confirmed. Bruno Inventado filters Goiânia by neighbourhood and price, opens it and asks for the address for a customer. Ana sees the request on Início, marks that the owner agreed and releases it for 15 days. Bruno opens the address. Ana reads the day that he opened it. On the 16th day it does not open any more.
55. A property for sale and for rent shows only the sale, and no answer **of the catalogue** has the rent, the purpose or a word about them. The site of the captor, when on, shows the rent: the catalogue never says that it hides it. When only the authorization of the rental is in force, it is not in the catalogue.
56. The last day of the authorization, and the last day of a release, still open at 23:59 and not at 00:00 of Goiânia, with the server in UTC.
57. A new authorization in force takes the offer out until it is confirmed again.
58. The 61st property of the day is 429, the first one again is not, and after midnight in São Paulo the count starts again. Two requests at the same instant never pass the number together. The same for the 41st page, for the page that would show the 301st property of the day and the 3,001st of the 30 days, each with the variable changed to a small number. Somebody who sees 290 new ones a day has the warning of the 30 days on the 9th day, and is refused on the 11th.
    - 10 photos of the catalogue being sent do not make one of a site wait, and 20 of the sites do not make one of the catalogue wait.
59. Page 11 does not exist. With 121 results the total says "mais de 120".
60. A request repeated after a lost answer is one request. The 11th of the day is refused, and what was chosen stays on the screen.
61. A refusal reads the same whatever the reason, and asking again before 7 days says from which day.
62. Editing the description in the catalogue changes the site, and the sheet said so.
63. Properties on the site before the catalogue was turned on are in no answer of it.
64. axe without failures, keyboard only, 320 px with text at 200%, 360, 768, 1024 and 1280 px.

| Level | What |
|---|---|
| Unit | who takes part; the numbers of criterion 31 and their variables; reasons for being out; terms of a request; what each side reads |
| Database | the gate against each state and audience; closing in each way out; limits at the same instant; refresh without a change |
| HTTP | exact names; 404 identical; versions; routes closed to other channels |
| `app` | every column decided; every table in the erasure, the closing of the account, the restore, the own data and the grants; switches |
| Playwright, e2e-stack | the screens; the journey with two real sessions |

## 11. How to split the work

**Only the owner of a file changes it.** Who needs another type, port or column stops and asks **0** or **T1/T2**. Paths are of `backend/crates/`, unless they start with `frontend/`, `backend/app`, `docs` or `deploy`.

| | Part | Files, only of this part | Waits for |
|---|---|---|---|
| **0** | Contract | the skeleton of `catalogue/**`, with every route answering 404; `backend/{Cargo.toml,Cargo.lock,Dockerfile}`, `backend/app/Cargo.toml`; the places of the crate in `backend/app/src/{http,main,config,settings}.rs` and in `backend/app/src/tests.rs`; the variables in `deploy/`; the names of the events in `shared_kernel`; `catalogue_enabled`, false, in `GET /me`; the words of the audit; `frontend/openapi.json` and `frontend/lib/api/schema.d.ts` | the site |
| **T1** | Tables of `catalogue`, and `access_epoch` | `catalogue/migrations/**`, the migration of `auth`, `backend/app/src/grants.sql`, `docs/ops/{erase-account,restore-keep,suspend-account}.sql`, and the tests of the whole database | 0 |
| **A1** | Participation, limits, counts, blocks, and the routes of the desk and of finding | `catalogue/src/application/usecases/{participation,desk,finding,counting}/**`, `catalogue/src/infra/database/{postgres_participant,postgres_counting,postgres_block}_repository.rs`, `catalogue/src/infra/http/{participation,desk,finding}/**` | 0, T1 |
| **A2** | Requests, openings, routine that ends releases | `catalogue/src/enterprise/**`, `catalogue/src/application/usecases/{request,routine}/**`, `catalogue/src/infra/database/postgres_request_repository.rs`, `catalogue/src/infra/http/{request,notices}/**` | 0, T1 |
| **C** | Who takes part, with the join of `postgres_public_broker_repository.rs`, search by CRECI, numbers of the account, the real `catalogue_enabled` | `auth/src/infra/database/postgres_catalogue_broker_repository.rs`, `auth/src/application/usecases/catalogue_broker/**`, `auth/src/{context,lib}.rs`, `auth/src/infra/http/session/mod.rs` | 0, T1 |
| **S** | The copy with where it appears (criteria 6, 11 and 17) | `properties/src/infra/database/{postgres_site_listing_repository.rs,postgres_site_listing_repository/tests.rs,site_listing_copy.rs}`, `properties/src/application/usecases/site_listing/save.rs` | the site |
| **T2** | Tables of the offer, and closing it with the copy | the migration of `properties`, `properties/src/{lib,context}.rs`, the empty files of B1 and B2, `site_listing_copy.rs::erase`, `properties/src/infra/database/{departed_reads,departure_columns}.rs`, and the files of T1 again. The person of T1 | T1, S |
| **B1** | The side of the captor | `properties/src/application/usecases/catalogue_desk/**`, `properties/src/application/repositories/traits/catalogue_desk_repository.rs`, `properties/src/infra/database/{postgres_catalogue_desk_repository,catalogue_epoch}.rs`, and one call of `catalogue_epoch::raise` in each place that writes an owner, an authorization or the address | T2 |
| **B2** | The side of the reader | `properties/src/application/usecases/catalogue_reader/**`, `properties/src/application/repositories/traits/catalogue_reader_repository.rs`, `properties/src/infra/database/{catalogue_gate,postgres_catalogue_reader_repository}.rs`. It does not change `site_listing_gate.rs` | T2 |
| **D** | Finding, on screen | `frontend/app/(app)/imoveis/catalogo/{layout,page}.tsx`, `…/catalogo/[id]/**`, `frontend/features/catalogue/{shared,list,property}/**`, `frontend/features/properties/shared/components/property-areas.tsx`, `frontend/components/shared/page-permission.tsx`, `frontend/e2e/catalogue.spec.ts` | 0 |
| **E1** | Offering, on screen | `frontend/app/(app)/imoveis/catalogo/meus/**`, `frontend/app/(app)/imoveis/[id]/page.tsx`, `frontend/features/catalogue/offer/**`, `frontend/features/my-site/**`, `frontend/components/shared/listing-copy/**` (new), `frontend/e2e/catalogue-offers.spec.ts` | 0, S |
| **E2** | Requests and Início, on screen | `frontend/app/(app)/imoveis/catalogo/pedidos/**`, `frontend/app/(app)/page.tsx`, `frontend/features/catalogue/{requests,home}/**`, `frontend/e2e/catalogue-requests.spec.ts` | 0 |
| **F** | Wiring | `backend/app/src/**` but what is of T1 and T2: the ports, the variables of criterion 38, the consumers, the routine, the cleanup, the own data, and `backend/app/src/tests/catalogue/**` | A1, A2, B1, B2, C |
| **G** | Operation | `docs/ops/catalogue-{after-restore,block,hold,totals}.sql` and their pages, `docs/ops/{backup,restore-after-changes,deploy,next-deploy}.md`, `backend/app/src/tests/catalogue_operation.rs` | T2 |
| **H** | Whole journey | `frontend/e2e-stack/catalogue.spec.ts` | all |

- **At the same time after 0 and T1:** A1, A2, C, D, E2 and S. After T2: B1, B2 and E1.
- **The lists of the source are of everybody:** each part adds the lines of its own files, and nothing else, to `only_these_files_reach_another_account` and `only_these_functions_take_the_reader` (`backend/app/src/tests/catalogue.rs`) and, in `properties`, to `departed_reads.rs`.
- **What belongs to nobody by its files alone:**

| What | Part |
|---|---|
| **Condition of the switch.** Raising `access_epoch` when a CRECI is suspended or refused by our team, in the same transaction; a barred CRECI does not take part, and reads the missing item `creci_check` | C, with the check of the CRECI of release 5. Who is barred is out: done. **Pending:** nobody calls `raise_access_epoch` of `postgres_catalogue_broker_repository.rs`. Until `PostgresPlatformCaseRepository::decide` calls it, in its transaction, an address released before opens again if our team approves that person again before the routine of criterion 29 ends it |
| The consumer of the two events runs also with `CATALOGUE_ENABLED` off: a property is removed and erased all the same, and an event left there holds the erasure of its account | F, done in `dispatcher.rs` |
| `BrokerDirectory::member_of` and `member_names`, over `auth.members`: the member that is not deleted, of this person in this account; and the names of all of them, also of who left, for `answered_by` | C |
| `OfferDesk::properties_of_codes`, the property and the title of a request received, also after the offer was taken out; and `to_confirm`, how many offers wait after a plain restore | B1 |
| Ending every live request after the restore that keeps the data of now | T2, done in `restore-keep.sql` |
| Going back to a version from before the catalogue and then forward again: the tables are new and empty, so the catalogue only turns on after the list of blocked accounts, kept outside the database, is applied again, and the offers held are held again as they come back (criterion 42) | G |
| **B2 is not turned on without B1:** only B1 raises the number of a reader when the authorization, an owner, the address or "Quem vê" changes. Without it, an address released before goes on opening after them | Done: F has both |
| The two tests that say that every route is 404 prove little. Each part takes its routes out of them and puts in their place the accounts A to E of section 9 | A1, A2 |

- "Conferir textos e fotos" is in `features/my-site`, and a feature never imports another. E1 moves that form to `components/shared/listing-copy/`, and both screens use it.
- Everything goes in turned off, and the API refuses `CATALOGUE_ENABLED=true` outside `APP_ENV=development` until everything below is done:
    - part G, and part F with every test run;
    - barring a CRECI, by our team, raises `access_epoch`;
    - the texts of "For the legal review" read, and the † texts read by the owner;
    - `CATALOGUE_WORKSPACES` with a company written with its J: `GO-12345-J`.
- **When the API starts,** one round of the routine of criterion 29 runs before any answer. If it fails, or takes more than 30 seconds, the API starts with the catalogue off, says so in the log, and only another start turns it on: the rest of the CRM does not wait for it.

**Documents to update with the code:** `multi-tenancy.md` (criterion 44), `docs/ops/backup.md` (the step of criterion 42), `properties.md` (P 68 to 71 cite this file), `broker-site.md` (S 20: "Onde aparece"), ADR 0004 (the offer in the order of the locks), `decisions.md`, `properties-frontend.md`, `screens/my-site.md`, `screens/properties.md`.

## For the legal review [confirmar]

1. Whether the authorization of the owner covers other brokers, what it has to say, and whether the mark of criterion 12 is enough.
2. The address as data of the owner: legal basis, the mark of criterion 27, the term, and how long the record of who read it is kept, also after the account of who read it is erased (criterion 40).
3. The rules of the catalogue, above all not advertising a property of another broker without an agreement.
4. How name and CRECI appear, also of a company; and whether capturing asks for a CRECI (P 71).
5. Whether showing a property only to brokers is advertising, with what an ad requires.
6. The records of criterion 32, kept 31 and 90 days, and what the Privacy text says of it.
7. The Terms, which today do not describe one account showing something to another.

## Out of scope

Rent and season rent; agencies and their "só com a equipe"; developments; the percentage (release 7); showing the property of another on the own site (release 8); a deal linked to it and its stages (release 9); the contact of the owner; scheduling a visit; messages inside Imobflix; e-mail of a request; alerts of a new property; map; search by text or by captor; a screen for disputes; comparing repeated properties; the chat and the MCP.

## Questions for the owner

The text already follows each recommendation, and the code is written by them. The owner has not answered: Q2 and Q3 change the tables, the others are one line or a variable.

| | Question | Recommendation | With another answer |
|---|---|---|---|
| **Q1** | Does publishing put the property in the catalogue too? | Yes, already marked for a new publication, and the broker may take it off. What is on the site today does not enter alone | Always, without a choice: "No catálogo" leaves the sheet of criterion 14, and P 68 changes |
| **Q2** | Does every broker see the full address? | No: the neighbourhood for all, and the address by request, with a record | The columns of criterion 25 enter criterion 7, and section 6 leaves |
| **Q3** | May the captor release the contact of the owner? | No. The other broker talks to the captor | One more mark in criterion 27 and two fields in the record |
| **Q4** | May somebody who offers nothing look? | Yes, with a checked CRECI. Asking for something in return would empty the catalogue at the start | One more line in criterion 1 |
| **Q5** | Does it wait for the screen that checks the CRECI (release 5)? | It may start with a short list, checked by hand | Nothing changes but the order |
| **Q6** | Are 40 pages a day, 300 properties shown and 60 opened a day, and 3,000 shown and 400 opened in 30 days, good limits? | Yes to begin, and look again after a month of use | A variable, without a new version |
| **Q7** | Does the captor see who looked, or only who asked? | Only who asked. Being watched keeps people from looking | A list in "Meus no catálogo" |
