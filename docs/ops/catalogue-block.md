# Block an account in the catalogue

Only by decision of Imobflix, for who copies the properties of others or breaks the rules of the catalogue. Only we lift it, and there is no term.

**What stops, at once:** the account looks at nothing in the catalogue, its own offers leave it, and every address released to it or by it ends for good. The person reads "O catálogo está fechado para você. Fale com o suporte."

**What goes on:** everything else. The site of the broker, the customers, the deals and the check of the CRECI do not change. To close the whole account, use `suspend-account.md`.

The version on the air must have the catalogue. It works with `CATALOGUE_ENABLED` on or off.

## 1. Find the account

If the id came from `catalogue-totals.md` or from the log, go to step 2.

**Somebody else chose this e-mail, and an address may carry commands for the server. Never put it inside a command.** Copy this line alone and press Enter. Nothing shows. Then type the e-mail, by hand, and press Enter:

```
read -r E_MAIL
```

See that it is right:

```
printf '%s\n' "$E_MAIL"
```

Now this one, changing only `<postgres>`:

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -v email="$E_MAIL" -U imobflix -d imobflix <<'SQL'
SELECT w.id AS account, w.kind, b.blocked_at FROM auth.users u JOIN auth.members m ON m.user_id = u.id AND m.role = 'owner'
  JOIN auth.workspaces w ON w.id = m.workspace_id AND w.deleted_at IS NULL LEFT JOIN catalogue.blocks b ON b.workspace_id = w.id
 WHERE lower(u.email) = lower(:'email') AND u.email_verified_at IS NOT NULL;
SQL
```

It shows one line for each account that the person owns. The one of the catalogue is the `individual`. `blocked_at` empty means that it is not blocked. `(0 rows)`: the e-mail is wrong, or the person owns no account.

## 2. See what would change

**A block ends every address of the account for good, also when it is lifted. A wrong id does that to somebody else.** So always look first.

Copy `docs/ops/catalogue-block.sql` to an empty folder on the server and work from it. Copy this line alone, press Enter, paste the id of the account, and press Enter:

```
read -r ACCOUNT
```

Then, changing only `<postgres>`. It is the block itself, undone at the end:

```
grep -qx 'COMMIT;' catalogue-block.sql && sed -e 's/^COMMIT;$/ROLLBACK;/' -e 's/^\\echo APPLIED$/\\echo PREVIEW/' catalogue-block.sql | docker exec -i <postgres> psql -qx -v ON_ERROR_STOP=1 -v step=block -v account="$ACCOUNT" -U imobflix -d imobflix
```

It must end with `PREVIEW`, and nothing changed. See that `owner` is the e-mail of the right person: it is personal data, only for the screen. The other lines are how many offers leave the catalogue, and how many open requests and released addresses the account has, asked by it and to it. `what_changed` is what the next step would say.

- Nothing at all means that the file was changed while being copied: copy it again.
- An `ERROR` changed nothing. With `invalid input syntax for type uuid`, the id was pasted wrong: go back to `read -r ACCOUNT`. With `no account has this id`, go back to step 1. With `only an individual account`, it is an agency, which does not take part: look for the account of the broker.

## 3. Block

In the same window, changing only `<postgres>`:

```
docker exec -i <postgres> psql -qx -v ON_ERROR_STOP=1 -v step=block -v account="$ACCOUNT" -U imobflix -d imobflix < catalogue-block.sql
```

**It worked if the last line is `APPLIED`.** Above it are the same lines, with `blocked now` in `what_changed`, and the day. With `nothing: it was already blocked`, nothing changed, and running it again does no harm.

- An `ERROR` changed nothing. With `lock timeout`, run it again.
- With neither `APPLIED` nor `ERROR`, the file was cut while being copied: copy it again and run it again.

## 4. Write it down and tell the person

At once, in the **list of blocked accounts**, kept outside the database with the list of suspended accounts: the id of the account, the day and the time, the last step done (`block` or `lift`), the reason and who of us decided. No name, e-mail or document. **A copy from before does not know about the block.**

Then write to the person from the support address: that the catalogue is closed for them, the reason in one sentence, that nothing else changed, and how to answer.

## Lift

Steps 2 to 4 with `step=lift` in place of `step=block`. `what_changed` says `lifted now`, or `nothing: it was not blocked`. The offers come back as they were, unless something else keeps them out. The addresses do not: who needs one asks again.

## After a restore

- After the **complete** restore (`restore-after-changes.md`) the blocks stay as they were just before it. Before the site opens, repeat the last step of each account of the list all the same, as below: every one should answer `nothing: …`.
- After the **plain** restore (`backup.md`), before the site opens and after `catalogue-after-restore.sql`, repeat for each account of the list the last step written there, with steps 2 and 3. The ones that say `nothing: …` were already right. With `no account has this id`, the account is not in the copy or was erased: go on to the next one.
- **If the copy is from before the catalogue,** the script fails with `relation "catalogue.blocks" does not exist`, because the Deploy still has to create the tables. Follow "When the copy is from before the catalogue", in `backup.md`. The same goes for coming back to a version with the catalogue after going back to one without it.
