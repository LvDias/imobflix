# Close an account at the request of its owner

For somebody who asks to leave Imobflix, with an individual account or only taking part in accounts of others. Who is or was in an agency is refused. There is no screen for it. Closing takes effect at once and can be undone; the data is erased later, from the 30th day of the request, by a step that does not exist yet.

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

At once, in the list of closed accounts, kept where the key of the copies is: `account`, `person`, `asked_at` with the time zone, `erase_from` and the last step done (`close` or `reopen`), as the last lines show them, and who of us confirmed the identity and when. `account` may be empty. No name, e-mail or document. **A copy from before the request does not know that the account was closed: after a restore only this list says so.**

## If the person changes their mind

Before the data is erased, confirm who is asking again, see the preview of step 3 and run step 4, both with `step=reopen` in place of `step=close`. Then update the list. The account comes back with the same people and the forms that were on. The old sessions and the invitations do not. It refuses when the e-mail or the phone is already confirmed in another sign-up.

## After a restore

Before the site opens, for each person of the list, repeat the last step written there:

- `close`: step 4, with `-v asked_at='<asked_at of the list>'` in place of `-v asked_at=now`, so that the wait does not start again;
- `reopen`: step 4 with `step=reopen`.

`nobody has this id, or the account is already closed`, on a `close`, and `no account waiting to be erased`, on a `reopen`, mean that there is nothing to repeat. Any other `ERROR`: keep the site closed and ask for help.
