# Go back after people already used the new version

For Luan, with help. Use it when a deploy has to be undone and people changed things since the backup. A plain restore (`backup.md`) would bring back old e-mails and passwords, cancelled invitations, people who left, erased customers and messages already sent.

`<postgres>`, `<api>` and `<caddy>` are the container names in `docker ps`.

> **Between steps 5 and 6, never press Deploy.** The site would open with the old passwords and invitations.

## 1. Close the site

```
docker stop <caddy> <api>
```

Keep it closed until step 7. The API applies the requests to erase a person every hour: started before step 6, it would erase a customer whose request was contested or cancelled after the backup. A check made with the site open is only true for the moment it ran.

## 2. Is a restore needed?

Only for the version that lets a person belong to more than one account:

```
docker exec <postgres> psql -U imobflix -d imobflix -c "SELECT count(*) FROM (SELECT user_id FROM auth.members WHERE deleted_at IS NULL GROUP BY user_id HAVING count(*) > 1) t"
```

**This shortcut is only for an update whose one new migration was `20261224120000_several_accounts.sql`.** If the update brought any other migration, go on as with more than zero: `imobflix-migrate` of the previous code refuses the database (`VersionMissing`), and even with every file kept, the previous API answers 500 in the history of a customer in which the new version wrote what it does not know, and never applies the requests to erase a person.

**Zero, and no other migration: no restore.** With the site still closed, deploy the **previous code**, keeping the migration file of this version (`20261224120000_several_accounts.sql`) and adding one that creates `members_user_key` again. Without that file, `imobflix-migrate` refuses the database. Never deploy the new code with the index back: a second invitation would end in an error 500. Nothing is lost. Stop here.

**More than zero:** prefer a fix in a new version, because a restore loses customers, deals and entries written since the backup. Continue only if Luan decides so.

## 3. Can the current database be read?

Yes: continue. No: go to "When the current database cannot be read".

## 4. Copy the current database

Work from one empty folder on the server until the end of step 6. Copy into it `docs/ops/restore-keep.sql` **of the new version**, the one being left: the previous version may not have the file.

Do not use the command of `backup.md`: it writes `imobflix.dump`, which may be the very backup you are about to restore. Write today's date in the name:

```
umask 077
docker exec <postgres> pg_dump -U imobflix -Fc imobflix > current-<date>.dump
```

It holds personal data: encrypt it, keep it off the repository and write down the day it will be deleted, **at most 30 days ahead** [confirm with legal]. The same day applies to every database this guide puts aside: `imobflix_before`, `imobflix_failed_…` and `imobflix_broken`.

## 5. Restore next to the current one

Only the database. **Do not restore the files**: that would bring back the files of erased customers.

The backup must come from a version that already has `auth.person_events` and `auth.rule_acceptances`. With an older one, step 6 fails and applies nothing.

Copy the backup to the same folder as `old.dump` and check, in `Archive created at`, that it is the day you want and not today's copy:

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

Then list the databases again: `imobflix` must be there and `imobflix_before` must not. The failed one waits for step 7.

What the script copies from the current database:

| What | Result |
|---|---|
| E-mail, phone, password, two-step verification, consent, bank data | as they are now |
| Links and codes in progress, sessions | cancelled; everyone signs in again |
| Roles, who left, invitations, deadline and rules accepted | as they are now |
| Versions of the terms: accepted, notices seen, e-mails | as they are now, and no e-mail already sent goes out again. A version from before `auth.terms_acceptances` has no place for them: the proof is only in the copy of step 4 |
| Finance access | what was taken away stays away; what was given after the backup does not come |
| Forms: key, on or off, and every consent text | as they are now. A version from before `notice` in `customers.lead_form_consents` has no place for the notice and the policy shown with each text, and they are lost |
| Document of a customer, who brought and who attends each one, who attends each deal | as they are now |
| What holds each deal at a departure | as it is now. A version from before `customers.hold_facts` has no place for it, and it is lost |
| Requests to change who brought a customer | as they are now, answered or open. A version from before `customers.ownership_requests` has no place for them, and they are lost |
| Requests to erase data of a person | as they are now, with their terms and answers. A version from before `customers.erasure_requests` has no place for them, and they are lost |
| Notices to who brought a customer, and the e-mails about them | as they are now, and no e-mail of a day already sent goes out again. A version from before `customers.owner_notices` has no place for them, and they are lost |
| Who left an agency, what goes with them, and the customers and deals that left | as they are now. A version from before `customers.departures` has no place for them: if someone already left, step 6 ends with `ERROR` and applies nothing |
| Customers, deals, comments, follow-ups, checklist items and files that were removed or erased | stay removed |
| Customer or deal data that was emptied | stays empty |
| Chat with Claude: on or off in each account, personal books, acceptances, conversations and spend | only as they are now: nothing of it comes from the backup, so an erased conversation stays erased. A conversation of a membership that was lost does not come. A version from before `assistant` has no place for them: they are only in the copy of step 4 |
| Properties | the removed ones stay removed, the ones emptied with an anonymized owner stay empty and closed to changes, address and notes that were emptied stay empty, a code already used is never given again, and the owners of each property are as they are now. What a merge made after the backup had moved goes back to who owned it in the backup, because the merge is undone. When the backup does not say who, and the customer that was kept is lost, it goes to every customer merged into it, and so does an authorization: somebody may then be shown as an owner, or as who gave an authorization, without having been, and the list below says where. One that was only edited goes back to the data, price and status of the backup, as a deal does. A version from before `properties` has no place for them: they are only in the copy of step 4, and the codes start over. A version from before the source "Captação" has no place for it: step 6 ends with `ERROR` and applies nothing if a removed customer has it. The same for a removed property whose history has a change of owner or of registry number |
| Photos of properties | as they are now, with their order and captions, while their property exists. An erased one stays erased |
| Audit, the person's record, queued events and e-mails | kept; nothing already sent goes out again |

It ends with a list of what needs a person:

| `lost` | What to do |
|---|---|
| person signed up, account or form created after the backup | tell them to do it again; the site of a lost form stops sending leads |
| membership to invite again | invite again |
| rule accepted by a membership that was lost | nothing: the new invitation asks for it. The proof is in the copy of step 4 |
| customer, deal or file of a broker who left, created after the backup | it is only in the copy of step 4: the broker does not get it until someone enters it again |
| customer edited after the backup | a corrected value went back to the old one: check it in the copy |
| customer of a membership that was lost | only owner and admin see it: choose who attends it |
| person taken out of a deal after the backup | they are back in that deal, and who attends it sees their name again: take them out |
| deal left without anyone | the person in it was removed: remove the deal or add the right person |
| authorization left without who gave it | that customer was registered after the backup, and is lost. The authorization and its file stay, and no erasure of a customer will reach them: register the owner again and add them in "Corrigir". That is refused when another authorization took its place, or when the property lost the data of its owner: use the command below this table |
| property to check who owns it, authorization to check who gave it | a merge was undone and the backup does not say which of the customers it was, so one or more of them are linked. **Before anonymizing any of them,** do the merge again between them, or correct the owners and who authorized: anonymizing one does not empty the property nor erase the signed file while another one still counts |
| property left without an owner | its owner was registered after the backup, and is lost. The property may still have their address: register the owner again and add them to it, or empty the address and remove the property |
| `written request to erase a person, check that the file is there` | the file is in the bucket, which the backup of the database does not bring. Open it in the request. If it is gone, ask the agency for it again. If the list of requests below says that the request is `lost`, there is nothing to open: the agency asks again |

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

**Not brought back and not on the list:** customers, deals, properties, files and finance entries created after the backup, finance entries edited or removed, new profile photos and CRECI cards. A deal, comment, follow-up, checklist item or lead that was edited goes back to the old text and stage, and a property to the old data, price and status. Merges made after the backup are undone: do the merge again before anonymizing either of the two customers, because the notices with an old WhatsApp or e-mail stayed with the one that was kept. When the one that was kept is lost, do it between the ones that came back. Until then, whoever became an owner of a property or gave an authorization after the backup may have come back without it, and anonymizing them reaches neither the property nor the signed file.

## 7. Open again

1. If the chat with Claude is on, keep it off first: "The chat with Claude after a restore", in `backup.md`. Its key only goes back after the Anthropic Console was read. Then deploy the previous version. It starts the site.
2. Do the checks of `deploy.md`, section 4.
3. Work through the list, and tell the people affected what was lost.
4. On the day written down, and never before the site was checked, Luan deletes by hand the folder of step 4, with every dump in it, and every database put aside. List the databases: the site uses `imobflix`, which stays. For each of the others (`imobflix_before`, `imobflix_failed_…`, `imobflix_broken`), `docker exec <postgres> psql -U imobflix -d postgres -c 'DROP DATABASE <name>'`.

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

**After step 6 and before step 7, cancel every open request to erase a person.** The answers given after the newest backup are lost, and without this the API would erase a customer whose broker had contested. Whoever asked asks again, and the broker gets the whole term again. A request that had been contested counts as contested and cancelled, so the new one about that customer takes the written request of the person from the start. The same command empties the conversations of the chat, because one erased since would come back, and turns the chat off in every account until its owner turns it on again:

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix <<'SQL'
DO $$ BEGIN
    IF to_regclass('customers.erasure_requests') IS NOT NULL THEN
        UPDATE customers.erasure_requests SET status = 'cancelled', closed_at = now(),
               attachment_key = NULL, attachment_sha256 = NULL, attached_at = NULL,
               attached_by_member_id = NULL WHERE status = 'open';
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

If step 6 fails here, do not put `imobflix_before` back as the instructions there say: it is a backup, not the current database. If it ended with `ERROR`, nothing was applied, because it is one transaction: fix the cause and run step 6 again. If the connection was cut and you saw no `ERROR`, you cannot know, and it may still be writing: wait until the query of step 5 shows no connection to `imobflix`, put it aside as `imobflix_failed_<day>_<time>`, restore `old.dump` again and only then run step 6. If it fails again, keep the site closed and ask for help.

**With none**, only if Luan decides to open. Restore `old.dump` with the last command above, cancel the open requests to erase a person and empty the chat with the command above, and run this before the deploy. It ends every session, cancels links and invitations, makes every password useless and locks every e-mail, so that a password reset never goes to an old address:

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix <<'SQL'
BEGIN;
UPDATE auth.sessions SET ended_at = now() WHERE ended_at IS NULL;
DELETE FROM auth.password_recoveries;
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

Before giving anyone access back, ask the owner of each account [confirm with legal]:

- who is still on the team, with which role and finance access: whoever left is back in this database. End those memberships first;
- which customers were erased on request since the backup, to erase them again;
- which customers and properties were removed since the backup, because they are visible again. The codes of properties given after it will be given again, to other ones.

Then, for each person: confirm who they are by a way that does not come from this database, as in `two-factor-reset.md`, step 1. Only then write their confirmed e-mail back in `email` and, in lower case, in `email_normalized`; they choose a new password at `/recuperar-senha`. Do not take off the verification of an e-mail instead of locking it: someone else could sign up over the account.

## Rehearse

`backend/app/src/tests/restore.rs` runs the script on invented data in every CI run and checks the values. It also fails when a table or column appears that this guide does not know: decide what the script does with it, then update `restore/columns.txt`.

Before the deploy that drops `members_user_key`, someone follows this whole page once, on a machine that is not the server.
