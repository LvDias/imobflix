# Close an account at the request of its owner

For somebody who asks to leave Imobflix, with an individual account or only taking part in accounts of others. Who is or was in an agency is refused. There is no screen for it. Closing takes effect at once and can be undone; from the 30th day of the request the data is erased, by hand and for good: "Erase", below.

## 1. Confirm who is asking

The request comes from the e-mail of the login, and that alone is not enough: call the person as in step 1 of `two-factor-reset.md`. Then see the phone of the login, and whether the password, the e-mail or the phone changed in the last 7 days.

**Somebody else chose this e-mail, and an address may carry commands for the server. Never put it inside a command.** Copy this line alone and press Enter. Nothing shows. Then type the e-mail, by hand, and press Enter:

```
read -r E_MAIL
```

Now this one, changing only `<postgres>`:

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -v email="$E_MAIL" -U imobflix -d imobflix <<'SQL'
SELECT u.phone, e.event, e.occurred_at FROM auth.users u LEFT JOIN auth.person_events e ON e.user_id = u.id AND e.occurred_at > now() - interval '7 days' AND e.event IN ('password_changed', 'password_recovered', 'email_changed', 'phone_changed') WHERE lower(u.email) = lower(:'email') AND u.email_verified_at IS NOT NULL AND u.deleted_at IS NULL ORDER BY e.occurred_at;
SQL
```

- **One line, with `event` empty, and `phone` is the number that was called:** go on.
- **A line with an `event`:** stop. Nothing is closed until 7 days after the last one. Then start this step again, with another call.
- **Another number in `phone`, or no line:** stop and ask for help.

Ask for the "yes" in writing, from the same e-mail, after saying what is about to happen: everybody loses this account at once, the invitations are cancelled, the forms stop, and nothing changes in the accounts of others where the person takes part, which they can no longer open. A link to a file that is already open works until it ends: 2 minutes for documents, 10 for photos of properties and 15 for the photo of the profile.

## 2. Find the person

The e-mail again, typed by hand and never inside a command. Copy this line alone and press Enter. Nothing shows. Then type the e-mail, by hand, and press Enter:

```
read -r E_MAIL
```

Now this one, changing only `<postgres>`:

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -v email="$E_MAIL" -U imobflix -d imobflix <<'SQL'
SELECT id, created_at FROM auth.users WHERE lower(email) = lower(:'email') AND email_verified_at IS NOT NULL AND deleted_at IS NULL;
SQL
```

From here on use only the `id`.

## 3. See what would change

Copy `docs/ops/erase-account.sql` to an empty folder on the server and work from it. The preview is the step itself, undone at the end and without the lock that makes the other accounts wait:

```
grep -qx 'COMMIT;' erase-account.sql && sed -e '/^LOCK TABLE /d' -e 's/^COMMIT;$/ROLLBACK;/' erase-account.sql | docker exec -i <postgres> psql -q -v ON_ERROR_STOP=1 -v step=close -v person=<id> -v asked_at=now -U imobflix -d imobflix
```

Nothing at all means that the file was changed while being copied: copy it again, and never run the `sed` alone, because the step would be applied. It shows how much of each thing changes. An empty `account` is somebody without an account of their own: only their login closes. An `ERROR` with `nothing changed` says everything that is in the way. Do not work around it: ask for help. It makes only this person and this account wait. If somebody joins or leaves the account at that moment, a count may be one more or one less than what the step changes. An `ERROR` with `lock timeout` or `deadlock detected` changed nothing either: run it again.

### Who waits

A preview makes no other account wait. From the start to the end of a `close`, a `reopen` or an `erase`, **in every account and not only in this one**, these wait or fail:

- creating an account;
- creating, sending again, cancelling or accepting an invitation;
- changing the role of somebody or taking them out of a team;
- the departure of a broker from an agency.

Entering, reading and saving customers go on as always in the other accounts. The API has 10 connections to the database: ten of those requests waiting at the same moment would hold the whole site until this ends. A `close` or a `reopen` changes few rows. An `erase` may take long: "Erase", below.

## 4. Close

```
grep -qx 'COMMIT;' erase-account.sql && { cat erase-account.sql; printf '%s\n' '\echo APPLIED'; } | docker exec -i <postgres> psql -q -v ON_ERROR_STOP=1 -v step=close -v person=<id> -v asked_at=now -U imobflix -d imobflix
```

**It worked if it ends with `APPLIED`. Without `APPLIED`, do not conclude anything: look, as below.** Nothing at all, when nobody interrupted it, means that the file was changed while being copied.

### If it was interrupted

**Do not interrupt a `close`, a `reopen` or an `erase`:** the database goes on by itself, and may still apply it. If it was interrupted, or the connection fell, do not run it again yet. First wait until this shows `0`. It counts every `psql` at work, so close any other one:

```
docker exec <postgres> psql -U imobflix -d imobflix -Atc "SELECT count(*) FROM pg_stat_activity WHERE pid <> pg_backend_pid() AND application_name = 'psql' AND state <> 'idle'"
```

Then read what was done, and write it in the list:

```
docker exec <postgres> psql -U imobflix -d imobflix -c "SELECT workspace_id, user_id, asked_at, erase_from, withdrawn_at, erased_at FROM auth.account_closures WHERE user_id = '<id>' ORDER BY asked_at DESC"
```

Only the first line counts, which is the last request. With `withdrawn_at` empty, the `close` was applied; with a day in `withdrawn_at`, the `reopen`; with a day in `erased_at`, the `erase`. If it does not show what the step does, or there is no line, nothing changed: run the step again. The exception is an `erase` repeated after a restore, whose day was already there: run it again in any case.

## 5. Write it down outside the database

At once, in the list of closed accounts, kept where the key of the copies is: `account`, `person`, `asked_at` with the time zone, `erase_from` and the last step done (`close`, `reopen` or `erase`), as the last lines show them, and who of us confirmed the identity and when. `account` may be empty. No name, e-mail or document. **A copy from before the request does not know that the account was closed: after a restore only this list says so.**

## If the person changes their mind

Before the data is erased, confirm who is asking again, with the e-mail and a call to the same number (the command of step 1 does not show a closed login), see the preview of step 3 and run step 4, both with `step=reopen` in place of `step=close`. Then update the list. The account comes back with the same people and the forms that were on. The old sessions and the invitations do not. It refuses when the e-mail or the phone is already confirmed in another sign-up.

## Erase

**There is no way back but a copy.** From the day in `erase_from` of the list:

1. Count the files of the account, with the `account` of the list. If it is empty there is no folder, and this step and the last one do not apply. The storage keeps each file as a folder with one `xl.meta`, so count only these:

   ```
   docker exec <rustfs container> find /data/imobflix-private/<account> -name xl.meta | wc -l
   ```

2. With more than 2,000 customers, first create the four indexes of "A large account", below. See the preview of step 3, with `-v step=erase` in place of `-v step=close` and `-v asked_at='<asked_at of the list>'` in place of `-v asked_at=now`. It shows how many rows leave each table, and how many `profile files of other people in the folder, which stay`: the photo or the CRECI card that somebody else sent while they had this account open is theirs, and still in use. The later of the two days, the one of the list and the one of the database, is the one that counts, so with `now` it always refuses. If the preview refuses, remove the four indexes now.

   **`the account has a site: run erase-site first`** is the only refusal that this command settles, and it erases the site for good: run it only when every other point is settled and item 3 comes right after it. In `bash`, with the containers of `imobflix-api`, which may be stopped, and of `imobflix-migrate`, which has ended (`docker ps -a`).

   **First see that the version on the air knows the command.** This must answer `YES`. Without it, do not run the next one, which would start one more API: ask for help.

   ```
   docker cp <api container>:/usr/local/bin/app - | grep -qa erase-site && echo YES
   ```

   Then run it. It shows no password:

   ```
   docker run --rm --network <project>_default --env-file <(docker inspect <api container> <migrate container> --format '{{range .Config.Env}}{{println .}}{{end}}') $(docker inspect <api container> --format '{{.Image}}') erase-site <account>
   ```

   It ends with `the site is erased`. **If it does not end by itself in a few minutes, press Ctrl-C** and see that `docker ps` shows no container beside the ones of before; stop the one that it shows. Then do not go on: ask for help. With `nothing changed`, nothing was. With `run it again`, do so. Then see this preview again. **From here on nobody can use the addresses of the site, even if the person changes their mind:** what stays of each one is a code that does not show it.
3. Run step 4 with the same two values. **It worked if it ends with `APPLIED`** and with a day in `erased_at`. Without `APPLIED`, do not conclude anything: look, as in "If it was interrupted", above. Do not interrupt it: the database goes on by itself, and may still apply it. Item 2 and this one take the same time each, and during this one "Who waits", above, holds: choose an hour with little use. If the four indexes were created, remove them now, **also when this failed or was interrupted.**
4. Write `erase` in the list as the last step. The line stays there for as long as a copy from before this day exists.
5. Two days later, run the command of item 1 and the preview of item 2 again. The cleanup of the files goes by the day each one was sent, and runs by itself. **Only when the count is exactly the number of `profile files of other people` tell the person that it is finished:** almost always both are `0`. `No such file or directory` with `0` is right only if item 1 found the folder. With any other number, ask for help. **Delete nothing by hand:** what is left may be the photo of somebody else.

### A large account

| Account | Time of an `erase`, and of its preview |
|---|---|
| 500 customers, 4,000 lines of history, 2,000 entries | 0.25 s |
| 5,000 customers, 40,000 lines of history, 10,000 follow-ups, 20,000 entries, 100,000 lines of audit, 500 properties | 44 s |
| the same, with the four indexes below | 4 to 6 s |

Measured once, with invented data, on a computer with a fast disk and up to 1.5 GB for the database: the server may take longer. The cleanup of the files is apart and was not measured. For each customer and each deal erased, the database reads the whole history of the account again, so twice the customers with twice the history is about four times as long. The limit of 2,000 customers is a prudent choice, not a measure.

Count them, also the removed ones. An empty `account` has no customers: skip this.

```
docker exec <postgres> psql -U imobflix -d imobflix -c "SELECT count(*) FROM customers.contacts WHERE workspace_id = '<account>'"
```

With more than 2,000, before the preview, **remove** and then **create**. Neither stops who is using the site, and each one took less than a second.

Remove, which is also right when none of them exists:

```
docker exec <postgres> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix -c "DROP INDEX CONCURRENTLY IF EXISTS customers.erase_1" -c "DROP INDEX CONCURRENTLY IF EXISTS customers.erase_2" -c "DROP INDEX CONCURRENTLY IF EXISTS customers.erase_3" -c "DROP INDEX CONCURRENTLY IF EXISTS customers.erase_4"
```

Create:

```
docker exec <postgres> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix -c "CREATE INDEX CONCURRENTLY erase_1 ON customers.activities (workspace_id, contact_id)" -c "CREATE INDEX CONCURRENTLY erase_2 ON customers.activities (workspace_id, deal_id)" -c "CREATE INDEX CONCURRENTLY erase_3 ON customers.follow_ups (workspace_id, contact_id)" -c "CREATE INDEX CONCURRENTLY erase_4 ON customers.follow_ups (workspace_id, deal_id)"
```

**It worked only if it shows `CREATE INDEX` four times.** One that fails or is interrupted leaves an invalid index with its name: it does not help, and still weighs on every save. Remove all four and create them again; never add `IF NOT EXISTS`, which would accept the invalid one in silence. If it fails again, remove them and ask for help. Nothing of the account was touched.

After the `erase`, whatever its result, run "Remove" again. It has to show `DROP INDEX` four times. Left there, they weigh on every save in the history and in the follow-ups of every account.

### What may hold the data

An `ERROR` with `nothing changed` says everything that holds the data:

| It says | What to do |
|---|---|
| `the wait ends on …` | wait until that day |
| `an event of the account was not delivered yet` | wait a few minutes and run it again; if it stays, follow the alert of the stuck queue |
| `the account is suspended` | nothing is erased, and a `close` is refused too, until the suspension is lifted: `suspend-account.md`. Tell the person that the request was received and is waiting; ask for help on what to say of the reason |
| `the person is in our team` | nothing is closed nor erased while they may open the area of the team: they are removed from it first, by `platform-team.sql`, and then the step runs again |
| `a customer has an open request to be erased` | it is answered first: ask for help |
| `a deal closed less than 5 years ago`, `a rental is in force or ended less than 5 years ago` | nothing is erased. The account stays closed, and somebody tells the person until when |

What stays: ids, dates and the cost of the chat, with no name; the account and the person, emptied, because the records of others point to them. In the accounts of others the person leaves the team, their dashboards there are erased, what they recorded stays with the owner of the account under "Pessoa removida", and the invitations to their address are emptied. In the catalogue between brokers, who gave the person the address of a property goes on reading the name, the CRECI, the reason and the days it was opened. The audit of those accounts keeps the address of an invitation as it always did, partly hidden, and gets no record of this departure. An invitation sent to the address after the account closed stays, because it may be for who signs up with it now. The e-mail, the phone and the document are free for a new sign-up. The copies keep the data until they expire.

## After a restore

Before the site opens, for each person of the list, repeat the last step written there. If the account is also in the list of suspended accounts (`suspend-account.md`), follow both lists in the order of their days, because a `close` and an `erase` refuse a suspended account:

- `close`: step 4, with `-v asked_at='<asked_at of the list>'` in place of `-v asked_at=now`, so that the wait does not start again;
- `reopen`: step 4 with `step=reopen`;
- `erase`: first as in `close`, and then again with `step=erase` and the same `asked_at`. **After any restore, also the complete one:** the database says that it was erased, and the copy brought the data back. If the copy also brought back something that holds the data, in the table of "What may hold the data", the account is closed already: the site may open, and `erase` runs again as soon as that is settled. Then the files, as in item 5 of "Erase". The site of the broker came back with the copy too: run `erase-site` again before the `erase`, as in item 2 of "Erase". With the site closed nobody waits for it, so the four indexes of "A large account" are optional here: without them it only takes longer. If they were created, remove them before the site opens.

After the plain restore of `backup.md`, step 4 already took everybody out of the account. A `reopen` made after that restore gives it back only to its owner, and the others are invited again.

If the restored version is from before `auth.account_closures`, the script fails there. After a complete restore the accounts that were closed stay closed, and the site may open. After a simple one they are open again: keep the site closed until it is on a version that has the table. On that version, before anything else, follow this list: `close` writes down again what the database lost. Nobody knows any more who else was in the account, so a later `reopen` gives it back only to its owner, and the others are invited again; the forms stay off, and the owner turns them on again. **After a complete restore, do not leave the newer version for later:** the data of who was already erased came back with the copy and stays in the database, with the login closed, until it is erased again. Do not tell that person again that it is finished before that.

`nobody has this id, or the account is already closed`, on a `close`, and `no account waiting to be erased`, on a `reopen`, mean that this step has nothing to repeat; an `erase` still follows its `close`. Any other `ERROR`, except on `erase`: keep the site closed and ask for help.
