# The team: add and remove somebody

For Luan. Who is in the team opens the area of the team (`/equipe`) and sees the CRECI card of whoever asked for the check: `creci-check.md`. It is a person, not an account, and no role of an account gives it. There is no screen for this: only these commands do it.

**At least two people, always,** because nobody checks their own CRECI. Give it only to who does this work, and remove whoever stops doing it on the same day.

Anybody can be added while `CRECI_REVIEW_ENABLED` is out of the panel: until it is on, the area does not exist for them either.

## Before every step

Open the terminal of the server and run this. It finds the database of Imobflix, and the next blocks use it:

```
P=$(docker ps -q --filter label=com.docker.compose.service=imobflix-postgres); echo "$P" | wc -w
```

**It must show `1`.** With another number, stop and ask for help. If you close the terminal, run it again, and the blocks of step 3 too.

Copy `docs/ops/platform-team.sql`, of the version that is on the air, to an empty folder on the server, and go into that folder with `cd`.

## Add somebody

### 1. The person prepares the login

Send this to them:

> Entre no Imobflix, em Configurações → Segurança: confirme o seu e-mail e o seu celular, e ligue a verificação em duas etapas. Guarde os códigos de recuperação. Quando terminar, me avise. Eu vou ligar para você antes de liberar o acesso.

The team never asks for the password, a code of the application or a recovery code.

### 2. Call the person

A common call, to a number that you already had, never to one that came in the message. Ask, without telling the answer: "Você ligou a verificação em duas etapas do Imobflix? Em que dia e hora, mais ou menos?" Write the answer down for the next step. **If they did not do it, stop:** somebody else may have their mailbox and password. Ask for help.

### 3. Find the person

**The e-mail was written by somebody else, and an address may carry commands for the server. Never put it inside a command.** Copy this line alone and press Enter. Nothing shows. Then type the e-mail, by hand, and press Enter:

```
read -r E_MAIL
```

The same for the phone. It is the one you called, with `+55` and the area code, only numbers after the `+`, as in `+5562900000000`:

```
read -r PHONE
```

Now copy everything of this one, without changing it. It also forgets the person of the time before:

```
PERSON='' TWO_STEPS=''
docker exec -i "$P" psql -v ON_ERROR_STOP=1 -v email="$E_MAIL" -v phone="$PHONE" -U imobflix -d imobflix <<'SQL'
SELECT u.id, u.phone = :'phone' AND u.phone_verified_at IS NOT NULL AS is_the_phone_called,
       to_char(t.enabled_at AT TIME ZONE 'America/Sao_Paulo', 'DD/MM/YYYY HH24:MI') AS two_steps_since,
       t.id AS two_steps,
       (SELECT count(*) FROM auth.person_events e WHERE e.user_id = u.id AND e.occurred_at > now() - interval '7 days'
           AND e.event IN ('password_changed', 'password_recovered', 'email_changed', 'phone_changed')) AS changes_in_7_days,
       EXISTS (SELECT 1 FROM auth.platform_members m WHERE m.user_id = u.id AND m.removed_at IS NULL) AS in_the_team
  FROM auth.users u LEFT JOIN auth.two_factors t ON t.user_id = u.id
 WHERE lower(u.email) = lower(:'email') AND u.email_verified_at IS NOT NULL AND u.deleted_at IS NULL;
SQL
```

It shows one line. Compare each column:

| Column | Must be | If it is not |
|---|---|---|
| `is_the_phone_called` | `t` | the login has another phone, or it was not confirmed. Stop: call again and ask |
| `two_steps_since` | the day and the hour that the person said | empty: the two steps are off, go back to step 1. Another day: stop, and ask for help |
| `changes_in_7_days` | `0` | the password, the e-mail or the phone changed. Wait until 7 days after it, and start again with another call |
| `in_the_team` | `f` | `t`: they are already in the team. If the area does not open for them, see "The two steps changed", below |

`(0 rows)` means that no confirmed login has this e-mail: check how it is written.

Now put here the `id` and the `two_steps` of that line. The next steps use only them. `two_steps` is the one that the person told you about in the call: if it changes before the end, the script refuses.

```
PERSON='<id>'
TWO_STEPS='<two_steps>'
```

### 4. See what would change

```
grep -qx 'COMMIT;' platform-team.sql && sed -e 's/^COMMIT;$/ROLLBACK;/' platform-team.sql | docker exec -i "$P" psql -q -v ON_ERROR_STOP=1 -v step=add -v person="$PERSON" -v two_steps="$TWO_STEPS" -U imobflix -d imobflix
```

It must show `added`, and in `people_in_the_team` how many there would be. **`person` must be the `id` of step 3.** Nothing was written yet. Anything else: the table "What it may say", below.

### 5. Add

```
grep -qx 'COMMIT;' platform-team.sql && { cat platform-team.sql; printf '%s\n' '\echo APPLIED'; } | docker exec -i "$P" psql -q -v ON_ERROR_STOP=1 -v step=add -v person="$PERSON" -v two_steps="$TWO_STEPS" -U imobflix -d imobflix && PERSON='' TWO_STEPS=''
```

**It worked if it ends with `APPLIED`.** Without it, or if the connection fell, run the same block again: it never adds twice. When it works, it also empties `PERSON` and `TWO_STEPS`, so that the next use does not take this person by mistake.

### 6. Write it down

At once, as below in "The list of the team". Then tell the person: "Seu acesso está liberado. Entre no Imobflix e abra o endereço do site com /equipe no fim. Ele pede a senha e o código do aplicativo, e a entrada vale por 4 horas." While `CRECI_REVIEW_ENABLED` is out of the panel, tell them that the page does not exist yet.

## Remove somebody

On the day the person stops doing this work, before closing or erasing their login, and **at once, without waiting for anybody,** if their phone or computer was lost or stolen, or if a session of theirs may be with somebody else.

1. Step 3 of "Add somebody", only to find the `id` and to fill in `PERSON`. The other columns do not matter here, and `TWO_STEPS` stays empty. **If it shows no line, do not look further:** take everybody out with the block of "After a restore", below, and add the others again, from step 2 of "Add somebody". Then go to item 4.
2. See what would change. It must show `removed`, and **`person` must be the `id` of step 3**:

   ```
   grep -qx 'COMMIT;' platform-team.sql && sed -e 's/^COMMIT;$/ROLLBACK;/' platform-team.sql | docker exec -i "$P" psql -q -v ON_ERROR_STOP=1 -v step=remove -v person="$PERSON" -v two_steps= -U imobflix -d imobflix
   ```

3. Remove. It worked if it ends with `APPLIED`, and then it also empties `PERSON`. Without `APPLIED`, it may be run again:

   ```
   grep -qx 'COMMIT;' platform-team.sql && { cat platform-team.sql; printf '%s\n' '\echo APPLIED'; } | docker exec -i "$P" psql -q -v ON_ERROR_STOP=1 -v step=remove -v person="$PERSON" -v two_steps= -U imobflix -d imobflix && PERSON='' TWO_STEPS=''
   ```

4. Update "The list of the team".

The area closes for them at the next thing they press. A photo already open on their screen stays there until they close it. Their login and their account go on as before, and what they decided stays. If a device was lost, ask them to end the other sessions in Configurações → Segurança.

If `people_in_the_team` is below `2`, add another person: with one, nobody checks the CRECI of that one, and with none the requests wait.

## The two steps changed

Whoever turned the two steps off and on again, or changed the phone of the application, reads in the area: "Sua verificação em duas etapas mudou ou está desligada. Fale com quem cuida da equipe." **That is on purpose:** somebody with their mailbox and password could do the same. Do not remove and add at once:

1. "Remove somebody", above.
2. "Add somebody" from step 2, with the call.

The same for who came back to the team after a time away.

## What it may say

An `ERROR` with `nothing changed` changed nothing.

| It says | What to do |
|---|---|
| `added`, `removed` | in the preview, go on. In the step, done if `APPLIED` is there |
| `was already in the team, nothing to do`, `was not in the team, nothing to do` | nothing: it is already so |
| `the e-mail is not confirmed`, `the phone is not confirmed`, `the two steps are off` | the person does it, as in step 1, and you start again |
| `the two steps were set up again since this person was added` | "The two steps changed", above |
| `the two steps are not the ones of step 3` | they changed after the call, or `TWO_STEPS` is empty or of somebody else. Do step 3 again. If `two_steps` is now another one, call again, from step 2 |
| `nobody has this id`, or `invalid input syntax for type uuid` | `PERSON` or `TWO_STEPS` was cut when copying, or is empty because the step already worked. See "Who is in the team now", and fill them in again if it did not |
| `the login is closed` | the person asked to leave Imobflix, and does not enter the team |
| `relation "auth.platform_members" does not exist` | the version on the air is older than the team. Nothing to do on it |
| `lock timeout` | run the same block again |
| nothing at all | the file was cut while being copied: copy it again |
| anything else | stop and ask for help |

## Who is in the team now

Only ids and days:

```
docker exec -i "$P" psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix <<'SQL'
SELECT m.user_id AS person, (m.added_at AT TIME ZONE 'America/Sao_Paulo')::date AS since,
       u.deleted_at IS NULL AND t.id IS NOT NULL AS can_enter
  FROM auth.platform_members m JOIN auth.users u ON u.id = m.user_id
  LEFT JOIN auth.two_factors t ON t.id = m.two_factor_id AND t.enabled_at IS NOT NULL
 WHERE m.removed_at IS NULL ORDER BY m.added_at;
SQL
```

`can_enter` with `f`: "The two steps changed", above. **Somebody who is not on your list: remove them at once,** and ask for help.

## The list of the team

Kept outside the database, where the lists of closed and suspended accounts are: `person` (the `id`), the day, the last step done (`add` or `remove`), and who of us did it. No name, e-mail or phone. **A copy from before does not know who was removed.** Once a month, compare it with "Who is in the team now".

## After a restore

After the **complete** restore (`restore-after-changes.md`), with the current database readable, there is nothing to do: the team stays as it was just before it. Compare with "Who is in the team now" all the same.

**Except when it stopped with `the backup has CRECI checks`:** the database from just before it had no team, so nobody is in it now. Add each person of the list again, from step 2, after the site opens.

After the **plain** restore (`backup.md`), and after a complete one when the current database was lost, the copy may bring back somebody who was removed, or the two steps of a phone that was stolen since. **Before the site opens, and before the lists of closed and suspended accounts, take everybody out:**

```
docker exec -i "$P" psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix <<'SQL'
UPDATE auth.platform_members SET removed_at = now() WHERE removed_at IS NULL;
SQL
```

`UPDATE` with any number is right, also `0`. `relation "auth.platform_members" does not exist` is right too: the copy is from before the team, and nobody is in it. Any other `ERROR`: keep the site closed and ask for help.

After the site opens, add again each person of the list whose last step is `add`, from step 2, with the call. Until then the requests wait, and nobody loses anything by it.
