# Next deploy

For Luan, in the order to run. Part 1 updates the environment that is on the air, whatever its version. Part 2 is for when real data comes in. The details of each step are in `deploy.md`.

**Before anything else, write down the commit that is on the air:** in EasyPanel, the Compose service, the Git source and its last deploy. **Never go back to a commit without `postgres-data-3` in its `deploy/compose.prod.yml`:** it would connect the volumes of the test again (`deploy.md`, section 7). This page covers updating from three: `22e0d4ad`, the `main` before this version, `343ee25b`, and `07fa991c`, from the branch `deploy/varias-contas`.

**This version starts empty.** From any commit without `postgres-data-3` in its `deploy/compose.prod.yml`, the three above included, the Deploy shows no account, customer or file of before: they stay on the server, out of sight. It is the start before real data: do part 2, and not part 1. Part 1 is for updating a site that already has `postgres-data-3`.

**Without a backup there is no way back.** Once `imobflix-migrate` applies the new migrations, the previous version refuses the database. With real data the backup of part 1 is mandatory. With only test data, whoever deploys may skip it, knowing that then the only way out is a new version.

**Before pressing Deploy, `SIGN_UP_OPEN` has to be in EasyPanel,** with `true` or `false`: row "Sign-ups", below. Without it the Deploy stops.

Deploy the latest `main`, with its CI green. The API and the screens go out together, from the same commit. Keep automatic deploy off, if EasyPanel offers it.

`<project>` below is the name EasyPanel gave to the Compose project. Find it on the server and write it down:

```
docker ps --format '{{.Names}}  {{.Label "com.docker.compose.project"}}' | grep imobflix
```

`<postgres container>` is always the one of the service `imobflix-postgres`. The other Postgres, of `imobflix-evolution-postgres`, belongs to the WhatsApp: no step here uses it.

## What changes

Compared with `343ee25b`. From `22e0d4ad` it is the same, with fewer migrations: how many is in that row. What starts with **From `07fa991c`** is only for when that is the commit you wrote down. From an older version there is more: read the PRs in between.

| Subject | What to do |
|---|---|
| Variables | None renamed. **One has to be there before the Deploy: `SIGN_UP_OPEN`,** row "Sign-ups". **Every other new one stays out: the row "What stays off" has the list.** The others that are not in EasyPanel today stay out too: each has a default (`deploy.md`, section 2). Only with Luan's GO to turn Imóveis on in this deploy: `PROPERTIES_ENABLED=true`, `API_MEMORY_LIMIT=3g` and `PROPERTY_PHOTOS_TOTAL_GB=5`, all in the same change, after "Before turning on the photos of properties" (`deploy.md`). It turns on Locação, the rental contract inside each property, too: there is no variable for only one of them |
| Memory | The same limits. **From `07fa991c`:** the API, the site and Caddy have a limit from now on. In both cases **the server must have room for them:** step 6 of part 1 |
| Sign-ups | **`SIGN_UP_OPEN` is mandatory from this version on.** `true`: anyone who finds the site can create an account. `false`: only whoever opens an invitation sent to that same e-mail can. Luan decides which one, and it is set before pressing **Deploy**. Without it, or with its name misspelled, the Deploy stops and says `required variable SIGN_UP_OPEN is missing a value`: what to do is in `deploy.md`, section 6. Write exactly `true` or `false`: with any other value the API does not start, and the site stays down |
| Service names | `imobflix-<name>`, the same as in both. Only a version from before #42 has others: step 5 of part 1 |
| Migrations | 38, in four modules: the dashboards that each person arranges (1), customers (20: the requests about customers of a broker who left, the files lost in a departure, what keeps a follow-up or a contact from being saved twice, the development linked to a deal, the stage that the captor of a property reads, the notices to that captor, what leaves of the properties with a customer to be erased, the request that waits to confirm it again, the same for a customer who left, the files of an account erased whole, what keeps a deal from being registered twice, and the day a deal is lost), properties (13: the files, the signed authorizations, the rentals, the developments, their images, the months of the rentals, whose each property of an agency is, the change of who looks after it, the requests to change its side, the properties that leave with a broker, the copy they take, what the page of an arrival says, and the files lost on the way) and the person (4: the e-mails of a departure, the account closed at the request of its owner, the account that Imobflix suspended, and the invitation only to create an account). **From `22e0d4ad`:** only 25 of these 38: the dashboards (1), the person (4), customers (9: the development linked to a deal, the stage that the captor reads, the notices to that captor, what leaves with a customer to be erased, the request that waits to confirm it again, the same for a customer who left, the files of an account erased whole, what keeps a deal from being registered twice, and the day a deal is lost) and properties (11: all but the files and the signed authorizations). **From `07fa991c`:** 76, these 38 and 38 more, in four modules: the chat (8), the person (4: the terms each one accepted, was told of or dismissed, and "Baixar meus dados"), customers (21: what holds a deal, requests to change who brought a customer, requests to erase, their notices, the privacy notice of the site forms, the property linked to a deal, and the departure of a broker, with what is held, the package and the arrival) and properties (5: the property, its owners, the registry number, what an erasure leaves, and the photos). They change no existing data, except that each stage of the board gains the simple one that a captor reads. `imobflix-migrate` applies them alone, also with everything off. **From then on, a commit that lacks any of them refuses the database:** "If the new version started and does not work", below |
| What stays off | **This is the only list. Before pressing Deploy, see that none of these is in EasyPanel.** What each one does, and what it needs before it is turned on, is in `deploy.md`, section 2.<br>Imóveis and Locação: `PROPERTIES_ENABLED`, unless it is turned on as in "Variables".<br>Empreendimentos: `DEVELOPMENTS_ENABLED`, also when Imóveis is on.<br>The months of the rentals: `RENTAL_MONTHS_ENABLED`, also when Imóveis is on.<br>Agencies: `AGENCY_CREATION_ENABLED`, and their Imóveis, `AGENCY_PROPERTIES_ENABLED`: with `true` in this one the API does not start.<br>The departure of a broker: `DEPARTURES_ENABLED`, its copy and arrival, `DEPARTURE_PACKAGES_ENABLED`, and the terms that erase, `DEPARTURE_WAIT_TERM_ENABLED` and `DEPARTURE_ORIGINALS_TERM_ENABLED`: with `true` in either of these two the API does not start.<br>New terms: `TERMS_VERSIONS`. The site has only the text of version 0.1, and nobody could sign up under another.<br>Erasing the record of sign-ins: `PERSON_EVENT_RETENTION_DAYS`.<br>The chat: `ANTHROPIC_API_KEY` and the five `ASSISTANT_…` |
| What comes on | **From `07fa991c`:** "Baixar meus dados", in Configurações → Segurança, which has no variable. Check 12 of step 8. **From any of the three:** about 10 minutes after the deploy, `ALERT_EMAIL` may receive "A fila de eventos está parada" ("A fila de eventos está parada" in the versions before that subject changed), and again once a day. It is about an event that had already stopped, and that nothing counted before. The site goes on working: follow `gateways.md` |
| Volumes | **From a commit without `postgres-data-3`:** two new ones, which start empty, `postgres-data-3` and `rustfs-data-3`. The ones of the test, `postgres-data-2` and `rustfs-data-2`, stay on the server as they are. The two of the WhatsApp are the same, `evolution-postgres-data-2` and `evolution-instances-2`. **From a commit before `343ee25b`, such as `07fa991c`:** these two are new and empty too, and the Deploy creates the WhatsApp instance again. The former ones (`postgres-data`, `rustfs-data`, `evolution-postgres-data` and `evolution-instances`) also stay as they are. **Do not remove any of them** unless the owner asks for it: what is in them may have no other copy |
| Containers | Only `imobflix-migrate`, `imobflix-api`, `imobflix-web` and `imobflix-caddy`, whose Caddyfile changed, are created again. `imobflix-evolution-instance` is new: it finds the WhatsApp instance or creates it, and stops. The volumes and the data stay. **From `07fa991c`: all of them, once**, because the limit of the logs changed, the one of the WhatsApp (Evolution) included, and so did the volumes. Both Postgres also start with `init: true` from then on |
| Time down | About 1 second, and a few more while Caddy, the last one, is created again: these were not measured. **From `07fa991c`:** about 30 seconds. In both cases up to some 3 minutes if a table is busy. The times are from the rehearsals, with little data and the images ready: the API was out for 1.1 to 1.2 seconds, the pages for 0.6 to 0.8, and the whole update took about 8. EasyPanel builds the images first, for some minutes, which was not rehearsed there. In the first seconds an error 500 may show up: the old API is still up and the database is not |
| Jobs | Inside the API, nothing to schedule: cleanups, and the charge reminder e-mails, which go out through Resend |
| Site forms | `POST /api/public/lead-forms/<key>/leads` is public, on the same domain. CORS is answered by the API, only to the sites listed in each form: do not add CORS in EasyPanel |
| Forms that already exist | **From `07fa991c`:** they go on receiving, but **without the privacy notice**, until someone includes it and pastes the code in the site again: step 9 of part 1 |
| Upload | **From `07fa991c`:** Caddy now accepts 21 MB, for files of up to 20 MB, and gives 150 seconds for one to arrive. If another proxy in front has a limit, it must be at least that |
| Free disk | From this version on, no file can be sent while the disk has less than 20% free: photos of the profile, files of customers and statements too. Everything else goes on, and the file of a request to erase a customer still enters until 10% are free. `ALERT_EMAIL` is told once a day from 25% free down |
| Site | **From `07fa991c`:** the pages answer only GET and HEAD. A form sent before its page was ready opens the same page again, and any other method gets 405; the API stays as it was |

**Turn the chat on (`ANTHROPIC_API_KEY` and the five `ASSISTANT_…`) only in a deploy after this one**, once the new version is on the air and checked.

**Before turning the chat on,** ask one question through the public address and see the lines arrive one by one: a proxy in front of Caddy must neither hold `application/x-ndjson` until the end nor close a response that stays silent for 60 seconds.

## 1. Update what is on the air

**With only test data, updating from `22e0d4ad`, the deploy can go without commands on the server:** no backup, no count of the accounts in step 2, and nothing of steps 5 to 7 but closing the site for everybody and pressing **Deploy**. The risk: if the server has no room, or a volume has two containers, it is only seen after the deploy, and without a copy the test data may be lost. If somebody from outside may have signed up or sent a form, it is not only test data. With real data, every step counts.

1. Write down the commit that is on the air (top of this page), and `<project>`.
2. **Back up.** The version on the air may not have `deploy/backup.sh`, and `07fa991c` does not: take the file from the commit you are about to deploy, with step 2 of "Turn it on", in `backup.md`. If the backup was never turned on, do steps 1 to 6 of that section, which start by choosing the storage. Step 6 is the e-mail that tells when a backup fails: create its key before step 3, which asks for it. If the backup is already on, run `./backup.sh`. Go on only after `backup finished`, and write down the ID of this copy, from `./backup.sh snapshots`.

   Only with nothing but test data may this step be skipped. Without a copy, if the new version fails and cannot be fixed, everything is lost: accounts, customers, finance, files and the WhatsApp connection. Before the first real customer, the backup is mandatory.

   **Before skipping it, count the accounts of people,** because the sign-ups of the version on the air may be open:

   ```
   docker exec <postgres container> psql -U imobflix -d imobflix -At -c "SELECT count(*) FROM auth.users"
   ```

   The number must be the one of the accounts that the owner created. If it is larger, somebody from outside signed up, and the copy cannot be skipped. The same if somebody from outside sent a form of a site. This counts the forms sent, in every account:

   ```
   docker exec <postgres container> psql -U imobflix -d imobflix -At -c "SELECT count(*) FROM customers.lead_submissions"
   ```

   With `0`, nobody sent one. With any other number, see who they are in **Clientes**, with the filter **Origem** on **Site**, in each account that has a form: unless every one is a test of the owner, the copy cannot be skipped.
3. In EasyPanel, the Compose service → Git source: the branch is `main`. Change it if it is another one. Set `SIGN_UP_OPEN` now, to `true` or `false` (table above), and read its name again.

   **`SIGN_UP_OPEN=false` with an empty database locks everybody out, the owner included:** nobody has a login, and only who has one can invite. The database starts empty when updating from a commit without `postgres-data-3` ("Volumes", above), which is part 2. Then deploy with `SIGN_UP_OPEN=true`, create the owner's account in `/cadastro` right away, confirm the e-mail and the phone, and only then set `SIGN_UP_OPEN=false` and deploy again. Until that second deploy anyone can sign up: after it, see who did, as in step 6 of part 2.
4. Domains: `app.example.com` → `imobflix-caddy`, port 80; `files.example.com` → `imobflix-caddy`, port 9000.
5. **If the version on the air is from before #42, or was put there by going back, first do check 8 of section 4 of `deploy.md`,** even when the list below looks right. Then, on the server, list only the containers of this project:

   ```
   docker ps --filter label=com.docker.compose.project=<project> --format '{{.Names}}  {{.Label "com.docker.compose.service"}}'
   ```

   The second column, the name of the service, must start with `imobflix-` on every line, as in `<project>-imobflix-api-1  imobflix-api`. The first one starts with `<project>`: that is normal. If a service does not, it is from before #42. **If the container is on one of the four former volumes, the ones without a number, leave it and ask for help. With two containers on a volume of Postgres, stop nothing and ask for help.** Never stop a Postgres here. Any other one: stop it with `docker stop <name>`, and repeat the command until every service starts with `imobflix-`, except the ones you left. Two Postgres on the same volume can corrupt the database.
6. **The memory of the server.** Do "Memory of the server", in `deploy.md`. If `room` is below the sum, do not press Deploy: ask for help.
7. **Deploy.** From `343ee25b` or `22e0d4ad`, start at "Two more conditions", below: they already have the rule that this question checks. **From `07fa991c`, first one question to the database.** Copy and paste, with only the name of the container changed:

   ```
   docker exec <postgres container> psql -U imobflix -d imobflix -At -c "SELECT CASE WHEN to_regclass('customers.departure_deals') IS NULL THEN '0' ELSE (xpath('//n/text()', query_to_xml('SELECT count(*) AS n FROM customers.departure_deals WHERE status = ''held'' AND held_until IS NULL', false, false, '')))[1]::text END"
   ```

   **It must answer `0`.** It counts the deals held after a broker left that have no term: one of the migrations that `07fa991c` does not have refuses them. It also answers `0` when the version on the air does not have that table yet. **With any other number, or an `ERROR`, do not press Deploy: stop and ask for help.** The site goes on working as it is.

   **Two more conditions.** The backup of step 2, if it was not skipped, has **finished**: never deploy while the database is being copied. And nobody is using the site. In both cases a migration may find a table busy, which keeps the site down for longer or stops the update.

   **After a backup, wait for the storage of the files.** The backup pauses it, and for some seconds after `backup finished` Docker may still call it `unhealthy`: a Deploy then stops, because the API waits for it. This must answer `healthy`. If it does not, repeat it every few seconds. After one minute without `healthy`, do not press Deploy: ask for help. The `backup.sh` of this version already waits for it before `backup finished`, but the copy on the server may be an older one: look all the same.

   ```
   docker inspect -f '{{.State.Health.Status}}' <rustfs container>
   ```

   If a Deploy already stopped with `imobflix-rustfs` as `unhealthy`, wait for `healthy` in the same way and press **Deploy** again.

   Then press **Deploy**. After the images are built, the site is down for a few seconds, or about 30 from `07fa991c`, or up to some 3 minutes if a table is busy: the update tries again by itself for up to 2 minutes, with the site down, and the log shows one line for each attempt. **While the log shows `attempt N: a table is busy`, nobody presses Deploy again.** `imobflix-migrate` and `imobflix-rustfs-key` stop with exit code 0: that is normal.
8. Check, in this order:
   0. **First, check 6 of section 4 of `deploy.md`:** the API sees the real address of each visitor, tried from two networks. **If it fails, fix it before any real customer.** Repeat it after every update of EasyPanel.
   1. **One container for each volume:** check 8 of section 4 of `deploy.md`, only in the cases that it names. Then, Postgres came back whole. The first command answers `docker-init`, and the second shows nothing:

      ```
      docker exec <postgres container> cat /proc/1/comm
      docker logs <postgres container> 2>&1 | grep -E 'untracked child|not properly shut down'
      ```

      If the first one answers `postgres`, the container was not created again: press **Deploy** once more. The data itself is checked by signing in with the old account, below.
   2. `curl -s -o /dev/null -w '%{http_code}\n' https://app.example.com/api/health` answers 200, and the rest of section 4 of `deploy.md` passes, where checks 1 to 3 are a button on GitHub. With sign-ups closed, do its item 5 from an invitation: invite an e-mail of yours and sign up with it.
   3. `curl -s -o /dev/null -w '%{http_code}\n' -X POST https://app.example.com/entrar` answers 303, and the same with `-X PUT` answers 405.
   4. Reload any tab that was open. A tab from `07fa991c` goes on saving as it was, and loads the new version by itself when it goes to another page. One from a version before the active account says "Atualize a página para continuar." when saving.
   5. Sign in with the account that already existed.
   6. **Clientes**: create an invented customer, and open it.
   7. **Financeiro**: create an entry, and see it in the list.
   8. **Configurações → Formulários do site**: create a form for a site of yours, paste the code in a page of that site, and send it. The person appears in **Clientes**.
   9. In that customer, attach a file of more than 11 MB and less than 20 MB, and open it.
   10. What must be off is off: **Criar imobiliária** does not show in the menu of the account, **Imóveis** is not in the menu and `/imoveis` says "Página não encontrada" (read the page: its code is 200, not 404), and there is no **Ajuda com IA**, the chat with Claude. If Imóveis was turned on, check this instead of its absence: in an individual account, create an invented property, send a photo and wait until it opens, and register an invented rental in **Locação**. **Empreendimentos** does not show there, unless it was turned on too.
   11. In a private window, `/cadastro` is open or closed, as decided in step 3. And the log says what counts: "After every Deploy, read what counts", in `deploy.md`, section 3.
   12. **Configurações → Segurança**, with a test account: **Baixar meus dados** downloads the file, and the e-mail about it arrives.
9. **Site forms from before the notice. From `07fa991c`;** from the other two, only if some form still shows the button below. In **Configurações → Formulários do site**, each one shows **Incluir o aviso de privacidade**. Press it, confirm, and paste the new code in the site, in the place of the old one. The old code goes on receiving meanwhile, without the notice. Each account does this for its own forms: tell the owners.
10. If the Evolution instance was created before #42, its webhook still points to the old name `api`. Sending works, but the delivery status does not reach the log. Save as `webhook.json` the `webhook` part of the body in section 1.4 of `docs/product/research/phase-1-evolution-resend.md`, in the form `{"webhook": {…}}`, with `http://imobflix-api:8080/api/webhooks/evolution` as the `url` and `EVOLUTION_WEBHOOK_KEY` as the `jwt_key`. `<instance>` is the value of `EVOLUTION_INSTANCE`. Run this and delete the file, which holds a key:

   ```
   docker exec -i <evolution container> sh -c 'wget -q -O - --header "apikey: $AUTHENTICATION_API_KEY" --header "Content-Type: application/json" --post-data "$(cat)" http://localhost:8080/webhook/set/<instance>' < webhook.json
   ```

**If `imobflix-migrate` fails, the site stays down until a new deploy works.** The old API was already stopped, and the new one never starts. **Do not go back to the previous code:** it refuses the database, with `was previously applied but is missing in the resolved migrations` in the log (`VersionMissing` in the code), because the migrations before the one that failed stay applied. The one that failed changes nothing, and no data is lost. Read its log, `docker logs <migrate container>`:

- **`attempt N: a table is busy`, and still running:** wait. It tries again by itself for up to 2 minutes. Do not press **Deploy**.
- **Stopped with `lock timeout`:** the table stayed busy. Only now press **Deploy** again, on the same version. It is not known whether EasyPanel cuts a service that takes 2 minutes: if it does, treat it as stopped with an error.
- **Any other error:** do not try again. Save the log and ask for help.

Rehearsed on 2026-12-24 with `docker compose` and invented data. How EasyPanel does it inside was not tested.

**If the new version started and does not work:** read the log of the service that has the error, and save it before any other Deploy, which erases it (`deploy.md`, section 6). The previous version refuses the updated database, so going back needs the copy of step 2 and the commit of step 1. **If that commit has no `postgres-data-3` in its `deploy/compose.prod.yml`, do not go back to it:** fix the problem in a new version, and ask for help. Which commits need the copy, and what each one loses: "Go back to a version without Locação or Empreendimentos", in `deploy.md`, section 7. Only between versions that have it:

- **Someone already used the new version:** follow `restore-after-changes.md`, which keeps what must not go back.
- **Nobody did:** "Restore", in `backup.md`. In its step 7, before pressing **Deploy**, choose the commit of step 1 as the Git ref.
- **There is no copy:** fix it in a new version.

**If the problem is only in Imóveis or in Locação, do not go back:** turn them off, as in "Turn Imóveis and Locação off" (`deploy.md`, section 7). It needs no copy and erases nothing. If it is only in Empreendimentos, turning off `DEVELOPMENTS_ENABLED` is enough, and if it is only in the months of the rentals, `RENTAL_MONTHS_ENABLED`: same section.

## 2. Before real data

The database and the files start again from empty, in new volumes, and **nothing is destroyed:** neither the service in EasyPanel nor any volume. Do it once, while there is only test data. The WhatsApp stays connected as it is.

1. Write down `<project>` and the commit that is on the air (top of this page) before anything else.
2. **If the backup of the test is on,** which is when the server has the folder `/opt/imobflix-backup`, take it out of the way: its schedule would copy the new site into the storage of the test, with the password of the test. Its copies stay in the storage:

   ```
   rm -f /etc/cron.d/imobflix-backup &&
   mv /opt/imobflix-backup /opt/imobflix-backup-of-the-test
   ```

3. **Take the domain `app.` out,** in EasyPanel. From here on nobody opens the site, and nobody signs up before you.
4. Do the items of `pre-deploy-checklist.md` that can be done before the Deploy.
5. **The new version, with new secrets, in the same service.**
   - **First, see that the PR of the new volumes is in `main`:** in GitHub, `deploy/compose.prod.yml` has `postgres-data-3`. Without it, the new passwords do not open the database of the test, and the site stays down.
   - Generate again, one by one, as section 2 of `deploy.md` says, and do not reuse the ones of the test: `POSTGRES_PASSWORD`, `POSTGRES_OWNER_PASSWORD`, `POSTGRES_APP_PASSWORD`, `RUSTFS_SECRET_KEY`, `S3_SECRET_KEY`, `AUTH_HMAC_KEY`, `AUTH_ENCRYPTION_KEY` and `AUTH_JWT_KEY`. Choose other names for `RUSTFS_ACCESS_KEY` and `S3_ACCESS_KEY`. Nothing warns about one that stayed the same: go through the list twice.
   - Create a new `RESEND_API_KEY` in the panel of Resend, and delete the one of the test there after step 6.
   - Write `POSTGRES_BACKUP_PASSWORD`, a new secret, even with the backup service off: only an empty database creates its role, and it cannot be added later from the panel.
   - **If the backup service is filled in** (the variables that start with `BACKUP_`), turn it off before this Deploy ("To turn it off", in `deploy.md`). When it is turned on again, everything in it is new: the bucket, `BACKUP_PASSWORD`, `BACKUP_KEY_ID`, `BACKUP_KEY_SECRET`, `BACKUP_FILES_SECRET` and `BACKUP_RESEND_KEY`. With the ones of the test, the copies of both would be together.
   - **Do not change the ones of the WhatsApp:** `EVOLUTION_POSTGRES_PASSWORD`, `EVOLUTION_GLOBAL_API_KEY`, `EVOLUTION_META_WEBHOOK_TOKEN`, `EVOLUTION_WEBHOOK_KEY`, `EVOLUTION_API_KEY` and `EVOLUTION_INSTANCE`. Its database keeps some of them, and with others the codes would stop. If one of them was ever shown to somebody, or if the number will be another, stop and ask for help before this step.
   - Set `SIGN_UP_OPEN=true`, even to have the sign-ups closed later: the database is empty, and closed it would lock you out too.
   - Everything else stays as it is.

   Press **Deploy** and wait until the log of `imobflix-evolution-instance` says `WhatsApp instance ready: it was there` (`deploy.md`, section 3). If the site had none yet, or came from a commit before `343ee25b`, it says `created now`.
6. **Your account, and then close the sign-ups.** Do it without a pause, because from the domain until the second Deploy anyone can sign up.
   1. Create the domain `app.` again (`deploy.md`, section 2).
   2. Create your account in `/cadastro` right away, and confirm the e-mail and the phone. If a code does not arrive, take the domain out before looking for the cause.
   3. Change it to `SIGN_UP_OPEN=false` and press **Deploy**. Then open `/cadastro` in a private window: it has to say "O cadastro está fechado no momento". If the form shows up, the value is still `true` or the Deploy did not end: check both. It is the line `SIGN_UP_OPEN` itself that has to say `false`: another one next to it, with the name misspelled, is ignored.
   4. Only now see how many signed up. Before that Deploy somebody could still enter after you looked. Sign in once, to see that your account is there, and read `people_ready` and `people_unfinished` in the line `settings in force` of the log of the API that this last Deploy started. The numbers are the ones of the moment when it started:

      | `people_ready` | `people_unfinished` | What to do |
      |---|---|---|
      | 1 | 0 | only you are in: go on |
      | 1 | 1 or more | somebody started and can still finish: see who, with the command below |
      | 2 or more | any | somebody else is in, and the site stays on the air: see who, with the command below |
      | 0, or missing | any | your sign-up did not end, or the database did not answer. Put nothing real in, and ask for help |

      ```
      docker exec <postgres container> psql -U imobflix -d imobflix -At -c "SELECT email, created_at, phone_verified_at IS NOT NULL FROM auth.users ORDER BY created_at"
      ```

      One line for each person. Yours has `t` at the end; `f` is who did not confirm the phone, and can still finish. **If there is an e-mail that is not yours, the site stays on the air:** that person sees nothing of yours, and the sign-ups are already closed.
      - Write down the e-mail and the time, and the owner says whether they know the person.
      - If they do not, suspend that account **before the first real customer** (`suspend-account.md`), and do not erase it: a suspension can be lifted, and keeps what was done there. Until then, whoever has an account can invite others to create theirs, also with the sign-ups closed. Without an account yet there is nothing to suspend: look again on the day before the first real customer.
      - **Only one case stops everything:** an e-mail that you do not know inside your own account, in **Configurações → Membros**. Put nothing real in, take the domain `app.` out and ask for help.

   5. If `TERMS_VERSIONS` is in EasyPanel, see that it is on: in the line `settings in force` of the log of the API ("After every Deploy, read what counts", in `deploy.md`, section 3), `terms` has the number and the day of each version, also before that day. `/termos` alone proves nothing before the day, because it announces the version with or without the variable. If `terms` says `none`, write the variable again and deploy.

   If you closed the sign-ups before having an account, change it back to `SIGN_UP_OPEN=true`, deploy and go back to item 2.
7. Do sections 4 and 5 of `deploy.md`; checks 1 to 3 are a button on GitHub, with no command. The real sign-up that check 5 asks for is the one you just made.
8. Turn on the daily backup ("Turn it on", in `backup.md`), with a bucket and a `RESTIC_PASSWORD` that the test never used. The one of the EasyPanel panel is not known to cover a Compose service. **You need a storage outside the server: choose it before this step.**
9. The next day, see that the copy of the night is there, prove the key, and restore the copy on another machine ("Prove the key" and "Test a backup", in `backup.md`). **Put real data in only after it passes and the whole checklist is done.**

From then on, every update starts with a backup.

**The data of the test is still on the server,** in `postgres-data-2` and `rustfs-data-2`, with the name and the phone of whoever tested. It stays until somebody with a terminal takes it out, with the yes of the owner and only after step 9. List the volumes:

```
docker volume ls --filter label=com.docker.compose.project=<project>
```

Remove only those two, each with `<project>_` before it, one by one, with `docker volume rm <name>`. **`evolution-postgres-data-2` and `evolution-instances-2` end in `-2` too, and are in use: leave them.** The four without a number stay too, unless the owner asks for them. If the answer is `volume is in use`, stop and ask for help: force nothing.
