# Hold one offer of the catalogue

For one property that must not be shown to other brokers while we look at it: a complaint of its owner, photos of somebody else, a wrong price. Only we let it go, and there is no term. For who does it again and again, use `catalogue-block.md`.

**What stops, at once:** nobody else sees the offer, nor an address of it that had been released. Its captor reads "Fora: em análise pelo Imobflix.".

**What goes on:** the property, its page on the site of the broker and the other offers. A released address opens again when the offer is let go, if its term did not end.

**While it is held, the captor cannot take it out, and removing and restoring the property does not end the hold.** The same property registered again in the same account is refused too, by its registry number or by its address. **What escapes is an address that was changed, or one without its postal code,** because it looks like another property. So look again after some days, with step 1. If the property is there again, block the account: `catalogue-block.md`.

## 1. Find the offer

Each page of a property in the catalogue has the id of the offer at the end of its address, after `/imoveis/catalogo/`. If whoever complained sent it, go to step 2.

Otherwise, find it by the e-mail of the captor. **Somebody else chose this e-mail, and an address may carry commands for the server. Never put it inside a command.** Copy this line alone and press Enter. Nothing shows. Then type the e-mail, by hand, and press Enter:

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
SELECT p.code_number AS code, o.id AS offer, o.property_id AS property, o.held_at FROM auth.users u
  JOIN auth.members m ON m.user_id = u.id AND m.role = 'owner'
  JOIN auth.workspaces w ON w.id = m.workspace_id AND w.deleted_at IS NULL
  JOIN properties.catalogue_offers o ON o.workspace_id = w.id
  JOIN properties.properties p ON p.workspace_id = o.workspace_id AND p.id = o.property_id
 WHERE lower(u.email) = lower(:'email') AND u.email_verified_at IS NOT NULL ORDER BY p.code_number;
SQL
```

It shows every offer of the captor. `code` is the number of the property, without `IM-` and the zeros: `IM-0042` is `42`. `held_at` empty means that it is not held. `(0 rows)`: the e-mail is wrong, or the person has nothing in the catalogue.

## 2. See what would change

Copy `docs/ops/catalogue-hold.sql` to an empty folder on the server and work from it. Copy this line alone, press Enter, paste the id of the offer, and press Enter:

```
read -r OFFER
```

Then, changing only `<postgres>`. It is the hold itself, undone at the end:

```
grep -qx 'COMMIT;' catalogue-hold.sql && sed -e 's/^COMMIT;$/ROLLBACK;/' -e 's/^\\echo APPLIED$/\\echo PREVIEW/' catalogue-hold.sql | docker exec -i <postgres> psql -qx -v ON_ERROR_STOP=1 -v step=hold -v offer="$OFFER" -U imobflix -d imobflix
```

It must end with `PREVIEW`, and nothing changed. See that `code` is the number of the right property, and `account` the one of its captor. `what_changed` is what the next step would say.

- Nothing at all means that the file was changed while being copied: copy it again.
- An `ERROR` changed nothing. With `invalid input syntax for type uuid`, the id was pasted wrong: go back to `read -r OFFER`. With `no offer has this id`, it was taken out before the hold: go back to step 1, because offered again it has another id.

## 3. Hold

In the same window, changing only `<postgres>`:

```
docker exec -i <postgres> psql -qx -v ON_ERROR_STOP=1 -v step=hold -v offer="$OFFER" -U imobflix -d imobflix < catalogue-hold.sql
```

**It worked if the last line is `APPLIED`.** Above it are the same lines, with `held now` in `what_changed`, and the day. With `nothing: it was already held`, nothing changed, and running it again does no harm.

- An `ERROR` changed nothing. With `lock timeout`, run it again.
- With neither `APPLIED` nor `ERROR`, the file was cut while being copied: copy it again and run it again.

## 4. Write it down and tell the captor

At once, in the **list of offers held**, kept outside the database with the list of blocked accounts: the ids of the offer, the account and the property, the day and the time, the last step done (`hold` or `lift`), the reason and who of us decided. No address, name or e-mail. **Letting it go is written down too: the list repeats the last step after a restore, and without it an offer let go would be held again.**

Then write to the captor from the support address: which property, by its code, the reason in one sentence, and what is missing for it to come back.

## Let it go

Steps 2 to 4 with `step=lift` in place of `step=hold`. `what_changed` says `let go now`, or `nothing: it was not held`. The offer shows again if nothing else keeps it out. With `let go now, and closed: its property was removed`, the property had been removed during the hold, and nothing of it is left in the catalogue: it is offered again only if the captor restores and offers it. Write it down as `lift` too.

## After a restore

- After the **complete** restore (`restore-after-changes.md`) the offers stay as they were just before it. Before the site opens, repeat the last step of each offer of the list all the same, as below: every one should answer `nothing: …`.
- After the **plain** restore (`backup.md`), before the site opens and after `catalogue-after-restore.sql`, repeat for each offer of the list the last step written there, with steps 2 and 3. The ones that say `nothing: …` were already right. **With an `ERROR` that says `no offer has this id`, look for the property:** the copy may have another offer of it. Copy the first line alone, press Enter, paste the id of the property from the list, and press Enter:

  ```
  read -r PROPERTY
  ```

  ```
  docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -v property="$PROPERTY" -U imobflix -d imobflix <<'SQL'
  SELECT id AS offer, held_at FROM properties.catalogue_offers WHERE property_id = :'property';
  SQL
  ```

  If it shows an offer, hold that one and write its id in the list. **`(0 rows)`: keep it in the list, with `hold`.** The property may be there without its offer, and the captor may offer it again after the site opens. Look for it with this command every day of the first week, and then once a week, and hold the new offer.
- **If the copy is from before the catalogue,** no offer exists any more, and each captor puts theirs in again. Before letting them, see "When the copy is from before the catalogue", in `backup.md`.
