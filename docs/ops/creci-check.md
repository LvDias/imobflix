# The check of the CRECI: the daily work

For Luan and for the team. What it is and why is in `docs/product/creci-review.md`. Who is in the team: `platform-team.md`. **While `CRECI_REVIEW_ENABLED` is out of the panel, nothing of this exists:** the version of today refuses it outside development, and what it needs before is in "What holds turning it on", in that document.

The blocks of this page run in the terminal of the server. Run this one first, once in each terminal:

```
P=$(docker ps -q --filter label=com.docker.compose.service=imobflix-postgres); echo "$P" | wc -w
```

**It must show `1`.** With another number, stop and ask for help.

## Every working day

No command: it is all in the area. Nobody is told when a request arrives, so somebody opens it every day.

1. Open the site with `/equipe` at the end, and enter with the password and the code. It lasts 4 hours.
2. **"Para conferir",** from the top, which is who waits longest. In each one:
   - open the photo of the card. The person sees the day it was opened, so open only what you are going to decide now;
   - open the page of the council **by the link of the area**, never by one that the broker sent, and search the number;
   - compare the number, the state, the type, the name and the situation, and the person of the card with the one of the profile;
   - approve only with everything equal and an active registration. In doubt, do not approve: leave it, and ask another person of the team.
3. **"Conferir de novo".** The same without the card. Nobody leaves the air because we are late, so the late ones come first.
4. After a day with a refusal, a suspension or an approval of somebody who had been refused or suspended, save "The list of who is off the air", below.
5. Close the area. Take no photo of the screen, and copy nothing of a broker to a message, a note or a sheet.

**The reason goes to the broker as it is written.** In "Outro motivo" never write the name of somebody else, nor what somebody told us about them.

| What happened | What to do |
|---|---|
| The photo cannot be read | refuse with "Não conseguimos ler a foto da carteira". Only this reason takes nobody off the air |
| "Outra pessoa já foi conferida com este número" | normal in a company. In a person, compare with double care, and do not approve alone |
| It is the CRECI of somebody of the team | another person of the team decides. The system refuses the own one |
| The page of the council is off the air | leave the request there and come back later. Do not approve by the card alone |
| The state has no link in the area | enter by the official site of that council, found by you. Tell whoever keeps the system, to add the address |
| The council shows somebody already checked as not active | search the number in "Buscar uma inscrição" and suspend. The site of the broker leaves the air at once |
| Somebody complains about a broker | look at the council, by the search. Suspend only if something is wrong there, or if Luan decides so |
| Suspended or refused by mistake | there is no undo. Write to the broker, who asks again, and approve the new request on the same day |
| Approved by mistake | search the number and suspend, now |
| The broker disagrees | they write to the support. Another person of the team, and not the same, looks again |
| The area says that the two steps changed, or does not open | `platform-team.md` |
| A phone or a computer of the team was lost | `platform-team.md`, "Remove somebody", at once |

**Suspending a check is not suspending the account:** the broker goes on using the system. To close the whole account, `suspend-account.md`.

## Once a month

- Save "The list of who is off the air", below, also without a refusal or a suspension: nobody is told when a broker changes the profile.
- Compare who is in the team with the list: `platform-team.md`.
- See who of the team opened what, below. Many more cases or searches than decisions, or a search that finds nobody again and again, is a question to ask that person.
- Open the link of each council in the area and see that it still leads to the search. If not, tell whoever keeps the system, and enter by the official site meanwhile.

### Who of the team opened what

Of the last 31 days. `people` is of how many brokers, and `times` less `people` is what was opened again. A search that found nobody has a line of its own, with `nobody`.

```
docker exec -i "$P" psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix <<'SQL'
SELECT team_user_id AS team, CASE WHEN user_id IS NULL THEN 'nobody' ELSE what END AS opened,
       count(*) AS times, count(DISTINCT user_id) AS people
  FROM auth.creci_case_views WHERE occurred_at > now() - interval '31 days'
 GROUP BY 1, 2 ORDER BY 1, 2;
SQL
```

## The list of who is off the air

A copy from before does not know who was refused or suspended since, and after a restore only this list says so. It is kept outside the database, where the lists of closed and suspended accounts are. It has only ids and days, never the reason.

```
docker exec -i "$P" psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix <<'SQL'
SELECT c.user_id AS person, (c.barred_at AT TIME ZONE 'America/Sao_Paulo')::date AS since
  FROM auth.creci_checks c LEFT JOIN auth.broker_profiles p ON p.user_id = c.user_id
 WHERE c.barred_at IS NOT NULL OR (c.decision = 'approved'
       AND (c.full_name, c.professional_name, c.document_type, c.document, c.creci_number, c.creci_state, c.creci_type)
           IS DISTINCT FROM (p.full_name, p.professional_name, p.document_type, p.document, p.creci_number, p.creci_state, p.creci_type))
 ORDER BY c.barred_at, c.user_id;
SQL
```

Write the day and put the whole answer in the place of the one before: it is always complete. `(0 rows)` means that nobody is. An `ERROR` said nothing: keep the former list and ask for help.

**An empty `since` is not an error:** nobody refused nor suspended this person. They were approved, and changed one of the checked data afterwards, which takes them off the air until a new check. Keep the line with the empty day. It is the same list that "A CRECI is barred", in `restore-after-changes.md`, makes.

## Before a list of accounts becomes `*`

`BROKER_SITES_WORKSPACES`, and later `CATALOGUE_WORKSPACES`, have the accounts chosen by hand. Changing one of them to `*` lets in every individual account whose owner is checked, and nobody else. **With `CRECI_REVIEW_ENABLED` out of the panel, `*` stops the API and the site goes down.** For each list, in this order:

1. The review is on, and `CRECI_REVIEW_WORKSPACES` has every account of the list. **Before `BROKER_SITES_WORKSPACES` becomes `*`, `CRECI_REVIEW_WORKSPACES` has to be `*` too:** with `*`, every individual account gets "Meu site", and one out of the review would be told that the check is missing with nowhere to ask for it. **Listing an agency opens the block to every broker in it, also to whoever enters later:** list individual accounts, unless the whole agency is wanted.
2. Ask each broker of the list to ask for the check, in the profile, and check each one.
3. Copy the value of the variable to the first line, from the panel or, if it is not there, from `deploy/compose.prod.yml` of the version on the air, and run everything:

   ```
   ACCOUNTS='<id>,<id>'
   docker exec -i "$P" psql -v ON_ERROR_STOP=1 -v accounts="$ACCOUNTS" -U imobflix -d imobflix <<'SQL'
   WITH listed AS (
       SELECT DISTINCT trim(id)::uuid AS account FROM unnest(string_to_array(:'accounts', ',')) AS id
   ), seen AS (
       SELECT l.account, CASE
           WHEN m.user_id IS NULL THEN 'not an open individual account'
           WHEN c.barred_at IS NOT NULL THEN 'off the air'
           WHEN c.decision IS DISTINCT FROM 'approved' OR c.asked_at IS NOT NULL THEN 'NOT CHECKED'
           WHEN (c.full_name, c.professional_name, c.document_type, c.document, c.creci_number, c.creci_state, c.creci_type)
                IS DISTINCT FROM (p.full_name, p.professional_name, p.document_type, p.document, p.creci_number, p.creci_state, p.creci_type)
                THEN 'off the air'
           ELSE 'checked' END AS situation
         FROM listed l
         LEFT JOIN auth.workspaces w ON w.id = l.account AND w.kind = 'individual' AND w.deleted_at IS NULL
         LEFT JOIN auth.members m ON m.workspace_id = w.id AND m.role = 'owner' AND m.deleted_at IS NULL
         LEFT JOIN auth.creci_checks c ON c.user_id = m.user_id
         LEFT JOIN auth.broker_profiles p ON p.user_id = m.user_id
   )
   SELECT situation, count(*) AS accounts, string_agg(account::text, ', ' ORDER BY account) AS which FROM seen GROUP BY 1 ORDER BY 1;
   SQL
   ```

4. **Only when there is no line `NOT CHECKED`,** change the value to `*` in the panel and press **Deploy**. With one, those accounts would leave the air: wait for their check, or tell them first.

| Line | What it means |
|---|---|
| `checked` | goes on as it is |
| `NOT CHECKED` | never asked, waits, or was refused only for the photo. Leaves the air with `*` |
| `off the air` | refused, suspended, or changed the data after the approval. Already out today, and stays out |
| `not an open individual account` | an agency, or an account closed. `*` does not serve them: ask for help if they should be there |

The sum has to be the number of ids of the variable. **To go back,** put the ids again and press **Deploy**. Who is off the air stays out.

**If the API does not start after the change,** the site is down: put the former value back, press **Deploy**, and ask for help.

## After a restore

After the **complete** restore (`restore-after-changes.md`), with the current database readable, there is nothing to do: the checks stay as they were just before it. If it stops because of a CRECI, "A CRECI is barred", in that guide, has the way out.

**Except when it stopped with `the backup has CRECI checks`:** the way out erases every check. Who had one asks again. The accounts that you took out of `BROKER_SITES_WORKSPACES` there only go back to it after a new approval, and nobody is in the team until you add them again (`platform-team.md`, "After a restore").

After the **plain** restore (`backup.md`), and after a complete one when the current database was lost, somebody who was suspended may be approved again. **Before the site opens:**

1. Get the ids. If the database that was put aside still answers, run the block of "The list of who is off the air" with `-d imobflix_before` in the place of `-d imobflix`, and use its answer, which is newer. If it does not, use the list kept outside.
2. Fill in the first two lines and copy everything. In `OFF`, the ids separated by commas, or nothing between the quotes when nobody is. In `TEAM`, the `id` of whoever of the team is doing this, from the list of the team:

   ```
   OFF='<id>,<id>'
   TEAM='<id>'
   docker exec -i "$P" psql -q -v ON_ERROR_STOP=1 -v people="$OFF" -v team="$TEAM" -U imobflix -d imobflix <<'SQL'
   BEGIN;
   SET LOCAL lock_timeout = '10s';
   CREATE TEMP TABLE asked ON COMMIT DROP AS
   SELECT DISTINCT trim(id)::uuid AS person, :'team'::uuid AS team
     FROM unnest(string_to_array(:'people', ',')) AS id WHERE trim(id) <> '';
   DO $$ DECLARE
       told CONSTANT text := 'Precisamos conferir o seu CRECI de novo. Peça a conferência no seu perfil.';
       today CONSTANT date := (now() AT TIME ZONE 'America/Sao_Paulo')::date;
   BEGIN
       IF EXISTS (SELECT 1 FROM asked WHERE person = team) THEN
           RAISE EXCEPTION 'nothing changed: nobody decides on their own CRECI, use the id of another person of the team';
       END IF;
       -- What the council said since the copy is not in it.
       UPDATE auth.creci_checks SET check_again_on = today, version = version + 1, updated_at = now()
        WHERE decision = 'approved' AND check_again_on <> today;
       WITH held AS (
           UPDATE auth.creci_checks c SET decision = 'suspended', reason = 'other', message = told, source = NULL,
                  check_again_on = NULL, decided_at = now(), decided_by_user_id = a.team, barred_at = now(),
                  asked_at = NULL, card_workspace_id = NULL, card_key = NULL, version = c.version + 1, updated_at = now()
             FROM asked a WHERE c.user_id = a.person AND c.barred_at IS NULL
           RETURNING c.user_id, c.creci_number, c.creci_state, a.team
       ), written AS (
           -- Asked for the first time after the copy, so the copy has no row of them.
           INSERT INTO auth.creci_checks (user_id, full_name, professional_name, document_type, document, creci_number, creci_state,
                  creci_type, decision, reason, message, decided_at, decided_by_user_id, barred_at, version, created_at, updated_at)
           SELECT p.user_id, p.full_name, p.professional_name, p.document_type, p.document, p.creci_number, p.creci_state,
                  p.creci_type, 'suspended', 'other', told, now(), a.team, now(), 1, now(), now()
             FROM asked a JOIN auth.broker_profiles p ON p.user_id = a.person
            WHERE num_nulls(p.full_name, p.professional_name, p.document, p.creci_number, p.creci_state, p.creci_type) = 0
              AND p.creci_type <> 'intern' AND NOT EXISTS (SELECT 1 FROM auth.creci_checks c WHERE c.user_id = a.person)
           RETURNING user_id, creci_number, creci_state, decided_by_user_id
       )
       -- No session of the area did it.
       INSERT INTO auth.creci_check_events (id, user_id, team_user_id, event, creci_number, creci_state, reason, message, session_id, occurred_at)
       SELECT uuidv7(), user_id, team, 'suspended', creci_number, creci_state, 'other', told, '00000000-0000-0000-0000-000000000000'::uuid, now()
         FROM (SELECT * FROM held UNION ALL SELECT * FROM written) AS changed;
   END $$;
   SELECT CASE WHEN c.barred_at IS NOT NULL THEN 'off the air'
               WHEN u.id IS NULL THEN 'signed up after the copy, nothing to do'
               ELSE 'TAKE THE ACCOUNT OUT OF THE LISTS' END AS situation, a.person
     FROM asked a LEFT JOIN auth.users u ON u.id = a.person LEFT JOIN auth.creci_checks c ON c.user_id = a.person ORDER BY 1, 2;
   COMMIT;
   \echo APPLIED
   SQL
   ```

3. **It worked if it ends with `APPLIED`.** Then each id is there with its situation. It may be run again, and changes nothing twice.

| It says | What to do |
|---|---|
| `off the air` | done. They ask again, and come back when somebody approves |
| `signed up after the copy, nothing to do` | done. The sign-up was lost, and the site with it |
| `TAKE THE ACCOUNT OUT OF THE LISTS` | the copy has not enough data to hold them. Item 4 |
| `relation "auth.creci_checks" does not exist` | the copy is from before the checks: item 4, for **every** id of the list |
| `nobody decides on their own CRECI` | put in `TEAM` the `id` of another person of the team |
| any other `ERROR`, or no `APPLIED` | nothing changed. Run it again once; if it repeats, keep the site closed and ask for help |

4. Only for the ids that the table sends here. Take the account of each one out of `BROKER_SITES_WORKSPACES`, before the Deploy that opens the site: write in the panel every account that stays, because that value takes the place of the list of the version. **If nobody stays, set `BROKER_SITES_ENABLED` to `false`:** an empty list brings the one of the version back. **If that variable is `*`, there is nothing to take out:** it only lets in who has an approved check, and these have none. Otherwise, this finds them:

   ```
   PEOPLE='<id>,<id>'
   docker exec -i "$P" psql -v ON_ERROR_STOP=1 -v people="$PEOPLE" -U imobflix -d imobflix <<'SQL'
   SELECT m.user_id AS person, m.workspace_id AS account FROM auth.members m
    WHERE m.role = 'owner' AND m.user_id IN (SELECT trim(id)::uuid FROM unnest(string_to_array(:'people', ',')) AS id);
   SQL
   ```

   They go back to the variable only after a new approval.

Everybody who was approved is in "Conferir de novo" today, because the copy does not know what the council said since. Nobody leaves the air by it. Who was approved **after** the copy asks again.
