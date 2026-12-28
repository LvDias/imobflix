# Suspend an account

Only by decision of Imobflix, and only an individual account: an agency is refused, because its brokers could not start to leave. There is no screen for it and no term: nothing is erased, and only we lift it. For somebody who asks to leave, use `erase-account.md`.

**What stops, at once and for everybody in the account:** every screen and route of it, the chat, its invitations, its site forms and the reminders of its charges. A request already being saved at that moment still ends. A link to a file that is already open works until it ends, 15 minutes at most.

**What goes on:** signing in and out, security, "Baixar meus dados" and the accounts of others where the person takes part. The e-mail, the phone and the document stay taken, and the owner cannot create another account. The terms of the requests to erase that are already open also go on, and may erase the customer. With `AUTO_CHARGES_ENABLED`, the charges marked for it go on entering the books, and nobody sees them until the suspension is lifted.

**Nobody can answer a customer from inside a suspended account, and we have no tool for it.** Answer the open requests before suspending. One that arrives later: write down the day it arrived, tell the customer that it was received, and, if it cannot wait, lift the suspension for as long as the owner needs to answer it, unless an order or an abuse forbids that: then ask for help. Never change the data of a customer by hand in the database.

## Before the first one

- `NEXT_PUBLIC_SUPPORT_EMAIL` is a mailbox that somebody reads every day: it is the only way out that the page of a suspended account shows. It goes into the site when its image is built, so changing it needs another Deploy.
- The version on the air has the page that explains the suspension.
- The list of step 4 exists, outside the database.

## 1. Find the account

**Somebody else chose this e-mail, and an address may carry commands for the server. Never put it inside a command.** Copy this line alone and press Enter. Nothing shows. Then type the e-mail, by hand, and press Enter:

```
read -r E_MAIL
```

Now this one, changing only `<postgres>`:

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -v email="$E_MAIL" -U imobflix -d imobflix <<'SQL'
SELECT w.id, w.kind, w.suspended_at FROM auth.users u JOIN auth.members m ON m.user_id = u.id AND m.role = 'owner' JOIN auth.workspaces w ON w.id = m.workspace_id AND w.deleted_at IS NULL WHERE lower(u.email) = lower(:'email') AND u.email_verified_at IS NOT NULL ORDER BY m.deleted_at IS NULL DESC;
SQL
```

From here on use only the `id` of the line that is `individual`. No line means that the person owns no account, or that it was already erased.

## 2. See what would change

Copy `docs/ops/suspend-account.sql` to an empty folder on the server and work from it. The preview is the step itself, undone at the end:

```
grep -qx 'COMMIT;' suspend-account.sql && sed -e 's/^COMMIT;$/ROLLBACK;/' suspend-account.sql | docker exec -i <postgres> psql -q -v ON_ERROR_STOP=1 -v step=suspend -v account=<id> -U imobflix -d imobflix
```

Nothing at all means that the file was changed while being copied: copy it again. It shows how many `people` lose the account, how many requests of customers to be erased are open and the nearest term of them. That is the sum of two: the ones of this account, and the ones without an answer about customers who left an agency with the owner, which the owner answers in "Suas saídas". One of a customer who already arrived in the account has no term, so `nearest_term` may be empty with a request open. A request that can only be answered when the hold ends is not counted. It only counts the requests recorded in the system: ask the owner about the ones that came by e-mail or WhatsApp, unless an order forbids telling them. **Have the open ones answered before suspending.** An `ERROR` changed nothing. With `lock timeout`, run it again.

## 3. Suspend

```
grep -qx 'COMMIT;' suspend-account.sql && { cat suspend-account.sql; printf '%s\n' '\echo APPLIED'; } | docker exec -i <postgres> psql -q -v ON_ERROR_STOP=1 -v step=suspend -v account=<id> -U imobflix -d imobflix
```

It worked if it ends with `APPLIED`. Without it, do not conclude anything: wait a minute and run the query of step 1, which shows the day in `suspended_at` when the account is suspended.

## 4. Write it down and tell the owner

At once, in the list of suspended accounts, kept outside the database with the list of closed accounts: `account`, the day and the time, the last step done (`suspend` or `lift`), the reason and who of us decided. No name, e-mail or document. **A copy from before does not know about the suspension.**

Then write to the owner from the support address: that the account is suspended, the reason in one sentence, that nothing was erased, and how to answer. If the suspension comes from an order that may forbid telling the reason, ask for help before writing.

Who takes part in the account without being its owner also reads that it is suspended, and may write to the support address. **Only the owner is told the reason.** Tell the others only that the account is suspended, and to talk to the owner.

## Lift

Steps 2 and 3 with `step=lift` in place of `step=suspend`; then update the list and tell the owner. The account comes back as it was: the invitations still in their term and the forms work again. The reminders of the days in between are not sent.

## With a request to leave

`erase-account.sql` refuses a suspended account, both to close it and to erase it. One already closed may be suspended, and then its data is not erased until the suspension is lifted. The request does not stay without an answer: `erase-account.md`, "What may hold the data".

## After a restore

After the **complete** restore (`restore-after-changes.md`) there is nothing to do: the accounts stay as they were just before it. It refuses to go back to a version that cannot keep an account suspended, with `an account is suspended`: follow "An account is suspended", in that guide.

After the **plain** restore (`backup.md`), and after a complete one when the current database was lost, before the site opens, repeat for each account of the list the last step written there. `already suspended` and `not suspended` mean that there is nothing to repeat. If the account is also in the list of closed accounts, follow both lists in the order of their days. If the copy has no `auth.workspaces.suspended_at`, the script fails. When the version going on the air has it, follow items 4 and 5 of "An account is suspended", in `restore-after-changes.md`. Where they say step 7, here it is right before the Deploy that opens the site. When it does not, the account opens with the site: only Luan decides that, and it is suspended again as soon as a version that has it is on the air.
