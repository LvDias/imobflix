# Who brought the customer, and who sees it

Built by T3. Only in an agency (`Workspace` of kind `agency`). In an individual account no column below is written, no field below is answered, and everybody with `customer:read` sees every customer, as always.

## The rule

- **`customer:read_all`** opens everything: every role of an individual account with customer access, and only owner and admin of an agency.
- Without it, a person sees the customers they brought (`owner_member_id`) or attend (`assignee_member_id`), and the deals they are in charge of. Everything else answers like a record that does not exist.
- Being in a deal does not open the whole customer: the party comes with `access: "deal"`, without what the person could not open, and what is missing to close is only `restricted`. In that deal the person still schedules follow-ups and sends files (`targets::scope_of_contact`); putting the customer in another deal is refused.
- The rule fails closed: an `Actor` without the permission and without a known membership sees nothing.

**One place each:** `application/scope.rs` turns the `Actor` into a `Scope`; `infra/database/scope.rs` writes the SQL. Repositories take a `Scope`, not a `workspace_id`. Never write `owner_member_id` or `deal_assignees` in a `WHERE` of visibility elsewhere. Another module asks `customers` (`deal_names`), never the tables.

A new customer route needs a case in `every_customer_route_hides_the_customer_of_another_broker` (`app/src/tests/customer_ownership.rs`), or that test fails.

## Who filled what

`contact_data_facts` has one row per contact, block (name, WhatsApp, e-mail, document, RG, address, birth date, marital status, profession) and member who filled it. **What is not written there cannot be recovered later.**

- Correcting what the broker who brought the customer filled keeps their last value, encrypted, in `kept_value`, for 30 days. The 6-hour cleanup erases the value; the fact and its date stay.
- Emptying it is 409 `refused` for anybody else, except the e-mail, which keeps the last value of who brought the customer.
- Name, WhatsApp and e-mail always go with the broker (`DataBlock::always_goes`): the fact only says whose value. A merge may choose between two of them, and they are never an item of an erasure request.
- A merge between contacts of different origins is 409, and so is one that would drop the broker's value. A broker merges only two customers they brought.
- After a merge, a block has only the facts of the contact its value came from. When a deal the person does not see puts the two on opposite sides, the refusal is 409 without the deal. The contact that stays takes the person in charge of the other when it has none, and the audit says who. When both have one, the person in charge of the contact that goes loses the access, and the merge screen has to say so before it is confirmed.
- `contact_documents.sender_member_id` says who sent a file; the file sent by who brought the customer is removed only by them (409).
- The export brings `kept_values`; anonymizing deletes the facts.
- A customer from a site form belongs to the agency and has nobody in charge.

## What owner and admin do, and the broker

- `PUT /contacts/{id}/assignee`: only owner and admin. The one before loses the access they had only by this, and their follow-ups without a deal go to "Sem responsável" with `assignee: null` (`still_attends`), the same as after a merge or after leaving a deal. Who brought the customer does not change and still sees them. The audit has the ids of the one before and the new one. A person who already attends the same document is 409 `refused`.
- `PUT /follow-ups/{id}`: an `assignee_id` that is sent is a choice and has to see the customer or, when there is one, the deal, even when it is the one already stored (422). Null or omitted keeps whoever is stored, to edit the text or the date of one that is nobody's; moving it to another customer or deal checks that person again. Someone else handing it over in the meantime is a 409. In an agency, `contact.access` says whether the reader can open the customer.
- `POST /contacts/{id}/restore-data`: who brought the customer goes back to the value kept for one block. Neither the answer nor the audit says the value.
- `GET /contacts/ownership-reviews`: contacts registered with "Eu trouxe". `is_repeated` is worked out in each query, against older contacts of the agency with the same document or WhatsApp. A reviewed contact comes back if it becomes repeated later (`POST /contacts/{id}/ownership-review` keeps what the person saw). Limit: one reviewed as repeated never comes back, not even if it repeats another contact later.
- `origin.repeated` in `getContact`: other contacts with the same document; the same WhatsApp alone does not count, because families share it. It never goes to a broker, not even empty.
- Exports: 10 per person per hour and, in an agency, 50 per day. The numbers are constants in `usecases/privacy/export.rs`.

## What holds a deal at a departure

`customers.hold_facts` (criterion 42), only in an agency. **What is not written there cannot be recovered later.** One place writes it: `infra/database/hold_facts.rs`, inside the transaction of the change. A new way of moving a deal or recording a proposal has to go through `deals::update`, `deals::insert` or `activity_changed`.

| Who does what | Fact |
|---|---|
| A person records a proposal in a deal, also when completing a follow-up, or turns their own record into one | `proposal`, with the time of now, never the typed one |
| A person creates, moves or reopens a deal into a stage of kind `documentation` | `documentation` |
| Closing the deal, or between two stages of that kind (today an account has only one) | nothing |
| The author removes their proposal or turns it into something else | ends that fact |
| Correcting a proposal that stays one, or anyone else editing or removing it | nothing |
| Taking the deal out of Documentação, or reopening into an open stage a deal closed from there | ends the `documentation` ones |
| Perdido, or removing the deal | ends all |
| Anonymizing that erases the deal | ends all, with nobody in `ended_by_member_id` |

- An ending by another person replaces the one by who recorded the fact, and never the contrary. Only a fact that is live, or ended by its own member in the 30 days before, counts at the departure (T6). T6 must check that the deal is in progress: a proposal recorded in a lost deal is live too.
- When the author removes the own record, or saves it as something else than a proposal, its fact ends, even if someone else had already changed the kind. One record never has two live facts.
- `stage_changed` in the history keeps the kinds of both stages, because names change. Rows from before have none.

## What only who brought the customer does

Removing the customer, or a deal whose main customer they brought, is 409 `refused` for everybody else, owner and admin too. Nobody makes the main customer of a deal someone of another owner, not even through a merge: the deal follows that customer.

## Asking to change who brought the customer

`customers.ownership_requests` (T5b), only in an agency. A customer of a broker can only go to the agency, and one of the agency can only go to the person in charge. Nothing changes until the other side accepts.

| Who asks | Who answers |
|---|---|
| The broker of the request (who brought the customer, or is in charge of it) | another owner or admin |
| Owner or admin, about someone else | that broker |

- One rule, in `entities/ownership_request.rs`. Only who asked cancels. A request nobody could answer is not opened (409), and nobody answers their own, also by a CHECK in the table.
- Accepting carries the `version` of the customer on the screen, and a different one is 409 `conflict`: who is in charge may have changed, and with it what the broker loses.
- Accepting to the agency keeps the person in charge and erases the values kept for the broker (`kept_value`). When someone else is in charge, the broker loses the customer at once; the screen has to say so before.
- **Repeated document.** It is checked where the customer would go. Who sees both contacts is told; who does not is told nothing: a broker opens the request as usual and the manager gets the reason on accepting. If it is the broker who accepts, the request is cancelled by the system and answers the same "Este pedido não vale mais." as any closed one; the audit of the agency says `repeated_document`.
- `reason` is a free text for the two sides only: never in the audit, the log or the history of the customer. Who no longer sees the customer reads neither the name nor the reason in the list.
- A colleague who attends the customer gets `open_request: null`, but reads in the history that there was a request and how it ended, on purpose: criterion 35 puts both there. The history never has the reason.
- An open request refuses a merge of either contact. Removing or anonymizing the customer cancels it, and changing the person in charge cancels one that would give the customer to the one before. Then nobody is in `answered_by_member_id`, and the audit of that change says `ownership_request: cancelled`.
- Locks: the contact first, then the request.
- A customer that goes to a broker by request counts as reviewed, also as repeated: both sides agreed, so it never enters the review list.

## Asking to erase the customer of a broker

`customers.erasure_requests` (T5c, criteria 37 to 41), only in an agency and only on the web. Owner and admin never erase at once what another person brought: `POST /contacts/{id}/anonymize` is 409 `refused` there, also when the broker already removed the customer: the request accepts a removed one, never a merged or an erased one. An individual account, and an owner or admin who brought the customer themselves, still erase at once (a broker never could: 403).

| Step | Who | What |
|---|---|---|
| Ask (`reason`, current password, optional file) | owner or admin, never the broker of the request | the whole customer, a block of data or a file |
| Contest (`is_attached`: what the page showed) | the broker of the request, up to `contest_until` | without the written request of the person by `attach_until`, it falls. With it, contesting stops nothing; if it was attached after the page was read, 409 `conflict` |
| Attach the written request | owner or admin, with the current password after `contest_until` | while the days to contest run, nothing is erased; after them, it is erased within the hour |
| Answer about a closing (`keeps_data`, `closing_ids`: what the page showed, and the current password for a no) | owner or admin, never the broker of the request | see "A deal closed after the request" |
| Cancel | owner or admin | nothing is erased, and the file is dropped: only an open or applied request keeps it, as the proof |

- The two numbers are `DAYS_TO_CONTEST` and `DAYS_TO_ATTACH` in `entities/erasure_request.rs`, **provisional** until the legal review and Luan. The last day of each term counts whole.
- `infra/jobs.rs` runs every hour in every API. `settle` locks the contact and the request, checks everything again and applies once. One that fails does not stop the others.
- One place erases, `infra/database/erasure.rs`, for the button and for the routine.
- After a request about the customer was contested and fell or was cancelled, any new one about the same customer needs the file from the start. Otherwise cancelling and asking again would wear the broker out.
- A deal closed in the last 5 years keeps the data, the whole customer or one item alike: nothing is opened (200 with the two dates), and one closed after the request follows the rule below.
- **A rental keeps the data the same way** (`rented`, in `infra/database/erasure.rs`): in force, or ended less than 5 years ago, for its landlords, tenants and guarantors and for the only owner of a property that is rented. In force, opening answers 409 with what to do first, and what was already asked, by a request, by a yes to who left or by the term of the copy, waits with no date. It is read with the customer, the deals and then the properties held (ADR 0004), so a rental registered or changed at the same time is always seen. The routine looks at a kept request again every hour, because the day changes when a rental is corrected or removed. A request past its term that a rental in force keeps, or that already has the date until when a rental or a deal keeps it, gets no new term when the broker leaves. Known limit: without that date yet it gets one, when nobody answered about a deal closed after the request, or when the rental ended and the hourly routine has not run since. The broker has more days to answer, and nothing is erased earlier. `kept_by` tells the page which one it is: `rental_in_force`, without a date, `ended_rental` or `deal`. While a question waits it explains `kept_anyway_until`, only for who can answer. Only the owner and the admins get it, also when it is a deal: the property of the rental may be one that the broker does not see, and a reason that came only sometimes would tell it. The date goes to everybody. And `of_rental`, in the answer of opening, says the same of the two dates.
- **What leaves of the properties with the whole customer is confirmed by who asks.** `GET /contacts/{id}/erasure-items` reads what the Anonymize preview reads, for any customer of the account, also one held, removed or gone, without saying which. In both, each line of a property has `has_left`: it left with its broker, and its page does not open. Opening the request sends back the ids of what leaves: the properties without another owner, the authorizations nobody else gave and the files of rentals ended 5 years ago. With the customer, the deals and the properties held, anything beyond them is 409 `conflict` and nothing is saved. What the server found is kept in `confirmed_erasures`, per customer, only ids. `POST` to the same address replaces the whole set, with the password, while a request about the whole customer is open. It is deleted when that request is cancelled, falls or is applied, and is never brought back by a restore. A request about one item has no lists.
- **The routine only erases what was confirmed.** It erases inside a savepoint and compares. With anything more, everything goes back, no file is removed, and the request waits (`items_since`) until somebody confirms again; less than confirmed goes on. Who can answer is told (`erasure_items`), again every few days, as with the question about a closing, and the broker who brought the customer is not. A deal or a rental that keeps the data ends the wait.
- **The same for who left.** Recording that they asked the agency, and the yes to what the broker passed on, send back the three lists, checked after `saw_held`. A list that is empty is an answer too: anything that leaves and is not in it is asked again, also in a request from before the departure. The `POST` works while the copy of the agency waits to be erased. That wait is `departure_contacts.items_told_on`, the last day somebody was told, and it ends when the copy goes or a deal, a rental or the package keeps it. The page of who left reads nothing of it, and they are not told. While it lasts, the last person who can answer does not stop being owner or admin. Owner and admin read who waits in `GET /member-departures/erasures-to-confirm`, without the name when the agency has no copy any more, and the notice says with `waits_in_departures` that it is there and not in the list of the requests.
- While one is open, merging and removing the customer are refused, also for the broker. One that only waits for the 5 years does not stop removing: it is applied to a removed customer too. It still stops merging; cancelling it allows the merge.
- Erasing the whole customer, by the button or by the routine, cancels its other open requests in the same transaction, with nobody in `cancelled_by_member_id`, and tells each side once that the data was erased; the audit record of the erasure has their ids. The routine applies the requests for a whole customer first, so nobody hears "nothing was erased" about somebody erased in the same run. Known limit: if applying the whole customer fails with an error, the item can still fall in that run.
- The list keeps the name and the reasons of a removed customer while the data is stored, or the broker could not tell whom to contest for. `is_contact_removed` says that there is no page to link to.
- A wrong current password counts as a failed sign-in.
- The broker never opens the file, only learns that it was attached and by whom. Opening it is in the audit and shares the limit of customer files. The file goes to the folder `erasure-requests`; the cleanup deletes only what no request points to.
- The e-mail of its own (`usecases/erasure/send_emails.rs`) goes out at any hour, at most one per customer and day, and names no customer. What it told is not told again by the daily one. It goes out only while a request of that day can still be contested.

### A deal closed after the request

Criterion 36. "After" is when the closing was recorded (`erasure_closings`), never the date typed. The closing counts while the deal still has the same `closing_id`, so reopening ends it.

- **Closed by an owner or admin who is not the broker of the request**, it is born confirmed, but only for the requests the page warned about: the deal has `erasure_request_ids` and the closing sends them back. A request left out is asked about, also to whoever closed. From a colleague or the broker the field is ignored.
- **Closed by anybody else**, the request gets one open question (`question_since`). Nothing is erased for lack of an answer. Who asked and everybody who can answer are told at once and every 5 days (`DAYS_BETWEEN_REMINDERS`); from the 15th day it `is_late`, which changes nothing else.
- **Yes** confirms only the closings shown: another one meanwhile gives 409 `conflict`. **No** covers the ones not confirmed and every later one, whoever closes it, and can still become a yes. It never undoes a closing already confirmed, and never hurries the days to contest.
- **An answer to a request that is already due** also writes `retained_until`, when a closed deal keeps the data, and tells who follows it (`retain`, the same as the routine), once for each date. Otherwise the page would say for up to an hour that the data is about to be erased. The request of a customer who left with the broker is always due, because who left contests nothing any more. **Known limit, for a customer who is still here:** it still says so until the routine runs, at most an hour, when the yes came before the end of the days to contest and they have just ended, or when the document is attached after them and a closing was already confirmed. Nothing is erased: the routine checks again first.
- **`kept_anyway_until`**, while there is a question and only for who can answer: until when another closed deal keeps the data even after a no. It comes from `kept_until`, the same calculation that applies the request, so a deal closed before the request holds also if it was reopened or if the customer was taken out of it.
- A closing nobody confirmed does not count for a later request either (`Closings::BeforeANewRequest`): if the deal is still closed, the new request asks again; if it was reopened, it is as if it never closed.
- A confirmed closing that was reopened still counts for a later request, as any closed deal does [to confirm by legal, with the 5 years]. In the request it was confirmed for, reopening releases the data.
- Erasing directly, without a request, counts every closing, because there is nobody to ask. So a customer who went from the broker to the agency with a closing nobody confirmed is kept for up to 5 years.
- **Known limits:** who closes is owner or admin as the request to the API began, so one demoted at that instant still confirms. A closing at the instant the last person who can answer leaves may open a question nobody can answer; nothing is erased, and the page says to invite another admin.
- Only this question waits forever. A broker who does not contest does not stop the erasure, and a contested request without the document still falls.
- **Who answers is checked in the transaction** (`AccountManagers`), and the last person who can answer an open question is neither demoted nor removed (409, `ManagerGuard` in `auth`). Both are implemented in `app`, because the modules do not know each other.
- The contacts of the deal are locked before the deal, as `settle` does.
- While it waits, merging is refused and removing is accepted.

## Telling who brought the customer

`customers.owner_notices` (T5b), only in an agency. One writer, `infra/database/owner_notices.rs`, in the transaction of the change. Nobody is told of what they did themselves (also a CHECK).

- In a deal, the one told is who brought its main customer. In a request, the broker of that request.
- `GET /owner-notices` answers by what the reader sees **now**: without the customer, `about` is null (a removed one is still named while its data is stored, with `is_contact_removed`, or the notice of an export would not say of whom); without the deal, `deal` is null and `fields` is empty. The rows only have ids and names of fields.
- `waiting_in_departures`, in the same answer, counts what waits in the page of who left (`listBrokerRequests`, `listErasuresToConfirm`, and the deals: `deals_to_answer` is the sum of the same field of each row of `listMemberDepartures`), by the state of the request: seeing the notices does not change it, and answering does. It is null for who may not answer.
- `deals_to_answer` and `in_agency.waits_for_agency`, of each deal, have one rule, `WAITS_FOR_AGENCY`. The page of the agency has those deals first, before its limit, so the number can always reach zero, and `listMemberDepartures` has the departures with one first, and then the newest. **Known limit:** when one is answered while somebody goes through the pages of that list, each one after it moves up a place, and the first of the next page goes to the page already read. Nothing is lost: it is there when page 1 is opened again, and `waiting_in_departures` still counts it. `without_commission` is not it: that one also has the deals still held.
- `previous_value` is the name, WhatsApp and e-mail that were replaced, encrypted per notice. Accepting a request to the agency and anonymizing erase it, and so does time (`usecases/owner_notice/erase_old.rs`, with the other cleanups): `OWNER_NOTICE_RETENTION_DAYS` after the change, seen or not, and a notice is deleted that many days after it was seen. Empty, the default, erases nothing. A merge moves the notice; an export has it, without saying who can read it.
- `contact_id` has no foreign key: a deal is locked before its customer here and after it in a merge.
- A notice is about a customer or about a property, never both (CHECK). `properties` publishes `property.captor_told` in the transaction of each write by the door (`infra/database/captor_notice.rs`), only in a broker's own property and only when another person writes, and `infra/events.rs` keeps it here. The event and the row have the names of the parts that changed, never a value nor the title. A new write route is decided in `told`, in `properties/src/infra/http/seen_tests.rs`.
- What one person changes in one property on one day is one notice until it is seen (`owner_notices_one_of_property`): the next change adds its part and its time. Code and title are read when the page is, in one query, and only of what the reader sees whole now: otherwise `property` is null and the kind is always `property_edited`. **Limits:** a request of the agency to change whose the property is tells nobody, and the captor only finds it on opening the property; a part that joins between reading the page and "seen" is marked without having been shown; the notice comes some seconds after the change, and is lost, though not the change, if the event is never delivered; the alert of the stuck queue tells the operation.
- The e-mail (`usecases/owner_notice/send_emails.rs`) follows the one of overdue charges: one reservation per person, account and day in `owner_notice_emails`, so two processes or a repetition never send two. What is seen before it goes out is not sent. Someone who left the account gets nothing.

## One CPF per person

| Index | Refuses the same document twice |
|---|---|
| `contacts_document_without_ownership_unique` | in the account, for contacts without ownership (all of an individual account) |
| `contacts_document_of_broker_unique` | for the broker who brought it |
| `contacts_document_of_agency_unique` | for the person in charge, in customers of the agency |

The document of a colleague's customer is accepted and says nothing about it. For the same reason, who only attends a customer that a broker brought gets 409 when filling in, changing or erasing the document, or changing between person and company, for any number (`refuse_document_of_another`, under the lock of the customer). Who brought it, the owner and admins may.

## Going back

Migrations are forward only. The version before this one runs on the new schema while no agency exists. `contacts_document_unique` can be created again only while no account has the same live document twice:

```sql
SELECT workspace_id, document FROM customers.contacts
WHERE document IS NOT NULL AND deleted_at IS NULL GROUP BY 1, 2 HAVING count(*) > 1;
```

With a row there, keep the new indexes or restore the backup made before the deploy. Never delete contacts to make the old index fit.

## The arrival in the individual account

`usecases/departure::ArriveUseCase` delivers each package.

**The routines of a departure** run once an hour, in two tasks (`infra/jobs.rs`), so that a large copy never holds a request with a term: `PackageRoutines` and `DepartureRoutines`. An operation of the storage has 45 s to start answering, with its retries, less than the 60 s of Caddy; a body that stops halfway is ended by the SDK. One that fails does not stop the others. Copying, arriving and ending a hold by its term wait for `DEPARTURE_PACKAGES_ENABLED`, off unless `true`: after a restore they would deliver again who was erased since the copy. The notices, the requests of the customers and the ones who left passes on always run.

- **Whole or not at all, and once.** The files are copied and compared first; the customer, the deals, the history and the end of the package are one transaction, which locks the package. Who has no individual account goes on waiting. The account comes from `MemberDirectory::individual_account_of`, never from a request.
- **The CPF or CNPJ does not repeat.** When the account already has it, the customer arrives without it, and `arrivals.repeated_document_of` says where it is. A removed or merged record does not count.
- **A deal arrives with the first of its customers,** in the stage of the same name or in Novo, and the others join it (`departure_package_deals.arrived_as`). What names a person arrives with them. A lost one stays lost, without a reason when the reason did not go.
- **What a customer looks for** (`property_searches`) goes inside the package of the customer, only when who leaves recorded it and without `has_other_author`.
- **Who referred a customer** is decided at the departure (`departure_package/referrals.rs`): only between two customers of who leaves, and only without `has_other_author`. It waits encrypted in `departure_referrals`, apart from both packages, and the second of the two to arrive brings it, so nothing arrives when one of them was erased or removed. The row goes when one of the two is erased by request, also in the account where they arrived, or when both arrived and the agency erased its copy of at least one, before or after; `referrals::hold` makes the arrival and the erasure wait for each other. `has_other_author` goes with its row: one that somebody else removed and who leaves recorded again has it false (known limit). Who already has another one there keeps it. No answer, log or notice says that one stayed.
- **The author is the broker or nobody,** and no `deal.closed` nor new lead goes out. The audit in the destination has the `system` channel and never says which account they came from.
- **Known limit:** a deal the broker removed before the second customer arrives stays removed, and that customer joins it there. In the same way, a deal emptied because its only customer was erased stays empty.

### The card of who arrived

- `GET /contacts/{id}/arrival` answers `data: null` for who did not arrive from an agency. It never says which agency: other people of the account read it.
- It is pending until "Já avisei" (`POST .../arrival/told`) and "Já conferi" (`POST .../arrival/reviewed`). The first time of each stays. `GET /contacts?arrival=pending` lists them, and its `meta.total` is the number in Início.
- The Imobflix sends nothing to the customer, and the agency does not see whether they were told.
- Who has the same CPF or CNPJ is only for who has `customer:document`. The others read `may_be_repeated`, as for the same WhatsApp or e-mail. The names of the missing files too: the others read `missing_files_count`.
- `changes` has only the block and the day: the value on the page is already the one of the broker. A document that did not arrive is not there.
- The missing file, without its name, and the erased documents are also in the history, without an author.

## The copy of a property that left

`usecases/departure::CopyPropertiesUseCase` makes one package of each property that left (`properties.departure_packages`), after the packages of the customers and with the same switch. What goes is decided in `properties/infra/database/ownership/copy.rs`, column by column with `departure_columns.rs`. Delivering it is the next section.

- **Whole or not at all, and once.** The files are copied to the folder of the departure and compared by SHA-256; then one transaction locks the people and the property, reads everything again and writes the package. When a file, a person or a photo changed meanwhile, nothing is written, the copies of that run are erased at once and the next run starts over. A photo also has to be the one that was sent, by the SHA-256 recorded then. The cleanup of the folder erases, after 12 hours, what a run that stopped in the middle left.
- **It waits** for a photo that is being prepared, for a rental in force, for a file that the storage does not have (logged with the id of the departure only) and for room: the files of a property never take the disk below what is kept free.
- **Only who left in the same departure goes.** Anyone else, and who was erased, is only counted. Whose request ended without an answer does not go either, except an owner when no other one goes: what happens to the property then is not decided. A file that they signed or that names them stays, without key and without name in the package. Their part of the history and the reason of the end of the rental stay too.
- **Who goes is in a table and never in the content,** so an erasure finds them without opening the package.
- **The agency is not told:** no event is recorded, and nothing of the property changes. An erasure of the agency after the package was checked empties only its own copy.

## The arrival of a property

`usecases/departure::ArrivePropertiesUseCase` delivers each package to the individual account of who left, after the customers and in the same routine. `properties/infra/database/ownership/arrival.rs` writes it, from the columns of `departure_columns.rs`.

- **After its people.** It waits until each one in the package arrived or was erased. A person is found through the package of the customer and any merge in the new account. Who was erased or removed there is not linked, and what is only theirs does not come. **When every owner was erased, the property never arrives** and its package is erased: it would bring an address that they asked to erase. An owner who was only removed there does not stop it.
- **Order of the locks:** the people in the agency, the package, their records in the new account (`FOR SHARE`), and then the property. What was read before the locks is read again.
- **One transaction for the property and its files, and one for each photo,** in the order of the album. A photo waits, with the ones after it, for room in the account or for one of the 40 places. The same photo, already sent there by the person, does not repeat.
- **What is new there:** every id, the code, the author (nobody, in what came before) and the keys of the files. An authorization given to the agency ends on the day the broker left; one given in the name of the broker goes on. A rental without one of its people arrives as after an erasure: counted, and without the reason, the index and the files. `arrivals.missing_files` has the kinds that did not come.
- **No event** of a new property, a price or a rental. The audit of the new account has one line, without where it came from, and the agency learns nothing.
- **The cleanup** of the files also visits an account that has no property yet: `open_account` gives it a counter of codes before the first file is copied.
- **What the person reads:** `GET /departures` and its page count the customers and the properties on the way, with `is_late` and the nearest day of the documents. `is_delivery_paused` is true while `DEPARTURE_PACKAGES_ENABLED` is off: nothing is copied nor arrives, so no page may say that it comes by itself or that it is tried again, even with `is_late`. The agency reads none of the counts: they exist only in the `My…` DTOs. Only `is_delivery_paused` is also in the summary shown before removing a broker. `GET /properties/{id}/arrival` says what to check, without the name of a file, of a person or of the agency; `POST …/arrival/reviewed` ends the notice, and the first time stays. The list of photos has `photos_waiting`, with the reason the person can act on first: too many photos, then the space of the account. With neither, `arriving`, or `paused` while the deliveries are off.
- **Late** needs an individual account with more than a day and something that has waited for more than a day.
- **What the agency reads:** one recorded after they left is in `waits_for_property_copy` of `GET /member-departures/erasures-to-confirm`, a list of its own, with nothing to confirm. In the other lists it is a field, `waits_for_property_copy`, only in a request to erase that it holds and only for who manages the customers. It turns false once the copy is made, and never because the property arrived. The list changes only when the routine runs, never when who left answers, and who a deal closed in the last 5 years keeps, or a rental of a property that is not on the way, is never in it: the copy may never be made. A property whose owners all left and were erased by who left is never copied, so it holds nobody else in it: the routine erases them (`is_waiting_for_a_copy`). While one owner did not leave yet, the copy still comes, and it holds everyone in it. Until the routine runs, the lists still say that they wait, also after a yes. Who has something to confirm is only in `data`. The field of the other two lists follows `waits_for_a_property`: before the yes, it says whether the data goes at once. It is reviewed again before `AGENCY_PROPERTIES_ENABLED` is accepted in production.
- **After a restore** that lost the arrival of a customer, their property waits.

### Who is erased while a property is on the way

`erase_from_packages` (`properties/infra/database/ownership/package_erasure.rs`) takes one person out of every package of that departure that did not arrive, in the transaction that erases the customer.

- **Who owned it alone** takes the whole package: the content, the photos and the files. With another owner only they leave: an authorization that only they gave goes, and so do the signed files of the rentals they are in. What stays is written as the copy writes a property that lost somebody.
- **Without an answer** (`expired`) the package of the only owner stays, and does not arrive: nobody said yes [to confirm]. `was_never_answered` tells this silence from an erasure: its answer is not later than `erased_at`. What a restore writes, for who was erased in the individual account, is earlier than the answer, and erases the property. Both restores keep a silence as a silence: the plain one brings the answer with the time of `erased_at`. With another owner who arrived, the property arrives without them.
- **A rental that ended less than 5 years ago keeps them** (`kept_by_rental`), counted from its end, also when it is only in the package. **One in force keeps them without a day** [to confirm by legal], also the only owner: `kept_until` is null and `waits_for_rental` is true, in the answer and in the list. The answer `done` is 200 with that day, or null when it was erased now, and the list of requests says it too. Until then they do not arrive, their property waits and neither is late (`waits_to_be_erased`). `settle_requests` erases them on the day.
- **Known limit:** who only received a transfer waits for the last rental of the package.
- **Erased in the new account:** the same rentals refuse it (409) while the property is on the way, with the same two fields in the preview. The arrival checks the term again before it erases a package. The photos that still wait go in the same transaction, which holds the property as the arrival of a photo does. `erases_waiting_files` says so in the preview. Of a property that did not arrive, the next run of the arrival takes them out, within an hour.
- The files leave the storage with the cleanup of the packages.

## Who waits without an individual account

`usecases/departure::WaitForAccountsUseCase` tells the person and, at the end, erases the documents of the package. The numbers are in `enterprise/entities/waiting_term.rs`. `DEPARTURE_WAIT_TERM_ENABLED` starts it, only with the term of the copy of the agency (criterion 74), and is refused outside development.

- **90 days for each customer,** in days of São Paulo, from the day they left the agency. On day 90 they arrive whole; the documents go on day 91. **Who is in a property that left, or waits to leave, with the broker** counts from the day the last copy of these properties was checked, when it is later (`OwnedProperties::last_copies`): without a copy nothing counts and no notice goes out. A property emptied before its copy holds nobody. The package of the property has no term.
- **The e-mail of the departure** goes out with it, on every departure, and has no switch (`TellWhoLeftUseCase`). It counts every customer who waits, also without documents. Who was held and leaves later makes it go out again, with the new count. This one and the notices of the term also say that the properties wait, while one that left did not arrive (`wait_for_who_left`), never how many nor which. One that was erased counts, so that the e-mail does not tell of it. Known limit: who left with properties and no customer gets neither. While the term is on (`DepartureSwitches::has_waiting_term`) it also says the last day, the first one among the customers who still have documents to lose and whose term is not over, in every agency the person left: "Para receber tudo, crie a sua conta individual até o fim do dia {data}. Depois, os documentos e arquivos dos clientes podem ser apagados, e não dá para desfazer." †. Who was not copied yet counts from the day they left. While it is off the text has no date.
- **Notices of the term** 30, 7 and 1 days before, one e-mail a day for each person, with the nearest date and how many customers have it. One with another date is told on another day. No name of a customer or of the agency.
- **At least 7 days from the warning,** also for who already waited when this is turned on: the date in the e-mail is then 7 days ahead, not the past one.
- **When the warning is refused,** the operation gets an e-mail (`ALERT_EMAIL`), the first time and on every day of the warning. The documents go at most on day 120, after 3 days of trying. A day counts only when that alert went out: it proves that the provider was working. Without it the limit moves one day.
- **It never runs for who owns an individual account,** also when the arrival keeps failing. That is read again with the package locked.
- **What goes:** the lines of `departure_package_fields` but name, WhatsApp and e-mail, all of `departure_package_files`, and the same lines of `departure_fields` and `departure_files`, so that a copy made again does not bring them. A file without a customer named passes to another customer of the same departure who still waits and has it in their list, the last one who left, and is erased with them. Known limit: with several customers of the same deal who have no document of their own, each passage adds about 8 days. `documents_erased_on` and `erased_blocks` are the record, without values. Nothing is written to the audit of the agency, which would tell who has no account. `arrivals.documents_erased_on` is what the page of a later arrival shows.

## The preview of a departure

`GET /departure-preview` and its two customer routes only read.

- What goes, waits or stays is decided in `enterprise/entities/departure.rs`, and `usecases/departure::Plan` puts a whole account together. The departure itself must use the same two, so that it does what was shown.
- `agency_copy_days`, in the summary and in the sheet of one customer, is how long the agency keeps its copy after a customer leaves. It comes from the same `CustomersContext::departures` that starts the routine, and is null while the routine is off: then no page may promise a term. It is the least, not the day: a closed deal, an open request to erase and a file not checked outside keep the copy for longer. A page says "depois de 30 dias", never "em 30 dias" nor a date. The summary also has `is_delivery_paused`, the same as in the page of who left.
- One `REPEATABLE READ` transaction reads everything. `version` is a hash of it, with the day and the days accepted.
- `documents_kept_until` is the last day of the term for the customers that go now, counted by `WaitingTerm`. Null while the term is off, when nobody goes now, for who has an individual account, and always in the preview of somebody else: a date there would tell the agency that the person has no account.
- `held_until` counts from the rule this person accepted, never from the one the agency has now. A held deal always has it (CHECK): without an acceptance on record, which no path of the API allows, the whole departure is refused (409) and nothing changes.
- The person is never told what they could not already see: a deal they do not open has no title, and what stays without them seeing it is left out.
- Without `customer:read_all`, a deal the person does not open is not counted nor listed among those that go: a count would already say that a colleague has a deal with their customer.
- **Known limit:** `version` also changes when a deal the person does not open changes, or when a colleague attaches a file to it or to the customer. It says neither which nor what, and confirming the departure needs it.
- The lists have limits (100 deals held, 100 to contest, 100 held customers with 20 other deals each, 20 closed deals per customer) and come with the total. The other deals of a held customer come once per customer, never once per held deal.
- **`properties`** has only what the person captures, in `goes`, `held` and `stays`, each with the first 100 and the total. `version` also changes with the data, files, authorizations, rentals and linked people of one of them, and not when the routine finishes a photo. The page warns about internal notes only with `leaves_private_notes`: they stay in the agency.
- The owner has no departure (403). Owner and admin see the summary of someone else, not the customers one by one.

## Starting a departure

`POST /member-departures/start`, in `app/src/departures.rs` and not in a module, because it crosses two (ADR 0003). Off without `DEPARTURES_ENABLED`; `departures_enabled` in `/me` tells the pages.

- **Order:** the role, then 10 attempts in an hour, the password, the code, the 10 removals in a day of an admin, and only then the transaction. The role is read again under the locks.
- **The properties the person captures** are read in a new query after the lock (`OwnedProperties::list_captured`), and `Plan` decides: of the broker, it goes; of the broker with someone held in it, it waits and is only read; of the agency, it stays without a captor, and owner and admin find it with `without_captor`. One of the broker already removed goes nowhere, and nobody restores it.
- **`auth::confirm_identity` spends nothing.** `auth::spend_identity`, at the end of the transaction, checks the password and the second step again and spends the code. `finish_identity` counts a wrong attempt only when the code no longer served. Any other write that cannot be undone may use the three.
- **A wait that ran out** (`55P03`) is 409 `refused`, with a message to try again, wherever `lock_timeout` limits the wait.
- **E-mails:** `auth::tell_of_departure` writes them in `auth.notices`, in the same transaction, for who left and for the owner and the admins but the one who confirmed. The row has the address of that moment and ids; the names are read when it is sent. Who left reads the name of the agency in the rule they accepted last, never a newer one. Who has no individual account also gets the one of `TellWhoLeftUseCase`, about the customers who wait.
- **Known limits:** the 5 seconds are for each lock, not for the whole departure: with many customers busy, the ones already locked wait longer. And who closes the page during the wait changes nothing, but the removal of the day and the attempt of the code stay counted. The other cards move during a departure; who moves one that is leaving waits for its end, without the limit of 5 seconds, because the move has no `lock_timeout`, and holds the stage they chose meanwhile. So does who spreads the cards of a stage that has one of them.

## The end of a hold

`infra/database/departure_hold.rs`. The routine only runs with `DEPARTURE_PACKAGES_ENABLED`.

- A hold ends when the deal is closed or lost, when owner or admin release it (`POST /deals/{id}/release`), or the day after `held_until` (`ExpireHoldsUseCase`). Moving the deal, or changing the proposal, ends nothing. After the last day the deal no longer closes, even if the routine has not run.
- Closed in time, the deal stays, also when it is reopened later. Lost, released or expired, it leaves if it followed the broker at the departure (`follows_the_broker`), and stays if it is of the agency.
- A customer leaves when no other deal of the same departure holds them, in the same transaction. `left_at` is the time of that moment.
- **Locks:** customers, then the stage, the deal and `departure_deals`, as in every write of a deal. That is what gives a closing and the end of the term at the same instant one result.
- **A property of the broker that waits** (`departure_properties`, with `left_at` empty) leaves in the same transaction as the hold that ends, when nobody that departure still holds is in it. Each end looks again, also when no customer leaves: the last one held may have been erased meanwhile, or the property emptied. It is asked for each departure apart, so that one never decides for another. The properties are locked after the deal and before the first of them is read, in one statement by id, with the one the deal sells: its owners are recorded for the 5 years, and then it may leave too.
- **Confirmation:** closing, losing or releasing a held deal that takes a customer or the deal itself out of the agency needs `confirms_customer_leaves`, `confirms_deal_leaves`, or both; without one that applies, 422 on that field and nothing changes. When it takes a property of the broker, it needs `confirms_property_leaves` in the same way, and the deal says so before in `hold.property_leaves`. Neither says which property: who ends the hold may not see it. They are apart because a colleague may end the other hold after the page was read, and then the customer leaves too. The deal says so before, in `hold.customer_leaves` (who is in the deal, in `leaving_contact_ids`; `leaves_outside_deal` when someone who is not in this deal leaves too, without saying who) and `hold.deal_leaves`. With two held deals of the same customer, losing one takes only that deal. Closing never takes the deal. When everything stays, nothing is asked. Known limit: `confirms_customer_leaves` does not say who. With two customers of the broker in one deal, the second may leave too if a colleague ended their other hold after the page was read.
- **Shown:** `held_until` in the board and in the list; `hold` in the deal and in the customer, with the last day and the name of who left. Everybody who opens the deal or the customer sees it.
- **Another deal** (409): a held customer enters no other deal, neither a new one nor one that exists. The exception is what the person sends by the form of the site: it never finds the customer of a broker, so it registers a new one, of the agency, with a deal of their own.
- **During the hold** (409): removing the customer, the deal or a file of the broker, emptying a block, merging, anonymizing without a request, and a request to change who brought them.
- **Known limits:** `hold.customer_leaves` false may tell that the customer has another held deal, which the reader does not see. And a departure recorded between `hold_customers` and the lock of the deal may make Postgres refuse one of the two: the person repeats it.
- What each deal became is in `status` (`left`, `closed`, `stayed`), and why in `ended_as`.

## The record of a departure

`usecases/departure/record.rs`. What is still between the agency and who left: `/departures` for the person, by the session and in any account or none, and `/member-departures` for owner and admin.

- For anyone else a departure does not exist (404), and a broker of the agency gets 403. Every query filters the account and the departure, because the foreign keys do not check the account.
- **What the person reads:** the name of the agency is the one in the rule they accepted last, not the current one. A deal they could not open on the day they left has no property. A customer is the first name and the last initial, and only one they brought: the agency may put someone else in a held deal. A hold is in progress, closed, returned or ended, never why nor by whom.
- **Properties:** both sides read only the code of each one of the broker and whether it already left. The page stays the same when the agency empties what it kept.
- **What the agency reads** of a deal that left: the property, the commission, and the contest of a deal ended before. The name of a customer who left follows `scope::names_who_left`.
- **Commission:** only of a deal in progress or held at the departure. Each one takes the place of the one before, and the person answers only the newest. Whoever records one says which one the page showed (`replaces_id`), and another since then gives 409. After one is accepted, no other is recorded. It moves no money.
- **Contest:** once per deal, of a hold still in progress or, with the commission asked, of a deal someone else ended in the 30 days before. It changes no term. The agency answers `kept` to a hold, or releases the deal by its own route, and `accepted` or `refused` to a commission.
- The reason is not kept when someone who is or was in the deal was already anonymized, and is erased with them later.
- **Erased on request or by the term.** `departure_contacts.original_erased_at` marks the customer whose copy in the agency goes by its term (criterion 74). The record reads as erased everywhere, but `erased_on_request` tells the two apart: only a request takes the texts and files that another customer of the same deal would carry, and the reason of a contest. A new reading of `anonymized_at` is classified in `departure_columns.rs`.
- **The term of the copy of the agency** (criterion 74, `usecases/departure/erase_originals.rs`). From the 31st day the customer reads as anonymized in the agency. `DEPARTURE_ORIGINALS_TERM_ENABLED` starts it, only with `DEPARTURE_PACKAGES_ENABLED`, and is refused outside development until the legal list exists. **What has no copy outside goes too:** the file of a colleague, the contract of a deal that did not close and what only the agency recorded. "Stays", in criteria 39 and 41, says that it does not go with the broker, not that it is kept. Three failures in a row, of the storage or of the database, end the properties or the customers of that hour, and the operation is told by e-mail once a day; only a storage that does not answer also stops what comes next. **The order is always the same: three that always fail, at the start of the queue, stop the term of everybody after them until somebody solves it** (`docs/ops/restore-after-changes.md`, "Do not leave it for later"). The days are in `enterprise/value_objects/original_term.rs` [to confirm with the lawyer].
  - It has no way back, so it needs a package checked at least 7 days before, whose files are read again from the folder and compared by SHA-256. A file missing there or that cannot be read, or an arrival with `missing_files`, keeps the copy and alerts the operation once a day. Whose file is missing is read again only the next day, or when the API starts. After 3 customers in a row whose files cannot be read, the run ends.
  - **A file of a property that left** has the same command under another name (`usecases/departure/lost_property_files.rs`, `app lost-property-files`) and its own table, `properties.departure_losses`, by the id of the original. The property waits whole, for the copy and for the arrival, and each of the two needs its own decision: the copy ends every one of before. While it waits for a file, or another error repeats, the operation gets one e-mail a day with the ids (`alert_of_properties`), and another only for a property that is new that day (`StuckProperties`). Known limits: a restart of the API may tell twice, when the list changed meanwhile; and when the list of what waits cannot be read at all, or the API always restarts within the hour, only the log tells of an error of the system. A photo that lost any of its files does not go.
  - **A file lost for good** is decided by the operation with a command (`usecases/departure/lost_files.rs`, `app lost-files`), with no route. It erases nothing: a line in `departure_losses` for each file, by `document_id`, which holds 24 whole hours later and can be undone while the agency has its copy. The routines read the file again: whole, it goes on as always, and the arrival ends the decision, so that it never covers another loss; missing or changed, the decision covers it, and a changed one never reaches the broker; unread, it waits. Of one decided as `lost`, the term and the sweep of the files with no customer named read the original again too: one that opens, or cannot be read, is kept and the operation is told, because it may be the last copy. One given `by_hand` is not read there. Who already arrived is decided by how many files were missing, and only the difference is recorded. Not in the audit, because the agency reads it and it would tell who waits or arrived. **Known limit:** a file with no customer named may stay in the agency after the copy of one of its customers is gone, and the decision of that customer about it cannot be undone any more. If its original comes back then, the file stays and the operation is told every day. Nobody is told of an `undo`, and `ended_at` does not say whether the decision was taken back or the file was found. After 3 files in a row that cannot be read, the sweep ends too.
  - It waits for a held customer, for a rental in force, for the 5 years of a closed deal or of a rental that ended, and for any request to erase the customer or one item that the agency or the customer made, also one that the 5 years keep and a yes with `waits_for_copy`: the request erases, and `original_erased_at` stays empty.
  - **It skips who is in a property** of the agency or of the broker, also a removed one: an owner, who gave an authorization, or who is in a rental, also one that ended more than 5 years ago. No file of theirs is read, and it is asked again with the customer locked. The log says only how many. The properties go first, so who was only in one that left goes in the same run.
  - **The original of a property that left goes by the same term,** before the customers (`ownership/original_term.rs`, in `properties`): from the 31st day after it left, with a package checked at least 7 days before that was not erased. Its files are read again there, and so is the original of each one that nobody had. A difference keeps the property and alerts the operation, as for a customer. These go: address, description, private notes, photos, files, authorizations, ended rentals with their months, also of less than 5 years [to confirm with the lawyer], and owners. So does a file that never had a copy, because it names somebody who did not go. These stay, with no name or address: the changes of status and of price, with their dates, and the prices of the row. The row stays with `original_erased_at`, because the deals point to it, and so does the package. It waits for a rental in force. **A request to erase does not hold it:** the request obeys the 5 years of an ended rental and this term does not, so who asked would stay for longer than who did not. The request then erases the customer, in the name of who recorded it.
  - **Kept, and only counted in the log,** until there is a rule: a property that the broker had removed before leaving, and one with no package, or whose package was erased, when it was not emptied, or while somebody is still in an ended rental of it. Who is in any of them stays.
  - **A deal of the agency that closes at the same time** does not stop the term, and neither does the term stop it: a property that left has no owner for a closing to record, and the deal keeps its link to the empty row. The one that comes second waits for the row of the property.
  - Nobody is told. What who left passed on without an answer becomes `expired`, never a yes. A request to erase stays open instead for who is in a property (below). The event names no one and does not say whether the customer arrived.
  - A deal loses its texts, and a file with no customer named goes, only after everyone who is or was in the deal was erased. The file also waits for every package that has it to arrive or end. No event says when it went, because the day would tell when the last one arrived; the log of the API has the ids.
  - The reason of a contest goes after the answer. **Known limit:** without an answer it stays with no term [to confirm with the lawyer: a limit of time].
  - An erasure that who left passed on does not hold the term, and counts as asked for with any answer, also a refusal or none: the texts of the deal and the files with no name that were not copied yet do not go any more, neither with that customer nor with another one of the same broker, and the term erases the reason of a contest at once. A correction does not count. **Known limit:** the texts and the files with no name that did not go are lost for good when the copy of the agency goes, also when the agency refused because the request was a mistake, like the wrong person. What was recorded cannot be undone, so the page says it before sending. **Known limit:** a package of another customer that was already copied arrives as it is; only a yes of the agency takes them out of it.
  - Erased in the individual account without passing it on: the agency is not told, and who arrives there later from the same deal comes without the follow-ups of that deal and the files with no name. The same when the other one was erased while they still waited.
- **Known limit:** after the term, a reason that vanishes from the page lets the agency deduce that what waited for the broker was erased. While the agency keeps its copy, the reason stays with it.
- **Locks:** the customers of the deal (only to contest), the departure, then `departure_deals`. The audit has ids and the step, without the amount or the reason.
- Known limit: the name of the customer is the current one, not the one of the day of the departure. A departure shows at most 500 deals.

## A request of a customer who left

`usecases/departure/request.rs`, criterion 72. The customer asks the agency, and who left answers.

- **The agency** (owner and admin, on the web) finds them by a whole CPF, CNPJ or WhatsApp, 30 times an hour. **A WhatsApp needs the name of who asks too**, because two people may use the same number and the wrong one would be erased: the same first name, and every word of the shorter name in the longer, without accents. When two records of the same broker match, also one that is held, removed or already asked to be erased, neither is found. Another name, two records and nobody are the same empty list. **Known limit:** once the copy of one of them is erased, their name and number are gone, so the other one, with a name that contains theirs, is found alone, and the answer has no name to tell. The same after the term of the copy of the agency (criterion 74): the father left more than 30 days ago, and the son, with the same number and a longer name, is the only one found. Two records with different brokers, like a father and a son, are both found, each with its broker. The page asks to check the full name and the broker with the person before erasing. A number that may be a CPF and a phone also asks for the name (422, `name`); a record found by its CPF needs no name. The search is audited with who was found, never the number nor the name. It reads the broker and the day, and never whether the customer arrived anywhere or waits, nor what the broker answered.
- **After the term of the copy of the agency,** until the 90th day after leaving, or after the copy of their last property as above, only the whole CPF or CNPJ finds them. The term leaves `departure_contacts.document_hash`, an HMAC with the key of the server, a label of its own and the `workspace_id`, for everybody, arrived or not: it never tells which. It is never in a log, the audit, an answer or an export. It goes on the 91st day, by the routine that always runs, and at once when they ask the agency to be erased. It is also kept for who had asked through the broker, whether the agency refused or did not answer: without it they could not ask the agency about what still waits. It goes the same way. By WhatsApp nobody is found: no hash of it is kept. A request is answered the same. **It also reaches the properties and authorizations of the agency, which the term leaves:** the person goes out of them, and one that nobody else owns or gave is emptied, with its files. While a property of theirs that was sold keeps them (5 years), also one sold after the term, the routine tries again, and only what never waits goes at once. The audit has the ids in `contact_anonymized`, in the name of who recorded the request or said yes, when a property or an authorization was emptied. **Known limit:** after the 90th day the agency no longer finds the person here. If they are still in a property or an authorization, whoever handles the request takes them out in the page of the property. The broker still reads the short name, from the package or from the record that arrived, and has the 10 days. When both sides already erased the customer, the request is recorded as answered and nobody is told. What may be of them stops going with another customer of the same deal, whatever the broker answers [to confirm with the lawyer: a hash kept until the 90th day].
- **Two kinds.** A correction says what to correct, without the new value, has no term and changes nothing by itself. An erasure needs the current password. Each correction is answered by itself, so an answer never ends one the broker did not read. The same words again, while open, are not kept twice, and the agency reads the same answer. One e-mail tells every correction of a customer, at most once a day. The alert to the operation goes to `ALERT_EMAIL`, only when a try failed in that run; without an address it is only in the log. Each person records up to 30 requests a day.
- **An erasure takes at once only the copy of the agency.** While a closed deal or a rental keeps it, or before the package was checked, the routine tries again. The answer and the search are the same in every case: who asked is not found again from that moment.
- **What waits for the broker** goes when they say so, with the password, or on the day after the last one without an answer. The last day is the 10th, or 3 days after the e-mail when that is later, and never after the 15th, which is also the last while no e-mail goes out [to confirm: LGPD, art. 18, § 6]. One function gives it to the page, the e-mail, the answer and the routine (`last_day`). From the 3rd day without an e-mail the operation is told, once a day. A contest, with a reason, keeps what waits, and the agency is not told.
- **Who already arrived** is in another account: the request shows there without a term, the broker may contest it, and only they erase, in the record itself. `done` about one item only records it, and needs `saw_arrival`: 409 `conflict` when the customer arrived after the page was read. Anonymizing the record there ends every request about that customer and erases its words.
- The other customers of the same deals lose the text and the files without a name that may be of who asked, when they are copied later. That counts from when either copy is erased: the one of the agency or the one that waits. A package already copied keeps its own until what waits is erased. **Known limit:** when another customer of the deal arrives after the preview of the anonymization was opened, the preview did not show that deal, and its text and files stay without the notice. Who erased may open the deal and check.
- **Locks:** the people of the deals, the package, the request; the same order of the copy and of the arrival.
- The event of the erased copy is in the name of who recorded the request, now or later. The answer of the person leaves no event in the agency, and neither does the id of a correction repeated while open: the agency reads the audit. **Known limit:** the time of the erased copy tells that it was not ready before.

### A request that was open when the broker left

`infra/database/departure_requests.rs`. Each `erasure_requests` open in the departure gets one line in `departure_requests` (`erasure_request_id`), which who left answers on the page. It may be about one block or one file.

- **The customer goes** (`erasure_requests.departed_at`): the old request erases only the copy of the agency, once the package was checked. It waits for nobody and does not fall, but still obeys the 5 years and the question about a closing. The agency no longer attaches or cancels (409 `refused`), and reads `is_only_agency_copy`. The line decides what waits for the broker, with the term above. One item answered before the copy is never copied.
- **Contested before leaving:** it does not count for what the broker takes (`contested_before`). The page and the e-mail ask again.
- **The customer is held:** the answer counts in the agency, which reads it. A contest follows the rules of a member, with `saw_document` (409 `conflict`); `done`, with the password, ends the term at the next run. Contested, attached, or past its term and kept by a closed deal or a rental before leaving: nothing to answer while the hold lasts (`waits_for_hold`), and the line is not on the page. It comes back when the hold ends, to be answered then.
- **The hold ends:** what was `done` is erased at once from what goes. The others keep what was left of the term, with at least 3 days after a new e-mail, and at most 15 days after the end of the hold; one contested before leaving starts again with 10. A contest made after leaving still counts.
- **A new request about a held customer** is opened with 10 days, on the page and by its e-mail. When the agency cancels it, or it falls, the line ends as `cancelled`.
- **A customer the broker had removed before leaving** stays in the agency and is answered like a held one, without a hold to end: `was_removed` instead of `is_held`.
- **The agency may still cancel** between a `done` and the next run, or during the 5 years. Then nothing is erased, the line becomes `cancelled`, and the customer goes when the hold ends.
- **A contest does not stop the written request.** When the agency erases who was still there, the page has `was_applied`: the customer, or the item, does not go any more.
- The search hides a customer only when the whole customer was asked to be erased; an item does not hide them.
- **Locks:** opening, answering and the end of a hold take the customer first.

### A request that who left records for a customer

`usecases/departure/broker_request.rs`, criterion 73. The customer asked the broker, who passes it on, and the agency decides.

- **The search** is on the page of the departure, 30 times an hour. It finds only who this person brought to that account, by a number they filled in: the current one, or the one kept for them when the agency replaced it. A number the agency wrote later finds nobody. The answer has the short name they knew, and is the same for who went, who is held and who they had removed. It leaves no event: the agency does not learn of it. **Known limit:** a document or WhatsApp the agency replaced before the departure is found only while the old value is kept (30 days). By WhatsApp, two customers with the same short name are refused (422, `number`), asking for the whole CPF or CNPJ. **Known limit:** when neither has a document, the page has no way for them. Who is held or was removed is erased by the agency in their own record; of who went, the agency finds the one whose name differs, and otherwise its copy stays until the term of the departure [to confirm with the lawyer: how to check who asks, and this wait].
- **The request** needs no password, because it erases nothing. The answer is 204, also when repeated or when the agency already loses its copy and can no longer give that up. While the agency may still cancel its own request about a held customer, this one is recorded too. After the copy is erased the search finds nobody and a request is 404. The page says, always with the same words, that the request is only for the agency: who arrives later has to be erased in the account of the person too [to confirm with the lawyer]. When the page already asks them about that whole customer, it is refused (409): they answer that one. One erasure is open per customer. Each correction with other words is another request, so none is lost. The audit names the person who left.
- **Owner and admin** are told, and again every 5 days (`customer_request`, without an author when repeated). From the 10th day it is `is_late` [to confirm: LGPD, art. 18]. Silence erases nothing.
- **`saw_held`** is required in a yes that erases: whether the page showed `held`. When the hold ended meanwhile the answer is 409 `conflict`, checked with the customer locked, and nothing is erased nor answered: the page had promised to erase everything, and only the copy of the agency would go.
- **Yes, who went:** only the copy of the agency, with the rules of the request above: the checked package and the 5 years. Until then `waits_for_copy`, and the routine tries again. The person gets no question and no term about what waits for them.
- **Yes, who is held:** everything. It becomes a request to erase the whole customer (`erasure_requests.agreed_at`), or uses the open one, without a term to contest; the 5 years and the question about a closing count. A contest loses its effect only with this yes, and one made later stays only on the page, which says before it that they recorded this request (`has_own_erasure_request`, the same whatever the agency answered). Nothing goes when the hold ends. The page of who left never tells the yes: what ends because of it is not on the page (`expired`, or `was_applied`). Known limit: an open question that leaves the page without an answer, and a customer who never arrives, let the person deduce it. Until it is applied another request may be recorded, and a no to that one does not undo this yes. The agency may still cancel, and then they may ask again.
- **Who they had removed:** the agency erases in the list of the removed ones, and the request ends with it. Only when a contested request is still open does the yes count like the one of a held customer.
- **No** needs a reason, which stays in the request and not in the audit. Who left reads only that the request was sent [to confirm with the lawyer: what the customer is told].
- **After the term of the copy,** a request to erase that nobody answered stays open while the person is in a property or an authorization, because only a yes takes them out. It is checked with the customer locked, also with `PROPERTIES_ENABLED` off. The reminders go on, and the agency reads `is_copy_erased` and the short name, kept encrypted until any answer or end. Yes is the one of who went: it empties the properties and authorizations, after the 5 years of a sale. No erases nothing, and its reason goes 90 days later [to confirm with the lawyer]. Taken out by hand, the routine ends it as `expired`. When the customer asks the agency by the document, it ends as `done` with that request, which also erases the reason of an earlier no. The 90th day changes only the search. Who left reads nothing new: no state, no day and no notice. A correction ends with the copy.
- **Who already left and is in a property of the broker is not erased while the agency has its only copy** (`waits_for_a_property`). Who stayed, or is still held, follows the rule of every customer. Emptying the owner would empty the property. The request ends for who left, and the routine tries again each time, until the property has a checked package. A `done` of who left about the whole customer lets it go on before that, and a property whose owners were all erased that way is never copied. It is safe only because a property of the broker has nobody but customers they brought: with one of the agency in it, the broker would keep the agency from erasing its own customer.
- **Known limit:** when the property has another owner, the person leaves it and no event says so, because no property was emptied. The request and the answer are in the audit.
- **From the individual account:** the preview of anonymizing who arrived has `arrived_from`, for the page to record this same request before anonymizing, only when the person ticks it. It is empty while the 5 years keep the customer there, and says nothing of how the agency is now.
- **Locks:** the same of the requests above, and then this request.

## A customer who left, in the deals that stay

- **WhatsApp:** nobody sees it. **Name:** only in a closed deal, to who sees every customer; elsewhere a neutral text, and the search does not find it. The same goes for their files, their leads and what they wrote in the form of the site. The rule is `scope::names_who_left`.
- Nobody changes their lead, and the deal is not marked as repeated when they are the main customer.
- **Known limit** [to confirm with the lawyer]: In a deal that stays, what the team wrote stays as it was: notes, calls, visits and proposals, the text of a follow-up, the description, the checklist, and a file with no customer named. It may mention a customer who left. Nobody can tell which text does, so nothing is hidden. The agency can edit or remove it.

## Before the copies of the agencies are erased by a term

**Known limit:** the full restore of a property that left is proven with the routines in `property_originals_restored.rs`, except for three cases, which were only read in the code: the term running before the files that the guide lists are put back; a photo still on the way at the restore, which is only checked in the database (`restore/packages_after.sql`); and a decision `lost` or `by-hand` taken before the restore and used by the term after it.

Before a version accepts `DEPARTURE_ORIGINALS_TERM_ENABLED` outside development: the list of what a closed deal requires, from the lawyer; Luan's yes to what nobody keeps; and the texts of the screens that say the term. Then, before turning it on, read how many customers would go at once, and what has no copy outside. It answers only numbers:

```
docker exec -i <postgres> psql -U imobflix -d imobflix -x <<'SQL'
WITH due AS (
    SELECT l.workspace_id, l.departure_id, l.contact_id, l.left_at, c.document, c.rg, c.birth_date, c.marital_status, c.profession,
           num_nonnulls(c.zip_code, c.street, c.district, c.city, c.state) > 0 AS has_address,
           ARRAY(SELECT p.deal_id FROM customers.deal_parties p WHERE p.workspace_id = l.workspace_id AND p.contact_id = l.contact_id) AS deal_ids
      FROM customers.departure_contacts l
      JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id
      JOIN customers.departure_packages k ON k.departure_id = l.departure_id AND k.contact_id = l.contact_id
     WHERE (l.left_at AT TIME ZONE 'America/Sao_Paulo')::date < (now() AT TIME ZONE 'America/Sao_Paulo')::date - 30
       AND k.checked_at <= now() - interval '7 days' AND l.original_erased_at IS NULL AND c.anonymized_at IS NULL
), going AS (
    SELECT * FROM due WHERE NOT EXISTS (
        SELECT 1 FROM customers.deals d WHERE d.id = ANY (due.deal_ids) AND d.closed_on + interval '5 years' > now())
), files AS (
    SELECT d.id, d.kind, g.contact_id FROM going g JOIN customers.contact_documents d ON d.workspace_id = g.workspace_id
       AND d.deleted_at IS NULL AND (d.contact_id = g.contact_id OR (d.contact_id IS NULL AND d.deal_id = ANY (g.deal_ids)))
     WHERE NOT EXISTS (SELECT 1 FROM customers.departure_files f WHERE f.departure_id = g.departure_id AND f.document_id = d.id)
), links AS (
    SELECT d.id, g.contact_id FROM going g JOIN customers.deals d ON d.id = ANY (g.deal_ids) AND d.contract_url IS NOT NULL
), only_here AS (
    SELECT contact_id FROM files UNION SELECT contact_id FROM links
    UNION SELECT g.contact_id FROM going g CROSS JOIN LATERAL (VALUES
        ('document', g.document IS NOT NULL), ('rg', g.rg IS NOT NULL), ('birth_date', g.birth_date IS NOT NULL),
        ('marital_status', g.marital_status IS NOT NULL), ('profession', g.profession IS NOT NULL), ('address', g.has_address)) v (block, has_value)
     WHERE v.has_value AND NOT EXISTS (SELECT 1 FROM customers.departure_fields f
         WHERE f.departure_id = g.departure_id AND f.contact_id = g.contact_id AND f.block = v.block)
), going_properties AS (
    SELECT d.workspace_id, d.departure_id, d.property_id, k.id AS package_id, k.content IS NOT NULL AS waits
      FROM properties.departure_properties d
      JOIN properties.properties p ON p.id = d.property_id AND p.transferred_at IS NOT NULL
      JOIN properties.departure_packages k ON k.property_id = d.property_id AND k.erased_at IS NULL
     WHERE (d.left_at AT TIME ZONE 'America/Sao_Paulo')::date < (now() AT TIME ZONE 'America/Sao_Paulo')::date - 30
       AND k.checked_at <= now() - interval '7 days' AND d.original_erased_at IS NULL
       AND NOT EXISTS (SELECT 1 FROM properties.rentals r WHERE r.property_id = d.property_id AND r.ended_on IS NULL)
), stayed AS (
    SELECT DISTINCT g.property_id, person.contact_id FROM going_properties g CROSS JOIN LATERAL (
        SELECT s.contact_id FROM properties.authorizations a JOIN properties.authorization_signers s ON s.authorization_id = a.id
         WHERE a.property_id = g.property_id
        UNION SELECT t.contact_id FROM properties.rentals r JOIN properties.rental_parties t ON t.rental_id = r.id
         WHERE r.property_id = g.property_id
        UNION SELECT m.contact_id FROM properties.rentals r JOIN properties.rental_month_records m ON m.rental_id = r.id
         WHERE r.property_id = g.property_id AND m.contact_id IS NOT NULL) AS person
     WHERE NOT EXISTS (SELECT 1 FROM customers.departure_contacts l
         LEFT JOIN customers.departure_packages k ON k.departure_id = l.departure_id AND k.contact_id = l.contact_id
         WHERE l.departure_id = g.departure_id AND l.contact_id = person.contact_id AND l.left_at IS NOT NULL
           AND (k.erased_at IS NULL OR NOT EXISTS (SELECT 1 FROM customers.departure_requests r
               WHERE r.departure_id = l.departure_id AND r.contact_id = l.contact_id AND r.kind = 'erasure'
                 AND r.block IS NULL AND r.document_id IS NULL AND r.answer IN ('done', 'expired'))))
), property_files AS (
    SELECT f.of_id AS id FROM going_properties g JOIN properties.departure_package_files f ON f.package_id = g.package_id
     WHERE f.storage_key IS NULL AND NOT EXISTS (SELECT 1 FROM properties.departure_losses l
         WHERE l.property_id = g.property_id AND l.file_id = f.of_id)
    UNION SELECT a.id FROM going_properties g JOIN properties.authorizations a ON a.property_id = g.property_id
     WHERE a.storage_key IS NOT NULL AND (a.anonymized_signers > 0
        OR EXISTS (SELECT 1 FROM stayed s JOIN properties.authorization_signers t ON t.contact_id = s.contact_id
            WHERE s.property_id = g.property_id AND t.authorization_id = a.id)
        OR (g.waits AND NOT EXISTS (SELECT 1 FROM properties.departure_package_files f
            WHERE f.package_id = g.package_id AND f.of_id = a.id)))
    UNION SELECT f.id FROM going_properties g JOIN properties.rentals r ON r.property_id = g.property_id
      JOIN properties.rental_files f ON f.rental_id = r.id
     WHERE r.anonymized_parties > 0
        OR EXISTS (SELECT 1 FROM stayed s JOIN properties.rental_parties t ON t.contact_id = s.contact_id
            WHERE s.property_id = g.property_id AND t.rental_id = r.id)
        OR EXISTS (SELECT 1 FROM stayed s JOIN properties.rental_month_records m ON m.contact_id = s.contact_id
            WHERE s.property_id = g.property_id AND m.rental_id = r.id)
)
SELECT (SELECT count(*) FROM going) AS customers_that_go, (SELECT min(left_at)::date FROM going) AS oldest_departure,
       (SELECT count(*) FROM due) - (SELECT count(*) FROM going) AS kept_by_a_closed_deal,
       (SELECT count(*) FROM only_here) AS customers_with_something_only_here,
       (SELECT count(DISTINCT id) FROM files) AS files_only_here,
       (SELECT count(DISTINCT id) FROM files WHERE kind = 'contract') + (SELECT count(DISTINCT id) FROM links) AS contracts_only_here,
       (SELECT count(*) FROM going_properties) AS properties_that_go, (SELECT count(*) FROM property_files) AS property_files_only_here;
SQL
```

**`property_files_only_here`:** the signed authorizations and the files of a rental that name somebody who did not go with the broker, or whose own package was erased after they asked for it. The package has at most their line, without the file, by design, so the check of the copies finds nothing wrong and **the term erases the only one there is.** Turning it on needs Luan's yes to that number too. A file that the operation decided to go on without is not counted, unless it also names one of these people. It may count too many: the last owner of a property goes with it also when their request ended without an answer, and what they signed is still counted.

The routine reads the closed deals again, also the ones a customer was taken out of, and waits for the open requests: it may erase fewer. Notes and comments that the agency wrote are erased and are not counted.
