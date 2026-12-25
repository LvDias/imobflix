# Close an account at the request of its owner

For somebody who asks to leave Imobflix, with an individual account or only taking part in accounts of others. Who is or was in an agency is refused. There is no screen for it. Closing takes effect at once and can be undone; from the 30th day of the request the data is erased, by hand and for good: "Erase", below.

## 1. Confirm who is asking

As in step 1 of `two-factor-reset.md`: the mailbox alone is not enough. Say what is about to happen: everybody loses this account at once, the invitations are cancelled, the forms stop, and nothing changes in the accounts of others where the person takes part, which they can no longer open. A link to a file that is already open works until it ends: 2 minutes for documents, 10 for photos of properties and 15 for the photo of the profile.

## 2. Find the person

```
docker exec <postgres> psql -U imobflix -d imobflix -c "SELECT id, created_at FROM auth.users WHERE lower(email) = lower('pessoa@example.com') AND email_verified_at IS NOT NULL AND deleted_at IS NULL"
```

From here on use only the `id`.

## 3. See what would change

Copy `docs/ops/erase-account.sql` to an empty folder on the server and work from it. The preview is the step itself, undone at the end:

```
grep -qx 'COMMIT;' erase-account.sql && sed 's/^COMMIT;$/ROLLBACK;/' erase-account.sql | docker exec -i <postgres> psql -q -v ON_ERROR_STOP=1 -v step=close -v person=<id> -v asked_at=now -U imobflix -d imobflix
```

Nothing at all means that the file was changed while being copied: copy it again, and never run the `sed` alone, because the step would be applied. It shows how much of each thing changes. An empty `account` is somebody without an account of their own: only their login closes. An `ERROR` with `nothing changed` says everything that is in the way. Do not work around it: ask for help. For a few seconds nobody creates or accepts an invitation, in any account. An `ERROR` with `lock timeout` or `deadlock detected` changed nothing either: run it again.

## 4. Close

```
grep -qx 'COMMIT;' erase-account.sql && { cat erase-account.sql; printf '%s\n' '\echo APPLIED'; } | docker exec -i <postgres> psql -q -v ON_ERROR_STOP=1 -v step=close -v person=<id> -v asked_at=now -U imobflix -d imobflix
```

**It worked only if it ends with `APPLIED`.** Nothing at all means that the file was changed while being copied.

## 5. Write it down outside the database

At once, in the list of closed accounts, kept where the key of the copies is: `account`, `person`, `asked_at` with the time zone, `erase_from` and the last step done (`close`, `reopen` or `erase`), as the last lines show them, and who of us confirmed the identity and when. `account` may be empty. No name, e-mail or document. **A copy from before the request does not know that the account was closed: after a restore only this list says so.**

## If the person changes their mind

Before the data is erased, confirm who is asking again, see the preview of step 3 and run step 4, both with `step=reopen` in place of `step=close`. Then update the list. The account comes back with the same people and the forms that were on. The old sessions and the invitations do not. It refuses when the e-mail or the phone is already confirmed in another sign-up.

## Erase

**There is no way back but a copy.** From the day in `erase_from` of the list:

1. Count the files of the account, with the `account` of the list. If it is empty there is no folder, and this step and the last one do not apply. The storage keeps each file as a folder with one `xl.meta`, so count only these:

   ```
   docker exec <rustfs container> find /data/imobflix-private/<account> -name xl.meta | wc -l
   ```

2. See the preview of step 3, with `-v step=erase` in place of `-v step=close` and `-v asked_at='<asked_at of the list>'` in place of `-v asked_at=now`. It shows how many rows leave each table, and how many `profile files of other people in the folder, which stay`: the photo or the CRECI card that somebody else sent while they had this account open is theirs, and still in use. The later of the two days, the one of the list and the one of the database, is the one that counts, so with `now` it always refuses.
3. Run step 4 with the same two values. **It worked only if it ends with `APPLIED`** and with a day in `erased_at`. While it runs, nobody creates or accepts an invitation, in any account. How long that takes with a large account was not measured: choose an hour with little use.
4. Write `erase` in the list as the last step. The line stays there for as long as a copy from before this day exists.
5. Two days later, run the command of item 1 and the preview of item 2 again. The cleanup of the files goes by the day each one was sent, and runs by itself. **Only when the count is exactly the number of `profile files of other people` tell the person that it is finished:** almost always both are `0`. `No such file or directory` with `0` is right only if item 1 found the folder. With any other number, ask for help. **Delete nothing by hand:** what is left may be the photo of somebody else.

An `ERROR` with `nothing changed` says everything that holds the data:

| It says | What to do |
|---|---|
| `the wait ends on …` | wait until that day |
| `an event of the account was not delivered yet` | wait a few minutes and run it again; if it stays, follow the alert of the stuck queue |
| `a customer has an open request to be erased` | it is answered first: ask for help |
| `a deal closed less than 5 years ago`, `a rental is in force or ended less than 5 years ago` | nothing is erased. The account stays closed, and somebody tells the person until when |

What stays: ids, dates and the cost of the chat, with no name; the account and the person, emptied, because the records of others point to them. In the accounts of others the person leaves the team, what they recorded stays with the owner of the account under "Pessoa removida", and the invitations to their address are emptied. The audit of those accounts keeps the address of an invitation as it always did, partly hidden, and gets no record of this departure. An invitation sent to the address after the account closed stays, because it may be for who signs up with it now. The e-mail, the phone and the document are free for a new sign-up. The copies keep the data until they expire.

## After a restore

Before the site opens, for each person of the list, repeat the last step written there:

- `close`: step 4, with `-v asked_at='<asked_at of the list>'` in place of `-v asked_at=now`, so that the wait does not start again;
- `reopen`: step 4 with `step=reopen`;
- `erase`: first as in `close`, and then again with `step=erase` and the same `asked_at`. **After any restore, also the complete one:** the database says that it was erased, and the copy brought the data back. If the copy also brought back something that holds the data, in the table above, the account is closed already: the site may open, and `erase` runs again as soon as that is settled. Then the files, as in item 5 of "Erase".

After the plain restore of `backup.md`, step 4 already took everybody out of the account. A `reopen` made after that restore gives it back only to its owner, and the others are invited again.

If the restored version is from before `auth.account_closures`, the script fails there. After a complete restore the accounts that were closed stay closed, and the site may open. After a simple one they are open again: keep the site closed until it is on a version that has the table. On that version, before anything else, follow this list: `close` writes down again what the database lost. Nobody knows any more who else was in the account, so a later `reopen` gives it back only to its owner, and the others are invited again; the forms stay off, and the owner turns them on again. **After a complete restore, do not leave the newer version for later:** the data of who was already erased came back with the copy and stays in the database, with the login closed, until it is erased again. Do not tell that person again that it is finished before that.

`nobody has this id, or the account is already closed`, on a `close`, and `no account waiting to be erased`, on a `reopen`, mean that this step has nothing to repeat; an `erase` still follows its `close`. Any other `ERROR`, except on `erase`: keep the site closed and ask for help.
