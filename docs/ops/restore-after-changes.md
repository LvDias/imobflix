# Go back after people already used the new version

For Luan, with help. Use it when a deploy has to be undone and people changed things since the backup. A plain restore (`backup.md`) would bring back old e-mails and passwords, cancelled invitations, people who left, erased customers and messages already sent.

**The version to go back to is `343ee25b` or a newer one, never an older one:** it would connect the former volumes again (`deploy.md`, section 7). If the commit that was on the air before the deploy is older, do not follow this page: ask for help.

`<postgres>`, `<api>` and `<caddy>` are the container names in `docker ps`.

> **Between steps 5 and 6, never press Deploy.** The site would open with the old passwords and invitations.

## 1. Close the site

```
docker stop <caddy> <api>
```

**If the backup service is on, stop it now too:** item 2 of "With a copy of the backup service", in `backup.md`. It would hold step 5, or copy half a database.

Keep it closed until step 7. The API applies the requests to erase a person every hour: started before step 6, it would erase a customer whose request was contested or cancelled after the backup. A check made with the site open is only true for the moment it ran.

## 2. Is a restore needed?

Prefer a fix in a new version, because a restore loses customers, deals and entries written since the backup. Continue only if Luan decides so.

## 3. Can the current database be read?

Yes: continue. No: go to "When the current database cannot be read".

## 4. Copy the current database

Work from one empty folder on the server, made with `mkdir -m 700` because every file in it has personal data, until the end of step 6, and write down its path: steps 5 and 7 ask for it. Copy into it `docs/ops/restore-keep.sql` **of the new version**, the one being left: the previous version may not have the file.

Do not use the command of `backup.md`: it writes `imobflix.dump`, which may be the very backup you are about to restore. Write today's date in the name:

```
umask 077
docker exec <postgres> pg_dump -U imobflix -Fc imobflix > current-<date>.dump
```

It holds personal data: encrypt it, keep it off the repository and write down the day it will be deleted, **at most 30 days ahead** [confirm with legal]. The same day applies to every database this guide puts aside: `imobflix_before`, `imobflix_failed_…` and `imobflix_broken`.

## 5. Restore next to the current one

Only the database. **Do not restore the files**: that would bring back the files of erased customers. Only the ones that step 6 lists go back, one by one, so keep the `rustfs.tar`, or the `files.tar`, that came with the same copy.

The backup must come from a version that already has `auth.person_events` and `auth.rule_acceptances`. With an older one, step 6 fails and applies nothing.

Get the copy made before the deploy, by its ID in `./backup.sh snapshots`, and leave it in the folder of step 4 as `old.dump`. `latest` is only right if no backup ran since:

```
cd /opt/imobflix-backup
./backup.sh restore <id> --target /work/restored
cp restored/imobflix.dump <folder of step 4>/old.dump
```

With a copy of the backup service, get it with item 3 of "With a copy of the backup service", in `backup.md`, and then, in the folder of step 4:

```
cp /opt/imobflix-backup/restored/imobflix.dump old.dump
```

Go back to the folder of step 4 and check, in `Archive created at`, that it is the day you want and not today's copy:

```
docker exec -i <postgres> pg_restore -l < old.dump | head -5
```

Then, one at a time. If the first one says that `imobflix_before` already exists, it is from an earlier time this guide was followed: do not go on, and ask for help, because it may be the only copy of what that one left out. If it fails for another reason, nothing changed: some connection is still open. See whose it is, close that program and repeat; do not go on.

```
docker exec <postgres> psql -U imobflix -d postgres -c "SELECT pid, usename, application_name, client_addr, state FROM pg_stat_activity WHERE datname = 'imobflix'"
```

```
docker exec <postgres> psql -U imobflix -d postgres -c 'ALTER DATABASE imobflix RENAME TO imobflix_before'
docker exec -i <postgres> pg_restore -U imobflix -d postgres --create --exit-on-error < old.dump
```

## 6. Keep what cannot go back

```
grep -qx 'COMMIT;' restore-keep.sql && { cat restore-keep.sql; printf '%s\n' '\echo APPLIED'; } | docker exec -i <postgres> psql -q -v ON_ERROR_STOP=1 -U imobflix -d imobflix
```

It runs in one transaction. **It worked only if it ends with the two lists below, `APPLIED` and no `ERROR`.** Nothing at all means that the file was cut while being copied: copy it again. Then close the old database to the API:

```
docker exec <postgres> psql -U imobflix -d postgres -c 'REVOKE CONNECT ON DATABASE imobflix_before FROM PUBLIC, imobflix_app'
```

**Then compare with the list of closed accounts,** kept outside the database: "After a restore", in `erase-account.md`. The accounts that Imobflix suspended need nothing here, unless the current database was lost: the script keeps each one as it is in that one. If it was lost, follow "After a restore", in `suspend-account.md`. The same goes for the accounts blocked in the catalogue and the offers held, each with its own list (`catalogue-block.md` and `catalogue-hold.md`): the script keeps them, and repeating both lists before the site opens is only a second check. It is needed when the current database was lost. A version from before the catalogue has no place for them. The script keeps closed the ones the current database knew, so normally there is no `close` to repeat. **An `erase` is always repeated:** the backup brings the data of that account back.

**If the restore of step 5 or step 6 fails, or the connection is cut before `APPLIED`**, nothing was lost: put the current database back, with the site still closed, and ask for help. If the connection was cut, the script may still be writing: wait until the query of step 5 shows no connection to `imobflix`. If one stays `idle in transaction` for 5 minutes, nothing else is coming. End it with this command, with the `pid` the query shows, which undoes what it had not committed:

```
docker exec <postgres> psql -U imobflix -d postgres -c 'SELECT pg_terminate_backend(<pid>)'
```

Then list the databases:

```
docker exec <postgres> psql -U imobflix -d postgres -l
```

**Only if `imobflix_before` is on the list.** If it is not, `imobflix` still is the current database: run nothing. Nothing here deletes a database.

Write the day and time in the first name, as in `imobflix_failed_2412_1530`, so that a second attempt does not find the name taken:

```
docker exec <postgres> psql -U imobflix -d postgres -v ON_ERROR_STOP=1 -c 'ALTER DATABASE imobflix RENAME TO imobflix_failed_<day>_<time>' -c 'REVOKE CONNECT ON DATABASE imobflix_failed_<day>_<time> FROM PUBLIC, imobflix_app'
```

Go on only if it worked, or if it said that `imobflix` **does not exist**, because the restore did not even create it. With any other error, stop: the half-restored database still has the name of the site. Close the connection it names, or choose another name, and repeat.

```
docker exec <postgres> psql -U imobflix -d postgres -v ON_ERROR_STOP=1 -c 'ALTER DATABASE imobflix_before RENAME TO imobflix' -c 'GRANT CONNECT ON DATABASE imobflix TO imobflix_app'
```

**If `NOLOGIN` of "An account is suspended", below, was already run,** the site only opens after its `LOGIN`: suspend the accounts again in this database, and then run item 5.

Then list the databases again: `imobflix` must be there and `imobflix_before` must not. The failed one waits for step 7.

What the script copies from the current database:

| What | Result |
|---|---|
| E-mail, phone, password, two-step verification, consent, bank data | as they are now |
| Links and codes in progress, sessions, devices with the reminders | cancelled; everyone signs in again, and turns the reminders on again |
| Roles, who left, invitations, deadline and rules accepted | as they are now. An invitation sent after the backup is lost: its link stops working, and it has to be sent again. A version from before `20261229140000` cannot send the ones only to create an account |
| Accounts closed at the request of the owner | as they are now, with the same day to be erased. The data of one already erased comes back with the backup, until `erase` runs again. A version from before `auth.account_closures` keeps them closed and has no place for the rest: it is only in the list kept outside the database |
| Files with the customers and deals of an account, asked by its owner | as they are now, with the file that is in the storage and the same 24 hours. A version from before `auth.account_exports` has no place for them: a file left in the storage is erased by the cleanup of a newer version, 2 days after it was asked |
| Versions of the terms: accepted, notices seen, e-mails | as they are now, and no e-mail already sent goes out again. A version from before `auth.terms_acceptances` has no place for them: the proof is only in the copy of step 4 |
| The morning e-mail: who turned it on or off, and the one of today | as it is now, and one already sent does not go out again. A version from before `auth.morning_emails` has no place for it: whoever turned it on does it again after updating, and what the record of the person says of it is lost |
| Copies of the own data in the record of the person, and the previous e-mails that hear about them | as they are now. A version from before `auth.previous_emails` has no place for them, and they are lost |
| Finance access | what was taken away stays away; what was given after the backup does not come |
| Forms: key, on or off, and every consent text | as they are now. A version from before `notice` in `customers.lead_form_consents` has no place for the notice and the policy shown with each text, and they are lost |
| Document of a customer, who brought and who attends each one, who attends each deal | as they are now |
| What holds each deal at a departure | as it is now. A version from before `customers.hold_facts` has no place for it, and it is lost |
| Who owned the property of a deal when it closed | as it is now, so their data is still kept for 5 years. When a merge that is undone took in the owner, both customers are kept, and are on the list. A deal created after the backup is lost, and this with it. A version from before `customers.closing_owners` has no place for it: it is only in the copy of step 4, and nothing there stops the owner from being anonymized |
| Who referred each customer | as it is now: one changed, removed or erased since does not come back as it was, also the ones of an account already erased. One whose customer, or who referred them, was registered after the backup is lost with that record. A version from before `customers.referrals` has no place for them, and they are lost. One from before `has_other_author` loses that mark, and the migration that creates it, in the next version, marks every one with a `version` above 1 |
| Who referred each property | as it is now, as who referred each customer, and a reason in the history of a property that was erased since does not come back. One whose property, or who referred it, was registered after the backup is lost with that record. So is one whose merge with an owner of the property is undone. A version from before `properties.referrals` has no place for them: they are lost, with the lines of the history that say that one changed or was removed. The property that comes back because its broker still waits for it comes without its referral |
| What each customer looks for | as it is now: one changed, emptied or erased since does not come back as it was. Back to a copy from before a merge, both customers are there again: the kept one may hold what the other was looking for, and the other then has nothing. One of a customer registered after the backup is lost with that record, and so is the one of a customer whose copy the agency had already erased by the term. A version from before `customers.property_searches` has no place for them, and they are lost |
| The referrals on the way with a broker who left | as they are now. When the term of the agency already erased its copy of one of the two, and both had arrived, or one of them was erased in the account of the broker, the list is gone too: if both arrive again after going back, they arrive without the referral, and the broker records it again. A version from before `customers.departure_referrals` has no place for them, and they are lost |
| Requests to change who brought a customer | as they are now, answered or open. A version from before `customers.ownership_requests` has no place for them, and they are lost |
| Requests to erase data of a person | as they are now, with their terms and answers. A version from before `customers.erasure_requests` has no place for them, and they are lost. One that has the table without `departed_at` or `agreed_at` has no place for what they say: if any request has one of them, step 6 ends with `ERROR` and applies nothing |
| Notices to who brought a customer, and the e-mails about them | as they are now, and no e-mail of a day already sent goes out again. A version from before `customers.owner_notices` has no place for them, and they are lost. One from before `customers.broker_requests` loses only the notices of what a person who left passed on, and one from before `property_id` in that table only the ones about a property. The notice of a property registered after the backup is lost with it |
| Accounts that Imobflix suspended | as they are now. A version from before `auth.workspaces.suspended_at` has no place for them: if one is suspended, step 6 ends with `ERROR`, `an account is suspended`, and applies nothing. See "An account is suspended", below |
| The checks of the CRECI, who is in our team, and who of it looked at each case and card | as they are now. The checks of somebody who signed up after the backup are lost with the sign-up. A version from before `auth.creci_checks` has no place for them: if somebody is barred, step 6 ends with `ERROR`, `a CRECI is barred`, and applies nothing. When it is the current database that has no place for them, and the backup has checks, it ends with `the backup has CRECI checks`. See "A CRECI is barred", below, for both |
| Who left an agency, what goes with them, and the customers and deals that left | as they are now. A version from before `customers.departures` has no place for them: if someone already left, step 6 ends with `ERROR` and applies nothing. The same for one that has `customers.departure_contacts` without `original_erased_at` or `document_hash`, if any customer who left has one of them |
| Customers who arrived in the individual account of a broker after the backup | they arrive again when the routine runs, with what the broker had recorded in the agency and without what was edited after the arrival. Who was erased or removed there does not come back, and who was erased is no longer among the ones who arrived, on the page of who left. When the agency had already erased its copy, 30 days after the departure, they come back from the package of the backup, or from the original there; with neither, or when they or somebody of the same deal asked to be erased, they go to the list below. **Three limits:** a deal emptied because its only customer was erased comes back whole with the next of its customers, without the erased one but with comments that may name them: read it and erase what does; what the broker emptied or erased only in part after the arrival, such as an RG or a file, comes back and must be erased again, and what they had marked as told and checked is asked again; and one whose copy the agency erased because the customer asked does not come back |
| What a person who left recorded that a customer asked for | as it is now, open or answered. A version from before `customers.broker_requests` has no place for it: if any of them is a request to erase, answered or not, step 6 ends with `ERROR` and applies nothing. Only a correction is lost: read it in the copy of step 4 |
| The files of who left that the operation goes on without, also the ones of a property | as they are now. A version from before `customers.departure_losses`, or `properties.departure_losses`, has no place for them: decide them again |
| What a customer who left asked for: correction or erasure | as it is now, open or answered. An open request to erase who arrives again has 10 new days, and the broker is told again. A version from before `customers.departure_requests` has no place for it: if any of them is a request to erase, answered or not, step 6 ends with `ERROR` and applies nothing. Only a correction is lost: read it in the copy of step 4 and record it again |
| Customers, deals, comments, follow-ups, checklist items and files that were removed or erased | stay removed |
| Customer or deal data that was emptied | stays empty |
| The state, the amount and the deadline of each proposal | as in the backup: an answer recorded or undone after it, or a correction, is lost, and so is a proposal registered after it. One removed since stays removed |
| Chat with Claude: on or off in each account, personal books, acceptances, conversations and spend | only as they are now: nothing of it comes from the backup, so an erased conversation stays erased. A conversation of a membership that was lost does not come. A version from before `assistant` has no place for them: they are only in the copy of step 4 |
| Templates of contracts of the account | only as they are now, so a removed one stays removed. A version from before `customers.contract_templates` has no place for them: they are only in the copy of step 4 |
| Dashboards that each person arranged | only as they are now, so an erased one stays erased. One of a membership that was lost does not come. A version from before `dashboards` has no place for them: they are only in the copy of step 4 |
| Properties | the removed ones stay removed, the ones emptied with an anonymized owner stay empty and closed to changes, address and notes that were emptied stay empty, a code already used is never given again, and the owners of each property are as they are now. What a merge made after the backup had moved goes back to who owned it in the backup, because the merge is undone. When the backup does not say who, and the customer that was kept is lost, it goes to every customer merged into it, and so does an authorization: somebody may then be shown as an owner, or as who gave an authorization, without having been, and the list below says where. One that was only edited goes back to the data, price and status of the backup, as a deal does. A version from before `properties` has no place for them: they are only in the copy of step 4, and the codes start over. One that has it without `properties.documents` and `properties.authorizations` has no place for the documents and the authorizations: they are only in the copy of step 4. A version from before the source "Captação" has no place for it: step 6 ends with `ERROR` and applies nothing if a removed customer has it. The same for a removed property whose history has a change of owner or of registry number. In an agency, whose a property is and who looks after it are as they are now; a version that has `properties.properties` without `belongs_to` has no place for that: if an agency has any property, step 6 ends with `ERROR` and applies nothing. What left an agency with its broker, or waits to, stays so; a version without `leaving_since` has no place for that: if any property did, step 6 ends with `ERROR` and applies nothing |
| The copy of a property that left with its broker, and what arrived | as they are now. One that arrived after the backup is not in the individual account any more, and arrives again: from the agency while it has the property, or else from what the backup has. **It arrives as it left:** what the broker changed, removed or erased only in part after the arrival, such as a file, a photo or an owner, and what they added there, has to be done again, and what they had marked as checked is asked again. Not one that the broker removed, or whose data was erased there: the photos of it that had not arrived yet are erased. Nor one whose owners were all erased, in the agency or there. One that still waits, and whose original the agency already erased by the term, 30 days after it left, goes on waiting, and the original stays erased. **When the original comes back from the backup,** because the backup is from before the copy, it is copied again, and the term only erases it again with that new copy, at least 7 days later. **Limit:** in a backup from before the departure the property was not of who left, so one that had arrived is not taken from there: it goes to the list below, and its record is only in the copy of step 4. A version from before `properties.departure_packages` or `properties.arrivals` has no place for them: if there is any, step 6 ends with `ERROR` and applies nothing |
| Rentals | every one of a property that exists is as it is now, with its people, adjustments, history and files: the reason and the people that were erased do not come back. A property with a rental in force is Alugado, unless it is Vendido, and is for sale and rent when the backup had it only for sale. When a merge is undone, each role goes back to who had it in the backup; when the backup does not say, to all the merged customers, and all of them are held by the rental. The rental of a property registered after the backup is lost. A version from before `properties.rentals` has no place for them: they are only in the copy of step 4, and the list below has their ids. One from before `properties` does not even list them: **anonymize no customer** before reading them there |
| Months of the rentals: receipts, returns, deductions, transfers, fees and changed amounts | as they are now, with their rental. Who was erased does not come back to a transfer. When a merge is undone, a transfer goes back to who had it in the backup; one made after the backup, to the only landlord of the rental among the merged customers, and when there is not exactly one it goes to the list below. A version that has `properties.rentals` without `properties.rental_months`, or none of them, has no place for the months: if any payment was recorded, step 6 ends with `ERROR` and applies nothing. With a control turned on and no month recorded, it goes on, and the control is lost without a warning: turn it on again. A version that has the months without `properties.rental_earlier_amounts` shows the amount of the contract also in the months from before a change, when nothing was recorded in them (`deploy.md`, section 7) |
| The percentage of each landlord in the transfers | as it is now, with the rental. When a merge is undone, the landlord comes back without a percentage, and the rental proposes nothing by landlord until all of them are typed again. A version from before `20270101120000` has no place for them: they are only in the copy of step 4, and the transfers are typed by hand. The history of the rental goes on saying who corrected it and when, without the name of this field: a correction only of the percentages shows an empty "Corrigido:" |
| The review of the fees of the rentals, in Financeiro | as in the backup, with its entries. Every one that existed before the restore is looked at again, against the months of now, when the API starts: a fee confirmed or discarded after the backup waits for a review again, and one confirmed with an amount that is not the one of now becomes a "Pendência". Nothing enters a book by itself. Tell each account that uses "Taxas de aluguel" to review them again. A version from before `finance.rental_fees` loses them |
| Photos of properties, images of developments and floor plans | as they are now, with their order and captions, while what has them exists. An erased one stays erased |
| The logo on the photos | as it is now: a removed one stays removed. A version from before `properties.photo_logos` has no place for it, and makes the photos that had it again without it, one at a time: they say "Preparando…" until then |
| Catalogue between brokers | the properties offered and who sees each one, who takes part, the requests for an address, what was opened and the blocked accounts as they are now: an offer taken out stays out, and one that we held stays held. A version from before `catalogue.address_requests` has no place for them, and they are lost: when a version that has the catalogue is on the air again, follow "When the copy is from before the catalogue", in `backup.md`. Every address that was released ends, and every open request is cancelled: who needs an address asks again |
| Sites of brokers | on or off, look, templates and addresses as they are now: one turned off stays off, and no address of a site can be chosen by another account. A version from before `sites.addresses` would free them, and the script stops, with nothing changed |
| The e-mails about requests of a site | as they are now: no request already told is told again. One from after the backup that was still to be told may be told, although the request itself is lost. A version from before `customers.site_lead_notices` has no place for them |
| Properties on the site of their broker | the ones on it now, with the photos chosen now: one taken off stays off. Price, areas and place are the ones of the property after the restore, and one with another city or district leaves the site until the broker checks it again |
| Texts of the ad by channel | the ones of the backup, as the other texts of a property: one corrected since comes back as it was. A removed one stays removed, and one of a property whose data was erased since does not come back. A version from before `properties.ad_texts` has no place for them: they are only in the copy of step 4 |
| Developments, developers, floor plans and price lists | all of them as they are now, also the ones registered after the backup: no old price is in force again, and what was removed stays removed. A deal goes back to the backup, with the development and the floor plan it had there. A version from before `properties.developments` has no place for them: they are only in the copy of step 4, the list below has their ids, and less than an hour after the Deploy the API erases their images for good |
| Files of a development | as they are now, while the development exists. An erased one stays erased. A version from before `properties.development_files` has no place for them: they are only in the copy of step 4, no list below has them, and that version leaves them in the storage. The next version that has the table erases them there |
| Units of a development and their reservations | all of them as they are now, also the ones registered after the backup, and a customer anonymized after it is in none of them. A deal goes back to the unit it had in the backup, unless it lost it since. A reservation of a deal registered after the backup stays, without the deal, and the broker answers it. A version from before `properties.units` has no place for them: they are only in the copy of step 4, and the list below has their ids |
| Audit, the person's record, queued events and e-mails | kept; nothing already sent goes out again |

It ends with a list of what needs a person:

| `lost` | What to do |
|---|---|
| person signed up, account or form created after the backup | tell them to do it again; the site of a lost form stops sending leads |
| membership to invite again | invite again. If this person looked after properties of the agency, the owner or an administrator chooses again who does |
| rule accepted by a membership that was lost | nothing: the new invitation asks for it. The proof is in the copy of step 4 |
| customer, deal or file of a broker who left, created after the backup | it is only in the copy of step 4: the broker does not get it until someone enters it again |
| `customer who arrived in an individual account and has nowhere to come from` | the broker lost this customer: the record of their account is only in the copy of step 4. Check there whether somebody of the same deal asked to be erased, and give the broker the rest to enter again. The files are erased as soon as the API starts: step 7 saves them first, and says how to give them back |
| `file of a customer who arrives again, to put back` | the file already left the bucket. Put it back before step 7: "Files that left the bucket", in `backup.md` |
| `property that arrived in an individual account and has nowhere to come from` | the broker lost this property: the record of their account is only in the copy of step 4. Check there whether one of its people asked to be erased, and give the broker the rest to register again. Its files are erased as soon as the API starts: step 7 saves them first, and says how to give them back. The photos that had not arrived yet are still in the bucket, and nothing delivers or erases them: `properties.departure_package_files` has their paths. Once the broker has them, delete those lines, and the cleanup erases the files |
| `file of a property that arrives again, to put back` | the file already left the bucket. Put it back before step 7: "Files that left the bucket", in `backup.md` |
| `property of a broker who left, registered after the backup and not copied` | it is only in the copy of step 4: the broker does not get it until they register it again |
| customer edited after the backup | a corrected value went back to the old one: check it in the copy |
| customer of a membership that was lost | only owner and admin see it: choose who attends it |
| person taken out of a deal after the backup | they are back in that deal, and who attends it sees their name again: take them out |
| held deal closed after the backup | it is open again and its customer already left: check it against the copy of step 4 and record the closing by hand |
| deal left without anyone | the person in it was removed: remove the deal or add the right person |
| deal closed after the backup | it is open again, or with its closing of before: close it again with the date in the copy. Until then nothing holds the data of who took part in it, and in a version from before `customers.closing_owners`, nor of who owned the property: anonymize none of them |
| `commission with a partner taken out or changed after the backup` | the name, the CRECI and the state of that broker are the ones of the backup again, and so is the expense of their share. Tell the account to open the commission and take the partner out again, or correct it |
| customer kept as an owner because a merge was undone | nobody can tell which of the two merged customers owned the property of the closed deal, so neither can be anonymized for 5 years. Do the merge again if they are the same person. If only one was the owner, the copy of step 4 does not say which: ask the account, and ask for help to take the other one out of `customers.closing_owners` |
| authorization left without who gave it | that customer was registered after the backup, and is lost. The authorization and its file stay, and no erasure of a customer will reach them: register the owner again and add them in "Corrigir". That is refused when another authorization took its place, or when the property lost the data of its owner: use the command below this table |
| property of a broker whose membership was lost | only the owner and the administrators see it. Tell the agency to invite the person again, with the same e-mail. That gives them another membership, which does not get the property back by itself: once they are in, use "Give the property back to its broker", below. If they do not come back, change nothing by hand, and ask for help |
| property to check who owns it, authorization to check who gave it | a merge was undone and the backup does not say which of the customers it was, so one or more of them are linked. **Before anonymizing any of them,** do the merge again between them, or correct the owners and who authorized: anonymizing one does not empty the property nor erase the signed file while another one still counts |
| property left without an owner | its owner was registered after the backup, and is lost. The property may still have their address: register the owner again and add them to it, or empty the address and remove the property |
| `rental that was lost` | the property was registered after the backup, or the version has no rentals: it is only in the copy of step 4. Register the property and the rental again, with the same dates, and its ending |
| `rental that was lost, with payments recorded` | after registering the rental again, copy its months from `imobflix_before`, record by record: `properties.rental_months` has the amounts, and `properties.rental_month_records` what was received and transferred. Check them against the statement of the bank |
| `customer of a rental that was lost, not to anonymize` | who was in the contract, or received a transfer of it. Nothing holds their data now, and the 5 years of the contract still count: **do not anonymize them** before the rental is registered again |
| `rental with a transfer left without who received it` | that customer was registered after the backup, and is lost: register them again, make them a landlord in "Corrigir", remove the transfer and record it again, with the same day and amount |
| `rental with a transfer to check who received it`, `customer who may have received a transfer, not to anonymize, export or merge` | a merge was undone and nothing says which of the customers received it. Ask the account. If it is shown to the wrong one, remove the transfer and record it again to the right one. **Until then, do not anonymize, export or merge any of them.** If the rental takes no more records, ask for help |
| rental left without somebody | that customer was registered after the backup, and is lost: register them again and add them in "Corrigir". A rental with somebody anonymized does not change: keep the proof in the copy of step 4 |
| rental to check who is in it | a merge was undone and the backup does not say which of the customers it was, so all of them are in it. Do the merge again if they are the same person, or take the wrong one out in "Corrigir". None of them can be anonymized before that |
| `site that was lost, whose addresses are to be reserved` | its account was registered after the backup, and is lost. **Before step 7, reserve its addresses with the command of "The addresses of a lost site", below this table:** without it somebody else may choose one, and a card of the broker would open the site of that person. The broker signs up again and chooses another address |
| `development that was lost` | the version has no developments, or its account was lost: it is only in the copy of step 4. Before the Deploy, decide whether to restore a version that has them, because their images are erased less than an hour after it. Otherwise register it again, with its floor plans, its files and the price list that the developer confirms |
| `unit of a development that was lost` | the version has no units: it is only in the copy of step 4. Register it again, and before anything else check its reservation with the developer |
| property only for sale with a rental in force | in the backup it was only for sale. The restore made it for sale and rent, because of the rental: check the purpose and the prices |
| `written request to erase a person, check that the file is there` | the file is in the bucket, which the backup of the database does not bring. Open it in the request. If it is gone, ask the agency for it again. If the list of requests below says that the request is `lost`, there is nothing to open: the agency asks again |

**The addresses of a lost site:** only with that line on the list, once for all of them, **before step 7**. In `bash`, with the containers of `imobflix-api` and `imobflix-migrate`, which are stopped (`docker ps -a`):

**First see that the version on the air knows the command.** This must answer `YES`. Without it, do not run the next one, which would start one more API: ask for help.

```
docker cp <api container>:/usr/local/bin/app - | grep -qa reserve-site-addresses && echo YES
```

```
docker exec <postgres> psql -U imobflix -d imobflix_before -Atc 'SELECT address FROM sites.addresses' | docker run --rm -i --network <project>_default --env-file <(docker inspect <api container> <migrate container> --format '{{range .Config.Env}}{{println .}}{{end}}') $(docker inspect <api container> --format '{{.Image}}') reserve-site-addresses
```

It shows no password, and must end with `RESERVED` and a number of 1 or more. **If it does not end by itself in a few minutes, press Ctrl-C** and see that `docker ps` shows no container beside the ones of before; stop the one that it shows. Then do not go on: ask for help. The addresses that a site has now stay with it. With `nothing changed` or any other error, do not go on to step 7: ask for help. **From here on nobody can choose these addresses, not even the broker who had them.** It may be run again, and then says `0`.

**An authorization that "Corrigir" refuses:** ask the account. If another one took its place, the signed file can still be replaced by a copy without the data of who was lost. If the property lost the data of its owner, nothing changes in it.

It can also be erased, with its history. The person who gave it still exists: only their record was lost. Run it only when the account asks for it in writing, after the account has opened the signed file and kept a copy if it needs the proof.

The file opens in the page of the property. If the property was removed, restore it first. One that lost the data of its owner cannot be restored: take the file out by hand, before anything is erased. The first command shows its `<path>`, its size in bytes and its name, with a `|` between them. The last one saves it, and shows the size of the copy:

```
docker exec <postgres container> psql -U imobflix -d imobflix -Atc "SELECT workspace_id || '/' || storage_key, size_bytes, file_name FROM properties.authorizations WHERE id = '<id>'"
umask 077
rm -f signed-authorization
docker exec <rustfs container> sh -c 'encode() { jq -rn --arg value "$1" "\$value | @uri"; }; RC_CONFIG_DIR=/tmp RC_HOST_r="http://$(encode "$RUSTFS_ACCESS_KEY"):$(encode "$RUSTFS_SECRET_KEY")@localhost:9000" rc cat "r/imobflix-private/$1"' sh '<path>' > signed-authorization && wc -c signed-authorization || rm -f signed-authorization
```

**With an error, or if the two sizes are not the same, there is no good copy:** check the `<path>` and do it again. Nothing is erased before the copy is right.

The copy holds personal data. Do not open it on the server: take it to your computer, check there that it opens, and hand it over only to the owner or an administrator of the account (the `workspace_id` that begins the `<path>`), by a way that only they can read. Then delete it from the server and from every computer it went to. The system does not record this, so write down, outside the repository, who asked for it, who took it out, the day and the `id` of the authorization, without any name or content.

Then erase, with the site up. It does nothing if somebody who gave it is still registered. The API erases the signed file by itself in up to two hours, and it cannot be undone:

```
docker exec <postgres container> psql -U imobflix -d imobflix -v ON_ERROR_STOP=1 --single-transaction -c "DELETE FROM properties.authorization_events e WHERE e.authorization_id = '<id>' AND NOT EXISTS (SELECT 1 FROM properties.authorization_signers s WHERE s.authorization_id = e.authorization_id); DELETE FROM properties.authorizations a WHERE a.id = '<id>' AND NOT EXISTS (SELECT 1 FROM properties.authorization_signers s WHERE s.authorization_id = a.id)"
```

Then a list of requests: every one to erase data of a customer, and the ones to change who brought a customer that were lost. It has no name, document or reason, only the account, the `id` of the customer, who asked (the `id` in `auth.members`) and when.

| `result` | What to do |
|---|---|
| `kept` | nothing: the request is in the system, with its terms and answers |
| `lost`, `status` open | tell the account to ask again. It can only do it in a version that has these requests: until then, keep the list. For one to erase, the term starts over |
| `lost`, `status` applied | nothing more to ask: what was erased stays erased. Check it in the customer |
| `lost`, any other `status` | it had ended: tell the account only if it asks |

**Not brought back and not on the list:** customers, deals, comments, recorded contacts, follow-ups, properties, files and finance entries created after the backup, finance entries edited or removed, the partner of a commission recorded or passed on after the backup, the answer given to a fee of a rental after it, balances of accounts typed and movements between accounts recorded after it (the person types the balance of the bank again), a statement import made or undone after it (one that comes back as it was is undone again), new profile photos and CRECI cards. A deal, comment, follow-up, checklist item or lead that was edited goes back to the old text and stage, and a property to the old data, price and status. Merges made after the backup are undone: do the merge again before anonymizing either of the two customers, because the notices with an old WhatsApp or e-mail stayed with the one that was kept. When the one that was kept was removed after the merge, the other one is visible again: remove it too. When the one that was kept is lost, do it between the ones that came back. Until then, whoever became an owner of a property or gave an authorization after the backup may have come back without it, and anonymizing them reaches neither the property nor the signed file. An e-mail about a departure made after the backup that had not gone out yet is lost: the page of the departure still says it all.

### Give the property back to its broker

For a property that belonged to a broker whose membership was lost, here or in the list of the plain restore (`broker not in the copy`). Run it with the site up, after the person accepted the new invitation, and while `imobflix_before` is still there:

```
docker exec <postgres container> psql -U imobflix -d imobflix_before -v ON_ERROR_STOP=1 -At \
  -c "SELECT format('UPDATE properties.properties p SET captor_member_id = m.id FROM auth.members m JOIN auth.users u ON u.id = m.user_id WHERE p.belongs_to = ''captor'' AND p.leaving_since IS NULL AND p.workspace_id = %L AND p.captor_member_id = %L AND NOT EXISTS (SELECT FROM auth.members was WHERE was.id = p.captor_member_id) AND m.workspace_id = p.workspace_id AND m.deleted_at IS NULL AND u.deleted_at IS NULL AND u.email_verified_at IS NOT NULL AND encode(sha256(convert_to(u.email_normalized, ''UTF8'')), ''hex'') = %L;', m.workspace_id, m.id, encode(sha256(convert_to(u.email_normalized, 'UTF8')), 'hex')) FROM auth.members m JOIN auth.users u ON u.id = m.user_id WHERE EXISTS (SELECT FROM properties.properties p WHERE p.captor_member_id = m.id AND p.belongs_to = 'captor')" \
  -c "SELECT 'SELECT ''still without their broker'', count(*) FROM properties.properties p WHERE p.belongs_to = ''captor'' AND p.deleted_at IS NULL AND p.leaving_since IS NULL AND NOT EXISTS (SELECT FROM auth.members m WHERE m.id = p.captor_member_id);'" > brokers.sql &&
docker exec -i <postgres container> psql -U imobflix -d imobflix -At -v ON_ERROR_STOP=1 --single-transaction < brokers.sql
```

There is one `UPDATE` for each broker who looked after a property of their own, with how many went back to them: `UPDATE 0` is a broker who was not lost, or who is not in the team again. The last line says how many still wait. With an `ERROR`, nothing was changed: ask for help. It can be run again when another person comes back.

It only gives a property to the same e-mail, in the same account, and only when the old membership is not in the database at all. **A person who came back with another e-mail gets nothing:** do not change the command, ask for help. It never gives the property to the agency nor to anybody else, and the system does not record it: write down the day and the numbers. Customers of the property that somebody else brought stay hidden from the broker: the agency checks them.

### A CRECI is barred

When step 6 ends with `a CRECI is barred`, the restored database has no place for it, and what our team took off the air would come back. Nothing was applied. As in "An account is suspended", below, prefer a version that has `backend/crates/auth/migrations/20261231100000_creci_checks.sql`, with a backup made after it. **Only Luan decides to go on without it.** Then, with the site closed:

1. Write down who is barred, only ids and days, outside the database. An empty day is somebody who was approved and changed the data after it:

   ```
   docker exec <postgres> psql -U imobflix -d imobflix_before -c "SELECT c.user_id, c.barred_at FROM auth.creci_checks c LEFT JOIN auth.broker_profiles p ON p.user_id = c.user_id WHERE c.barred_at IS NOT NULL OR (c.decision = 'approved' AND (c.full_name, c.professional_name, c.document_type, c.document, c.creci_number, c.creci_state, c.creci_type) IS DISTINCT FROM (p.full_name, p.professional_name, p.document_type, p.document, p.creci_number, p.creci_state, p.creci_type))"
   ```

2. Take the accounts of these people out of the list of the sites: in the panel, write in `BROKER_SITES_WORKSPACES` every account that stays, starting from the value that is there or, without one, from the one in `deploy/compose.prod.yml` of that version. **If nobody stays, set `BROKER_SITES_ENABLED` to `false`:** an empty list brings the one of the version back. That version knows nothing else about them.
3. Erase the checks **only in `imobflix_before`**, and run step 6 again. They stay in the copy of step 4:

   ```
   docker exec <postgres> psql -U imobflix -d imobflix_before -v ON_ERROR_STOP=1 -c "DELETE FROM auth.creci_checks"
   ```

If you give up and put `imobflix_before` back as the current database, ask for help first: its checks come back from that copy.

**When it ends with `the backup has CRECI checks`,** it is the other way around: the site was on a version without `auth.creci_checks`, and the backup is from one that has it. Keeping the current data would erase the checks of the backup, and who was barred with them. Nothing was applied. **Only Luan decides to go on.** Do the same three steps with the database just restored, `-d imobflix`, in the place of `imobflix_before`: write down who is barred, take their accounts out of `BROKER_SITES_WORKSPACES` as step 2 says, erase the checks and run step 6 again. The checks stay in the backup file, and who was checked asks again. **The team is empty after it,** because the version that was on the air had none: add each person again, as in "After a restore" of `platform-team.md`.

### An account is suspended

When step 6 ends with `an account is suspended`, the restored database has no place for the suspension, and the account would open again. Nothing was applied, and `imobflix_before` still is the database of now.

What counts is the backup, and not only the version: if there is one made after the version with the column was on the air, prefer it. Put the current database back, as above for a step 6 that fails, and start again from step 5 with that one. **If the only good backup is an older one, ask for help before going on.**

First see whether the version to go back to has the column: `backend/crates/auth/migrations/20261229130000_suspended_accounts.sql` exists in its commit. **If it does not, that account stays open for as long as that version is on the air. Only Luan decides that.** If the answer is no, put the current database back, as above for a step 6 that fails, and choose a version that has it.

To go on, always with the site closed:

1. Compare with the list of suspended accounts (`suspend-account.md`), kept outside the database, and write there the ones that are missing. From the next item on only the list knows them:

   ```
   docker exec <postgres> psql -U imobflix -d imobflix_before -c "SELECT id, suspended_at FROM auth.workspaces WHERE suspended_at IS NOT NULL"
   ```

2. Lift them **only in `imobflix_before`**. It has to answer `UPDATE` with the number of lines of item 1:

   ```
   docker exec <postgres> psql -U imobflix -d imobflix_before -v ON_ERROR_STOP=1 -c "UPDATE auth.workspaces SET suspended_at = NULL WHERE suspended_at IS NOT NULL"
   ```

3. Run step 6 again. If you give up and put `imobflix_before` back as the current database, suspend them all again before the site opens.
4. If the version has the column, only the Deploy of step 7 creates it, and that Deploy also opens the site. After item 1 of step 7, and before that Deploy, keep the API out of the database:

   ```
   docker exec <postgres> psql -U imobflix -d postgres -c 'ALTER ROLE imobflix_app NOLOGIN'
   ```

   Press **Deploy**. It is expected that it stays waiting or ends in an error: the API cannot enter, and without it the site does not open. Wait until `imobflix-migrate` stops with exit code 0. If it stops with another code, the site stays closed: ask for help.
5. Suspend again each account of the list, as in steps 2 and 3 of `suspend-account.md`. Only when all of them ended with `APPLIED`, let the API in:

   ```
   docker exec <postgres> psql -U imobflix -d postgres -c 'ALTER ROLE imobflix_app LOGIN'
   ```

   It enters by itself, but Docker waits longer after each refusal, up to a minute. **Before pressing Deploy again, wait until this answers `healthy`.** It usually takes up to a minute and a half, and longer on a busy server. Repeat it for up to 5 minutes:

   ```
   docker inspect -f '{{.State.Health.Status}}' <api>
   ```

   A Deploy pressed before that ends at once in an error, `imobflix-api` `is unhealthy`, and does not make it enter sooner. If the Deploy had ended in an error, press it again after `healthy`: without it Caddy stays stopped.

   **If it is not `healthy` after 5 minutes, do not press Deploy again.** The site stays closed, and nothing is lost by waiting. Ask whether the API may enter, with the command at the end of this item. With `f`, run `LOGIN` again and wait 5 more minutes. With `t`, something else stops the API: read why, and ask for help with what it shows:

   ```
   docker logs --tail 50 <api>
   ```

   Read the last lines: the older ones may still say `is not permitted to log in`, from before `LOGIN`.

   **`NOLOGIN` lasts until `LOGIN`, whatever database is put in place and however many times Deploy is pressed.** If you give up, run the command with `LOGIN` too, after suspending the accounts again in the database that stays.

   If the site does not open, ask whether the API may enter:

   ```
   docker exec <postgres> psql -U imobflix -d postgres -Atc "SELECT rolcanlogin FROM pg_roles WHERE rolname = 'imobflix_app'"
   ```

   It must answer `t`. With `f`, the log of the API says `is not permitted to log in`: `LOGIN` was forgotten.

## 7. Open again

1. **Save the files first.** As soon as the API starts, it erases every file that no row of the restored database points to: the documents of customers and the profile photos sent after the backup, and everything of a property registered after it. In the folder of step 4, with free disk for one more copy of every file (`df -h /`):

   ```
   umask 077
   docker stop <rustfs container> && docker run --rm --network none -v <project>_rustfs-data-2:/data:ro postgres:18.7 tar c -C /data . > files-<date>.tar && echo SAVED
   docker start <rustfs container>
   ```

   Go on only if it said `SAVED`. Without it, delete that `files-<date>.tar`, which is cut short and already has personal data, and do this again. **Never put this copy back on the server:** it has files of customers erased later. To give a file back to its account, open the copy in a storage of its own, on another machine: "Test a backup", in `backup.md`, with `files-<date>.tar` in the place of `rustfs.tar` and the dump of step 4 in the place of `imobflix.dump`, which says whose each file is. It holds personal data, and is deleted on the day of step 4.

   Only after `SAVED`: an account created after the backup is lost, and nothing cleans its files. Erase its folders by hand, as in item 6 of "Restore", in `backup.md`.
2. If the chat with Claude is on, keep it off first: "The chat with Claude after a restore", in `backup.md`. Its key only goes back after the Anthropic Console was read. Leave `DEPARTURE_WAIT_TERM_ENABLED` off until whoever left an agency and lost their individual account in this restore has created it again. Leave `DEPARTURE_PACKAGES_ENABLED` and `DEPARTURE_ORIGINALS_TERM_ENABLED` off until every file that step 6 listed is back. Then, in EasyPanel, choose as the Git ref the commit that was on the air before the deploy (`next-deploy.md` has you write it down), **never one from before `343ee25b`**, and press **Deploy**. It starts the site. **If `SIGN_UP_OPEN=false` closed the sign-ups, a version that does not know the variable, such as `07fa991c`, opens them again,** and nothing closes them until a newer version is on the air.
3. Do the checks of `deploy.md`, section 4. If the backup service was stopped, turn it on again after them: item 5 of "With a copy of the backup service", in `backup.md`.
4. Work through the list, and tell the people affected what was lost.
5. On the day written down, and never before the site was checked, Luan deletes by hand the folder of step 4, with every dump and `files-<date>.tar` in it, the open copy (`rm -r /opt/imobflix-backup/restored`), which also has the files, and every database put aside. List the databases: the site uses `imobflix`, which stays. For each of the others (`imobflix_before`, `imobflix_failed_…`, `imobflix_broken`), `docker exec <postgres> psql -U imobflix -d postgres -c 'DROP DATABASE <name>'`.

## When the current database cannot be read

Someone may have changed a stolen password or address after the backup, so the backup alone is not safe to open.

Put the broken one aside first, whatever comes next. It must never be `imobflix_before`, which step 6 reads:

```
docker exec <postgres> psql -U imobflix -d postgres -v ON_ERROR_STOP=1 -c 'ALTER DATABASE imobflix RENAME TO imobflix_broken' -c 'REVOKE CONNECT ON DATABASE imobflix_broken FROM PUBLIC, imobflix_app'
```

It holds personal data too: it is deleted on the day of step 4. Without a step 4, write that day down now, at most 30 days ahead.

**With a newer backup that can be read**, use it as the current one: `newest.dump` is the newest, `old.dump` the one to go back to. Check both dates as in step 5.

```
docker exec <postgres> psql -U imobflix -d postgres -c 'CREATE DATABASE imobflix_before'
docker exec -i <postgres> pg_restore -U imobflix -d imobflix_before --exit-on-error < newest.dump
docker exec -i <postgres> pg_restore -U imobflix -d postgres --create --exit-on-error < old.dump
```

Then follow from step 6. What happened after the newest backup is lost.

**After step 6 and before step 7, close or erase again the accounts of the list of closed accounts,** as above: here the list is the only one that knows what was closed after the newest backup.

**After step 6 and before step 7, shut the catalogue and apply its two lists,** also when it is turned off: in step 5 of "Restore", in `backup.md`, from "Shut the catalogue" on. The day and time are the ones of the newest backup. What changed after it is lost, so an offer taken out, or an address that was ended, would come back. It must end with `CHECKED`. The same day, tell the accounts, as in step 8 there.

**Before step 7 too, take everybody out of our team, and off the air again who our team refused or suspended:** "After a restore", in `platform-team.md`, and then "After a restore", in `creci-check.md`. The newest backup does not know what was decided after it.

**The addresses of sites chosen after the newest backup are lost, and somebody else could choose one.** Before step 7, set `BROKER_SITES_ENABLED` to `false` in EasyPanel, without only taking it out, which turns the sites on, and follow the last part of "The addresses of the sites", in `backup.md`: no site opens again before somebody checked them.

**After step 6 and before step 7, cancel every open request to erase a person.** The answers given after the newest backup are lost, and without this the API would erase a customer whose broker had contested. Whoever asked asks again, and the broker gets the whole term again. On the page of a broker who left, the ones that were open there end too, and the ones the agency recorded after the departure have 10 new days: a contest made after the backup is lost. The routine of these requests starts only after this. A request that had been contested counts as contested and cancelled, so the new one about that customer takes the written request of the person from the start. The same command ends the decisions to go on without a file, because one undone since would come back: decide them again. It turns the site of every broker off, because one turned off since would come back: each one turns it on again, after seeing which properties are on it. It also empties the conversations of the chat, because one erased since would come back, and turns the chat off in every account until its owner turns it on again:

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix <<'SQL'
DO $$ BEGIN
    IF to_regclass('customers.erasure_requests') IS NOT NULL THEN
        UPDATE customers.erasure_requests SET status = 'cancelled', closed_at = now(),
               attachment_key = NULL, attachment_sha256 = NULL, attached_at = NULL,
               attached_by_member_id = NULL WHERE status = 'open';
    END IF;
    IF to_regclass('customers.confirmed_erasures') IS NOT NULL THEN
        DELETE FROM customers.confirmed_erasures;
    END IF;
    IF to_regclass('customers.departure_requests') IS NOT NULL THEN
        UPDATE customers.departure_requests r SET answer = 'cancelled', answered_at = now(), customer_name = NULL
         WHERE erasure_request_id IS NOT NULL AND (answer IS NULL OR (answer = 'done' AND NOT EXISTS (
               SELECT 1 FROM customers.departure_contacts l WHERE l.departure_id = r.departure_id
                  AND l.contact_id = r.contact_id AND l.left_at IS NOT NULL)));
        UPDATE customers.departure_requests SET answer_until = current_date + 10, answer_at_most = NULL,
               told_at = NULL, next_tell_at = NULL, tell_attempts = 0
         WHERE kind = 'erasure' AND erasure_request_id IS NULL AND answer IS NULL;
    END IF;
    IF to_regclass('customers.departure_losses') IS NOT NULL THEN
        UPDATE customers.departure_losses SET ended_at = now() WHERE ended_at IS NULL;
    END IF;
    IF to_regclass('properties.departure_losses') IS NOT NULL THEN
        UPDATE properties.departure_losses SET ended_at = now() WHERE ended_at IS NULL;
    END IF;
    IF to_regclass('sites.sites') IS NOT NULL THEN
        UPDATE sites.sites SET is_on = false, turned_on_at = NULL, off_reason = 'restore', version = version + 1 WHERE is_on;
    END IF;
    IF to_regclass('assistant.conversations') IS NOT NULL THEN
        DELETE FROM assistant.conversations;
        INSERT INTO assistant.account_choices (id, workspace_id, member_id, enabled, text_version, chosen_at)
        SELECT gen_random_uuid(), workspace_id, member_id, false, text_version, now()
          FROM (SELECT DISTINCT ON (workspace_id) * FROM assistant.account_choices
                 ORDER BY workspace_id, chosen_at DESC, id DESC) latest WHERE enabled;
    END IF;
END $$;
SQL
```

**The same day, write to every broker who left and has a request asked again,** even if they had already answered: the answer given after the backup is lost, and without a new one the data is erased. The command lists them, with the day. Before a version with `customers.departure_requests`, skip it.

```
docker exec -i <postgres> psql -U imobflix -d imobflix <<'SQL'
SELECT DISTINCT u.email, r.answer_until AS until FROM customers.departure_requests r
  JOIN customers.departures d ON d.id = r.departure_id JOIN auth.users u ON u.id = d.user_id
 WHERE r.kind = 'erasure' AND r.erasure_request_id IS NULL AND r.answer IS NULL ORDER BY u.email;
SQL
```

> Voltamos o sistema para uma cópia. Se você já respondeu a um pedido, responda de novo até {data}; sem resposta, os dados são apagados quando nada mais obrigar a guardá-los.

**What a person who left recorded for a customer after the backup is lost, and a yes about a held customer no longer erases:** ask the agency to answer again, and the person who left to record it again. The command lists what the agency had agreed to erase and is still stored; one kept by a closed deal, and one the agency agreed to and cancelled later, are on it too. Before a version with `customers.broker_requests`, skip it.

```
docker exec -i <postgres> psql -U imobflix -d imobflix <<'SQL'
SELECT w.name AS agency, u.email AS who_left, b.contact_id, b.answered_at FROM customers.broker_requests b
  JOIN customers.contacts c ON c.workspace_id = b.workspace_id AND c.id = b.contact_id
  JOIN customers.departures d ON d.id = b.departure_id JOIN auth.users u ON u.id = d.user_id
  JOIN auth.workspaces w ON w.id = b.workspace_id
 WHERE b.kind = 'erasure' AND b.answer = 'done' AND NOT b.waits_for_copy AND c.anonymized_at IS NULL
 ORDER BY w.name, b.answered_at;
SQL
```

**Before step 7, leave `DEPARTURE_PACKAGES_ENABLED`, `DEPARTURE_ORIGINALS_TERM_ENABLED` and `DEPARTURE_WAIT_TERM_ENABLED` off, with a newer backup or with none,** even if they were on. With the first, the API would deliver customers who were erased after the backup, or deliver again the ones already received, and end by the term a hold that somebody had already released or closed. With the second, the agency would lose its copy while what is outside was not checked again. With the third, an individual account created after the backup is lost, and the API would erase the documents of customers who wait for somebody who had already created it. Turn them on again only after the customers erased since the backup are erased again and the ones who still wait were checked with their brokers. `DEPARTURES_ENABLED` stays as it was: access can always be ended, and the customers wait hidden.

If step 6 fails here, do not put `imobflix_before` back as the instructions there say: it is a backup, not the current database. If it ended with `ERROR`, nothing was applied, because it is one transaction: fix the cause and run step 6 again. If the connection was cut and you saw no `ERROR`, you cannot know, and it may still be writing: wait until the query of step 5 shows no connection to `imobflix`, put it aside as `imobflix_failed_<day>_<time>`, restore `old.dump` again and only then run step 6. If it fails again, keep the site closed and ask for help.

**With none**, only if Luan decides to open. Restore `old.dump` with the last command above, cancel the open requests to erase a person and empty the chat with the command above, and run this before the deploy. It ends every session, cancels links and invitations, makes every password useless and locks every e-mail, so that a password reset never goes to an old address:

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix <<'SQL'
BEGIN;
UPDATE auth.sessions SET ended_at = now() WHERE ended_at IS NULL;
DELETE FROM auth.password_recoveries;
DO $$ BEGIN
    IF to_regclass('auth.recovery_links') IS NOT NULL THEN
        DELETE FROM auth.recovery_links;
    END IF;
END $$;
DO $$ BEGIN
    IF to_regclass('auth.push_devices') IS NOT NULL THEN
        DELETE FROM auth.push_devices;
    END IF;
END $$;
DELETE FROM auth.contact_changes;
DELETE FROM auth.verification_codes;
DELETE FROM auth.notices;
UPDATE auth.invitations SET deleted_at = now() WHERE accepted_at IS NULL AND deleted_at IS NULL;
UPDATE auth.users
   SET email = 'locked-' || id || '@example.invalid', email_normalized = 'locked-' || id || '@example.invalid',
       password_hash = '$argon2id$v=19$m=19456,t=2,p=1$' || translate(encode(uuid_send(gen_random_uuid()), 'base64'), '=', '')
                       || '$' || translate(encode(sha256(uuid_send(gen_random_uuid())), 'base64'), '=', '');
COMMIT;
SQL
```

Before that deploy, save the files too: item 1 of step 7, in the folder where `old.dump` is. `files-<date>.tar` is deleted on the day written down above, for `imobflix_broken`. There is no dump of step 4 to say whose each file is.

Before giving anyone access back, ask the owner of each account [confirm with legal]:

- who is still on the team, with which role and finance access: whoever left is back in this database. End those memberships first;
- which customers were erased on request since the backup, to erase them again;
- which customers and properties were removed since the backup, because they are visible again. The codes of properties given after it will be given again, to other ones;
- which developments and floor plans were removed since the backup, and what the price lists are now: an old one may be in force again;
- which units were reserved, released or sold since the backup, to check each one with the developer.

Then the people. Do not take off the verification of an e-mail instead of locking it: someone else could sign up over the account. This shows who is locked, with the `id` that the last command uses:

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix <<'SQL'
SELECT id, name, phone FROM auth.users WHERE email = 'locked-' || id || '@example.invalid' AND deleted_at IS NULL ORDER BY name;
SQL
```

For each person, one at a time: confirm who they are by a way that does not come from this database, as in `two-factor-reset.md`, step 1. The phone above is from the day of the backup, and does not count as that way. Only then write their confirmed e-mail back.

**Somebody else chose this e-mail, and an address may carry commands for the server. Never put it inside a command.** Copy this line alone and press Enter. Nothing shows. Then type the e-mail, by hand, and press Enter:

```
read -r E_MAIL
```

This shows what you typed. **Compare it letter by letter:** whoever reads that mailbox gets the account. If it is wrong, do the block above again:

```
printf '%s\n' "$E_MAIL"
```

Now this one, changing only `<postgres>` and `<id>`:

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -v email="$E_MAIL" -U imobflix -d imobflix <<'SQL'
UPDATE auth.users
   SET email = :'email', updated_at = now(),
       email_normalized = CASE WHEN lower(:'email') ~ '@(gmail|googlemail)[.]com$'
           THEN replace(split_part(split_part(lower(:'email'), '@', 1), '+', 1), '.', '') || '@gmail.com'
           ELSE lower(:'email') END
 WHERE id = '<id>' AND email = 'locked-' || id || '@example.invalid' AND deleted_at IS NULL
   AND :'email' ~ '^[^@ ]+@[^@ ]+[.][^@ ]+$'
RETURNING id, email;
SQL
```

- **One line with the `id` and the e-mail, and `UPDATE 1`:** done. The person chooses a new password at `/recuperar-senha`.
- **`UPDATE 0`:** nothing changed. The `id` is wrong, the e-mail is not whole, or this person already has theirs back.
- **`ERROR`:** nothing changed. If it says `users_verified_email_key`, another login already has this e-mail: stop and ask for help.

## A file that nobody can read

The operation gets an e-mail a day while a customer who left with a broker has a file outside the agency that is missing or is not the one that was copied. **Nothing is erased: the copy of the agency stays until this is solved.** The log of the API has the `departure_id`, the `contact_id` and no name.

1. See which files the package has, and the original of each one. The path is the one in the bucket:

   ```
   docker exec -i <postgres> psql -U imobflix -d imobflix <<'SQL'
   SELECT f.document_id AS id, p.departure_id || '/' || f.storage_key AS outside, encode(f.sha256, 'hex') AS sha256,
          d.workspace_id || '/' || d.storage_key AS original, d.deleted_at IS NULL AS has_original
     FROM customers.departure_packages p JOIN customers.departure_package_files f ON f.package_id = p.id
     LEFT JOIN customers.contact_documents d ON d.id = f.document_id
    WHERE p.departure_id = '<departure_id>' AND p.contact_id = '<contact_id>';
   SQL
   ```

2. **The original exists.** Copy it in the bucket from `original` to `outside`, with the key of the storage. The `sha256` of what you copied has to be the one of the list: if it is not, copy nothing over and ask for help. The next day the routine reads it again, finds the same file and goes on.
3. **The line has no `outside`,** or the customer already arrived without a file: the copy did not find the original at the time. If the original is there now, the broker gets it from the agency by hand.
4. **Not even the original exists.** Look in the last copies: "Files that left the bucket", in `backup.md`, with the path of `original` or of `outside`. If no copy has it, Luan decides whether the broker goes on without it. Write in the diary of the operation, with no name: the day, the `departure_id`, the `contact_id`, the `id` of the file and where it was looked for. Then go on without it, as below.

**If the log says `the storage does not answer: nothing else was erased by the term` every hour and the site opens other files,** the storage answers, but not for the first customers of the list. After three that it cannot read the routine stops, and it always starts from the same ones, so **nobody after them is erased**. The three lines `a file outside it could not be read` just before it have their `departure_id` and `contact_id`. List their files as in 1 and open each `outside` with the key of the storage: the one that gives an error, and not "not found", is damaged. Delete it from the bucket and put it back as in 2, or as in 4 when there is no original. If they all open, wait for the next hour. If no file opens, it is the storage: see its log first.

### Go on without a file

**Files missing in more than one departure are not a loss:** stop. It looks like the wrong storage, or a restore that did not finish. A file that is missing or changed keeps the copy of the agency. If the package had it, the customer does not arrive at the broker either.

The command runs in the container of the API. It shows ids and states, never a name:

```
docker exec <api> /usr/local/bin/app lost-files show <departure_id> <contact_id>
```

Outside the agency a file is `ok`, `missing`, `changed` (not the one that was copied) or `unread` (the storage did not answer, which is not a loss: wait). `original` says whether the agency still has it.

```
docker exec <api> /usr/local/bin/app lost-files accept <departure_id> <contact_id> --decided-by "<who>" --reason lost --file <id>
```

- **`lost`:** nobody has it. The command refuses while the agency still has the original, which has to be copied as in 2.
- **`by-hand`:** the agency gave it to the broker. Only with a confirmation in writing of the owner or of an administrator of the agency, kept outside the repository: there the original still opens, and it will be erased. The confirmation says which files. **With `--arrived`, `by-hand` covers every missing file:** use it only when the written confirmation names each file that `show` lists with `original ok`, and each one was given.
- One `--file` for each file. Another one missing later still holds.
- Who already arrived has no ids any more: `--arrived <how many>` in place of `--file`, with the number that `show` gives. `show` also lists the originals with the name of a missing one. `lost` is refused while any of them opens, even when it is another file with the same name: do not answer `by-hand` to get past it. Give that original to the broker as well, with the confirmation in writing, or leave the copy where it is.
- `--decided-by` is who operates, never a customer. It stays in the database, and not in the log.

**Nothing is erased by the command.** It holds only 24 hours later, and the operation gets an e-mail with the ids and that hour. A customer whose file was already read that day is read again only on the next one. Then the customer arrives, and the broker reads the name of the file among the ones that were missing; the copy of the agency goes by its term, with all its other rules. A file that is found meanwhile is delivered, and a changed one never is. Before erasing, the routine looks again for the original of a file decided as `lost`: if the agency has it after all, or the storage does not answer, nothing is erased and the daily e-mail goes on. Then take the decision back and copy the original as in 2. **To put an original back in the bucket yourself, take the decision back first,** while `undo` is still accepted: one that returns in the instant between that reading and the erasing is lost. The decision is of one customer: a file with no customer named that passes on to the package of another one needs a new decision there. Until the copy of the customer goes, take the decision back with the id that `accept` and `show` give:

```
docker exec <api> /usr/local/bin/app lost-files undo <decision_id>
```

After that `undo` is refused, even if a file with no customer named is still in the deal. If its original comes back, the file stays past the term and the daily e-mail goes on, with no command to end it: ask for help the same day, and do not touch the database by hand. Taking a decision back sends no e-mail: write it in the diary.

### A file of a property

A property that left with its broker waits whole for a file that is missing or changed: before it is copied, and again before it arrives. The operation gets an e-mail with the `departure_id` and the `property_id` of each one, once a day while they wait, and again the same day only when another one starts to wait. It shows at most 20, and how many more. One stopped by another error (the database, a copy that takes too long, a full disk) is in the same e-mail, as `por um erro do sistema`, from the second hour in a row. An API that always restarts within the hour never gets there, and then only its log tells of it. Every hour the log of the API also says `a property of who left was not copied` or `a property of who left did not arrive whole`, with the reason.

```
docker exec <api> /usr/local/bin/app lost-property-files show <departure_id> <property_id>
```

Each line has the id of a file, its kind and its two states, as above. `outside not copied yet` means that only the original counts so far. A photo has a line for the original and one for each size, all with the same id.

1. **Outside is `missing` or `changed`, and the original is `ok`:** copy it in the bucket, as in 2 above. The paths and the `sha256`:

   ```
   docker exec -i <postgres> psql -U imobflix -d imobflix <<'SQL'
   SELECT f.kind, f.of_id AS id, f.width, k.departure_id || '/' || f.storage_key AS outside, encode(f.sha256, 'hex') AS sha256,
          k.workspace_id || '/' || coalesce(d.storage_key, a.storage_key, r.storage_key, 'property-photos/' || p.file_id
              || coalesce('/' || f.width || '.webp', '/original')) AS original
     FROM properties.departure_packages k JOIN properties.departure_package_files f ON f.package_id = k.id
     LEFT JOIN properties.documents d ON d.id = f.of_id
     LEFT JOIN properties.authorizations a ON a.id = f.of_id
     LEFT JOIN properties.rental_files r ON r.id = f.of_id
     LEFT JOIN properties.photos p ON p.id = f.of_id
    WHERE k.departure_id = '<departure_id>' AND k.property_id = '<property_id>' AND f.storage_key IS NOT NULL;
   SQL
   ```

2. **The original is `missing` too, or it was not copied yet:** look in the last copies: "Files that left the bucket", in `backup.md`. Put back only the same file.
3. **No copy has it:** Luan decides, and it goes in the diary, as in 4 above. Then:

   ```
   docker exec <api> /usr/local/bin/app lost-property-files accept <departure_id> <property_id> --decided-by "<who>" --reason lost --file <id>
   ```

`lost`, `by-hand`, the 24 hours and the e-mail are as above. A photo goes whole or not at all: one that lost any size does not go. While the agency still has any file of it, another size or one that changed, `lost` is refused, because the term would keep the property for good: give the broker what is left and use `by-hand`. Then the property arrives in up to three hours, and the page of the arrival counts the files that did not. A file that is found meanwhile goes as always. **A decision taken before the copy does not cover the package:** if the file is lost again outside, decide again. Take it back, until the property goes on, with:

```
docker exec <api> /usr/local/bin/app lost-property-files undo <decision_id>
```

**The e-mail `Não apagado: dados de quem saiu` also goes out when erasing fails,** with no file missing. The log then says `the copy of the agency was kept:` and what was not erased: `the property`, `the customer`, `the files of who left`, or `the run ended before its end`, with the error. What failed is still in the agency: it is an error of the system to fix, and there is nothing to decide with these commands.

**Do not leave it for later.** After three customers in a row that fail, the routine leaves the other customers for the next hour, and the same goes for the properties. It always starts from the same ones, so three that always fail at the start of the queue stop the term of **everybody after them** until somebody solves it: the data of who left stays in the agency after the 30 days. The e-mail comes every day while it lasts.

## Rehearse

`backend/app/src/tests/restore.rs` runs the script on invented data in every CI run and checks the values. It also fails when a table or column appears that this guide does not know: decide what the script does with it, then update `restore/columns.txt`.

Before the deploy that drops `members_user_key`, someone follows this whole page once, on a machine that is not the server.
