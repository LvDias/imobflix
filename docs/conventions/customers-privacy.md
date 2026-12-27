# Merging, exporting and anonymizing

Built by C8 (`usecases/privacy`, `PostgresPrivacyRepository`, `infra/http/privacy`). Used by W7. Criteria 69 to 72 of `product/phase-2.md`.

## Routes

All need `customer:manage` (owner and admin) and the web channel. In an agency, a broker with `customer:document` also merges two customers they brought.

| Route | Body | Answer |
|---|---|---|
| `POST /contacts/{id}/merge-comparison` | the same as the merge; also needs `customer:document` | `different`: `document`, `rg` or none. What both have and is not equal, never a number nor its ending. In an agency, refused like the merge, first when one is in a held deal and then by origin, before comparing |
| `POST /contacts/{id}/merge` | `version`, `other_id`, `other_version` | `{ id, version }` of the one that stays (`{id}`) |
| `POST /contacts/{id}/exports` | none; also needs `customer:document` | everything kept about the person, as JSON; the browser saves the file |
| `GET /contacts/{id}/anonymize` | none | `deals_with_other_people` (`id`, `property_title`, `is_removed`, `has_left`), `properties` (`id`, `code`, `title`, `is_removed`, `has_left`, `has_other_owners`) and `arrived_from`, to show before confirming |
| `POST /contacts/{id}/anonymize` | `name`, typed to confirm | 204 |
| `GET /contacts/removed` | query `text` (name or WhatsApp), `page`, `per_page` | `id`, `name`, `whatsapp_last_digits`, `removed_at`, `takes_a_request` (another person brought the customer), `has_open_request` (one about the whole customer is open); the last removed first |
| `GET /contacts/{id}/restoration` | none | `follow_ups`, `late_follow_ups` and `same_whatsapp` (`id`, `name`, at most 20), to show before restoring a removed customer |
| `POST /contacts/{id}/restoration` | none | 204 |

- **Merge:** 409 `conflict` when one of them changed after the comparison; 422 on `document` when the CPF or CNPJ differ; 422 `opposite_sides`, with `error.deal`, when one buys and the other sells in the same deal.
- **Anonymize:** 422 on `name` when it is another name (case, accents and spaces do not matter); 409 `retention_period`, with `closed_on` and `allowed_on`, when the person is in a deal closed less than 5 years ago. The date is checked before the name. A reopened deal has no close date anymore, so its 5 years count from the day of its last closing in the history (`deal_closed`): the day it was registered, never earlier than the real one. Who left the deal after a closing (`party_removed`) is held by that closing too. So is who owned the property of the deal when it closed, even without being in the deal, after leaving the property and after the deal is reopened; then `as_owner` is true.
- After anonymizing, `GET /contacts/{id}` answers `Pessoa removida` with `anonymized_on`, and every other route of the contact answers 404. After a merge, the old link answers 404.
- **Removed from the list:** "Remover" only hides a customer. Export and both routes of anonymizing accept a removed one, with every rule above, and `POST /contacts/{id}/erasure-requests` too; the two of the restoration bring it back, and every other route answers 404. The list has only what is needed to find the person, without the anonymized and the merged ones: a merged record goes with the one that stayed. `files_of_removed_deals` in the export counts the files that are still stored but that no route opens.
- **Restore:** only for who sees the list, on the web. It clears the mark of the removal and raises the version; everything else is as it was, and what a request for one item erased stays erased. 404 when the customer is not removed, also when it was already restored, or was anonymized, merged, transferred in a departure or is out of sight. 409 `refused`, with the message to show, while a request to erase is open (also one waiting for the 5 years), when one for the whole customer is `fallen`, even with another one cancelled later, when another record has the CPF or CNPJ (the unique indexes decide, with the same reach as on registering) and when who brought the customer left the agency. 409 `conflict` when it changed meanwhile: trying again is enough. The lock on the contact puts it in line with anonymizing, merging and asking to erase. Who brought the customer gets the notice `contact_edited`, without fields.

## Every table of `customers` with data of the person

The export also brings what was removed and is still stored, with `is_removed: true` (the name of a removed file is already empty). "Nobody else" below means nobody else who was not anonymized; **a removed deal is erased whoever is in it.**

The test `every_column_was_looked_at_by_the_erasure_the_export_and_the_merge` fails when a table or column is created. Decide the three columns below, change the repository, this list and the list of the test.

**The properties the person owns** are in another module and follow in the same transaction (`docs/adr/0004-owned-properties-transaction.md`): a merge moves them, the export brings them with the registry number and without a word about another owner, and anonymizing empties the ones that nobody else owns. Its own tests look at the columns of `properties`. A customer who owns a property that was not removed cannot be removed (409 `refused`). Two limits:

- The description and the private notes of a property with two owners go in the export of each one, and may name the other. The screen says to review them before handing the file over [to confirm with the lawyer].
- With `PROPERTIES_ENABLED` off after being used, the owner of a property still cannot be removed, and nobody can open the property to take them out. They can be anonymized, unless a rental holds them.

**The rentals the person is in,** as landlord, tenant or guarantor, follow in the same transaction too (criterion 88 of `product/properties.md`):

- **Remove:** 409 `refused` while one is in force. Once ended, it does not hold the customer. The message only speaks of a rental to who has `customer:document`; anyone else reads that the customer cannot leave now.
- **Merge:** moves, except when the two are the landlord and the tenant of one in force: 409 `refused`, with the code of the property. In an agency, who sees only their own customers reads that the two cannot be merged, without a word about a property: the same answer as of a deal that they do not see. Once ended it moves, and the same person is left on both sides: its ending can only be undone after "Corrigir" fixes the people.
- **Limit:** with `PROPERTIES_ENABLED` off, that merge waits. Turn it on, fix the rental and merge.
- **Export:** each rental with the roles of the person, dates and amounts, what only the landlord agreed on only to a landlord, with their own percentage of the transfers, and never the other parties. The reason of the ending and the index are written by hand and may speak of another party: the export says only that they exist. Each contract and inspection of the rental comes with its kind and the day it was sent, never with its name, which may be the one of another party. Who only received a transfer, without being in the rental, does not get the list.
- **Anonymize:** 409 `refused` while one is in force, and until 5 years after its last ending [to confirm with the lawyer]. The only owner of a property with a rental in force is refused too, even without being in it, or nobody could end it. After the 5 years, the link, the reason, the index and both files go with the first person erased. The rental of the others stays. The preview lists the files, and a file that is not in the list sent back is 409.
- **A property emptied with its owner keeps the rentals of the others,** with their people, history and files. The address leaves the property: the signed contract is the proof of which one it was.
- **Limit:** with `PROPERTIES_ENABLED` off, who is in a rental in force cannot be anonymized. Turn it on, end the rental and anonymize.
- **Limit:** who left a rental by "Corrigir" is no longer held by it nor found from it, and may still be named in the reason or in the files. Look at them before anonymizing.
- The history goes with the rental. What proves it then is the audit, which has ids and dates.

| Table | Merge | Export | Anonymize |
|---|---|---|---|
| `contacts` | fills what is empty; the other one is removed with `merged_into_id` | whole, plus `merged_contacts` | name becomes `Pessoa removida`; everything else is emptied, also in the merged ones. Type, first contact, source and legal basis stay |
| `contact_data_facts` (`customers-ownership.md`) | moves, except of a value that the merge replaced | values still kept, in `kept_values` | deleted |
| `leads` | moves | whole | emptied except intent, source and date |
| `lead_submissions` | follows the lead | consents | `page_url` erased; date, form and text version stay as proof |
| `lead_forms`, `lead_form_consents` | no | text accepted | belong to the broker |
| `site_lead_notices` | no | no | only when the e-mail about new requests goes out: belongs to the broker |
| `activities` | moves | of the person, and of the deals with nobody else | `body` erased, same rule. The amount, the deadline and the state of a proposal stay |
| `follow_ups` | moves | of the person, with the `note` of a visit and without its property | `action` and `note` erased; open ones removed. `property_id`, `is_visit`, `result_id` (the line of the timeline that a completed one made), the day and the hour stay: ids and dates, and the row points only to `Pessoa removida` |
| `contact_documents` and the object in the bucket | moves | list, without the content | of the person, and of the deals with nobody else: name erased, row removed, object deleted after the commit. If that fails, the 6-hour cleanup deletes it |
| `contact_labels` | moves, without repeating | names | deleted |
| `deal_parties` | moves; the strongest role stays | role of the person | stays, pointing to `Pessoa removida` |
| `closing_owners` | moves, without repeating | the date of each closing, in `closings_as_owner` | stays: ids and date |
| `deals` | version goes up | property, stage, value, dates; loss reason and texts only with nobody else in it | with nobody else: `description`, `contract_url` and `external_reference` erased. Property, amounts and dates stay, and `property_id`, which only points to the registered property, and the hashes of the attempt (`customers-base.md`), which lead back to nobody |
| `deal_checklist_items` | no | only with nobody else in the deal | same rule: text erased and removed |
| `hold_facts` (`customers-ownership.md`) | no | no data of the person | ended, in the deals that are erased |
| `ownership_requests` (`customers-ownership.md`) | moves; refused while one is open | destination, state, reason and date, without who asked | the open one is cancelled; `reason` erased, also in the merged ones |
| `erasure_requests` (`customers-ownership.md`) | moves; refused while one is open | item, state, both reasons and date, without who asked or contested | `reason` and `contest_reason` erased; other open ones are cancelled; the written request of the person stays as proof in the applied one |
| `confirmed_erasures` (`customers-ownership.md`) | nothing: an open request refuses the merge | no | deleted |
| `erased_accounts` (`customers-base.md`) | nothing | no | no data of a person: ids of accounts erased whole |
| `erasure_closings` (`customers-ownership.md`) | nothing: the request stays with its customer | no | no data of the person |
| `erasure_request_emails` | nothing: only when an e-mail went out | no | no |
| `owner_notices` (`customers-ownership.md`) | moves | the replaced name, WhatsApp and e-mail, and when | `previous_value` erased, also in the merged ones. One about a property names no person and stays. Time erases too, while `OWNER_NOTICE_RETENTION_DAYS` has a number of days: `previous_value` that long after the change, and the whole notice that long after it was seen |
| `departures` | nothing | no | no data of the customer |
| `departure_contacts`, `departure_deals` | refused (409) while the customer is in a held deal | no | stay: ids, dates and state. `original_erased_at` says that the copy of the agency went by its term, and not because someone asked. `document_hash`, a keyed hash of the CPF or CNPJ, only exists from then to the 90th day, and goes at once when they ask the agency to be erased, not when who left passes it on |
| `departure_fields` | same | of a held customer, the value, in `kept_values`, when it is neither the current one nor already there; never the list, nor a word about a departure [to confirm: LGPD, art. 18, II] | deleted; a request about one item deletes only that line |
| `departure_files` | same | no | deleted, also the lines of other customers that point to an erased file, or to one without a customer named in a deal the person is or was in. By the term of the copy of the agency, the ones without a customer named stay until everyone has the file |
| `departure_follow_ups` | nothing | no | stay: ids |
| `departure_settlements`, `departure_commissions` | refused (409) while the customer is in a held deal | no | stay: the property, amounts and days, no data of the customer |
| `departure_contests` | same | no | the reason is erased in every deal the person is or was in, also under a merged record. By the term of the copy of the agency, only after the answer |
| `departure_requests` | nothing: who left is not merged | no | the short name, what to correct and the reason erased, also when who arrived is anonymized in the account of the broker, which ends the request; ids, days, the block or file asked for and the kind of answer stay |
| `broker_requests` | nothing: who left is not merged | no | the short name, what to correct and the reason of a refusal erased, and the open ones end as done, or as expired by the term of the copy of the agency, without anybody who answered. An open request to erase whose person is still in a property or an authorization does not end with the term: it stays with the short name, so that the agency can answer it, and any answer or end erases the name. The reason of a refusal given after the term goes 90 days later [to confirm with the lawyer], or at once when they ask the agency by the document; ids, days and the kind of answer stay. The name and what to correct go already with the answer |
| `departure_packages`, `departure_package_fields`, `departure_package_files`, `departure_package_deals` | nothing: who left is not merged | no [to confirm: LGPD, art. 18, II] | the content erased, with `erased_at`; the lines of the values, of the files and of the deals of this customer alone deleted. So are, in the package of anybody else, the files without a customer named of the deals the person is or was in. A request about one item or file deletes only its line. The objects in the bucket leave with the cleanup of the departures, up to 18 hours later. The arrival does the same with the package it delivers; the lines of `departure_fields` stay until the original goes, for a restore. The content of a deal goes with the last of its customers |
| `departure_referrals` | nothing: who left is not merged | no [to confirm: LGPD, art. 18, II] | the row deleted, whichever of the two is erased. By the term of the copy of the agency, or when only that copy is erased, only after both arrived: until then it is on the way. Erased in the account where they arrived, at once, also while the other is on the way. The arrival leaves it, for a restore, unless the agency already erased its copy of one of the two |
| `arrivals` | moves, unless the kept one also arrived; `repeated_document_of` follows the merge | no | `missing_files` emptied: a file name may say who the person is. The rest is ids, days and names of items, never which account they came from |
| `departure_losses` | nothing: who left is not merged | no | stays: ids, days and who of the operation decided, no data of the customer |
| `departure_wait_emails` | nothing | no | nothing: the person who waits and the day, never a customer |
| `property_searches` (`product/property-match.md`) | the kept customer stays with its own, unless the one of the other is more filled (nothing, then only comprar or alugar, then something that matches): it takes that one, with a `version` above both and `has_other_author` when who merges did not record it. The one that does not stay is deleted | whole, in `property_search`, without who recorded it | deleted, also of the merged ones |
| `referrals` (`product/referral-and-reviews.md`) | moves on both sides, going up in `version`; of two of the same customer, the older valid one stays; one between the two is deleted. `has_other_author` moves with it: it only says that somebody besides who recorded it wrote in it, a merge by somebody else counts too, and it never goes back to false | of who was referred, in `referral`: the date, the note and the reason of not valid, and never who referred. Of who referred, in `referrals_made`: dates and states, without a name. Only what the reader sees | of who was referred, deleted; of who referred, stays with `Pessoa removida`, without `note` and `invalid_reason`. The reasons typed to change or remove one (`body` of `referral_changed` and `referral_removed`) go with either side. Also in the merged ones |
| `properties.referrals`, and `referral_reason` with `referrer_ids` in `properties.history` | of who referred, moves, going up in `version`; one of a property that the person who stays owns is deleted | of the owner, in `property_referrals`: the date, the texts and never who referred, the texts only when the reader sees everybody they are about. Of who referred, in `property_referrals_made`: dates and states, without the property | of who referred: `referrer_id`, the note and the reasons emptied, and the row stays. Of the last owner: the row deleted, and the reasons with it |
| `stages`, `labels`, `deal_labels`, `deal_assignees` | no | stage name | no data of the person |
| `contract_templates` | no | no | nothing: texts of the account, linked to no customer. The screen asks for fields instead of data |

Rows already removed are treated too. Outside `customers`, the outbox and the audit only ever had masked values, and keep them.

**When who brought the customer has left,** a request to erase is opened only about a customer still held here, who that broker answers on the page of the departure (`customers-ownership.md`); any other is 409 `refused`. The ones already open run with 10 days. **A customer that broker had removed before leaving** stayed in the agency, so it is anonymized directly, with the name typed and the 5 years of a closed deal, unless a request is already open. `takes_a_request` is false for it.

**Who left with a broker** answers 404 to every route here, as a customer that does not exist. What ends a hold or copies the lists of a departure must skip `anonymized_at IS NOT NULL`.

## Rules

- **One transaction each.** Order of the locks: contacts by id, then deals by id. The checks (5 years, who else is in the deal) run after the locks.
- **A customer and the records merged into them are held together,** in one statement by id, before any other lock on a customer: `contacts::hold_with_merged`. Merging, anonymizing, the routine of the requests to erase and what goes with a broker (`hold_people`) use it. A new write that changes the merged records too calls it first. After waiting for a merge it lets them go and starts again, because there is one more record to hold.
- **Referrals after the customers, all at once:** what merges or erases holds every referral that the person made or received, by the id of who was referred, before the first change of any (`hold` in `referrals.rs`), and only then changes the history, by id. Two customers may have referred each other, and each would wait for the other. The history of who is erased and what mentions them go in one statement (`erase_history`): no index finds a mention, so each search reads the whole history of the account.
- **Every edit of a text about a person carries the version that the screen read,** or a form opened before the erasure writes the text back: contacts, leads, deals, checklist and activities do, and anonymizing moves them all. Follow-ups have no version and need none: the open ones are removed, and a completed one refuses edits.
- **A deal where everybody was anonymized takes no new comment, checklist item or file** (409 `refused`), or an upload or a form already open would leave data that nothing erases anymore. The check is `deals::refuse_erased`, always after locking the deal; `deals::hold` already calls it. With a new person in the deal, it takes them again. The object of a refused upload leaves the bucket with the cleanup.
- **A merge touches only the rows of the two merged people** in `deal_parties`. Rewriting the others would wait for their contacts, and two operations in the same deal could deadlock.
- **`contacts::hold_parties`** lets an anonymized person stay in a deal being edited, never enter one.
- **Chain:** merging repoints `merged_into_id` of the older ones to the one that stays, so it is always one step.
- **Never automatic:** nothing anonymizes by date or in a migration.
- Audit: a merge writes `updated` (`merged_contact_id`), `deleted` (`merged_into_id`) and one `updated` per deal; an export writes `revealed` when the data leaves the server, which means that it was asked for, not that a file was saved: the screen may still wait for "Baixar mesmo assim"; anonymizing writes `deleted` with `anonymized` and the ids; restoring writes `updated` with `restored`, without the name or a number.

## The fee of a rental in Financeiro

`finance.rental_fees` has only ids, a status and an amount of the broker, and the entry has the code of the property and the month. Nobody is named, so anonymizing a customer does not reach them, and they are in no export of a customer. With the whole account, they go with the rows of the finance (`erase-account.sql`).

## The partner of a commission

The other broker of a sale (`finance-commissions.md`) is a person too, and is no customer: nothing above reaches them.

- **What is kept:** the name, the number and the state of the CRECI, and what is theirs, only in `partner_*` of `finance.commissions`. Not the CPF, a phone, an e-mail or a bank account: do not ask for them.
- **Who sees it:** only who opens the book of the commission. It is in no log, notice, search or export, and the chat has no tool that reads it.
- **What is copied:** nothing. The entry of the share has the name of the property, and the audit says only that the data of the partner changed.
- **How it is erased:** "Tirar parceiro", in the commission, erases the name and the CRECI at once, also when the deal was reopened, and removes the entry of the share from the book. After passing on, undo that first. With the whole account, it goes with the rows of the finance (`erase-account.sql`).
- **To keep the expense without the person,** whoever has it already passed on takes the partner out and types the same expense in Lançamentos, without the name.
- **After a restore,** a partner taken out after the backup is back: `restore-after-changes.md` lists the commission, to take them out again.
- **There is no term** that erases it by itself [to confirm with the lawyer: for how long the record of a shared commission may, or must, be kept].

## Known limits

- **An owner or admin can cancel the open request and then anonymize directly.** The customer was removed by the broker and does not go with them; both actions are audited.
- With another person in a live deal, its description, comments, checklist, contract link and the files sent only to the deal stay, and may still mention or belong to who was anonymized. If that other person leaves the deal later, they stay too. **For W7:** before confirming, show the deals of `GET /contacts/{id}/anonymize`, so they are reviewed by hand; for the removed ones, say that they will be erased.
- In a deal where everybody was anonymized, a new description, contract link or reference typed afterwards is accepted, and nothing erases it anymore. An old form gets 409.
- The preview lists the other records with the same CPF or CNPJ (`same_person`), also the removed ones: anonymizing one never erases another, and afterwards nothing ties them (criterion 73). **Limits:** it only finds who has the same number recorded, at most 20, and never who left with a broker. The screen cannot say that there is no other record.
- The preview and the export only know the deals the person is still in. Who left a deal may still be mentioned in its texts and files. **For W7:** the notice says so in one sentence.
- In a removed deal, the erasure may delete text that speaks of the other person.
- A name typed in the search of Clientes is in the address (`?busca=`), so it stays in the history of the browser after the person is anonymized or merged.
- The same person may have two records, one removed and one registered again. Anonymizing one does not touch the other: the confirmation tells to look in both lists.
- The list of removed customers does not find a name or WhatsApp that was only in a record discarded by a merge. Look for the one that stayed.
- Backups keep the data until they expire.
