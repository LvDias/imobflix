# Next deploy

For Luan, in the order to run. Part 1 updates the **test environment** published on 22/12/2026 from the branch of #42. Part 2 is for when real data comes in. The details of each step are in `deploy.md`.

Deploy the latest `main`, with its CI green. The API and the screens go out together, from the same commit. Keep automatic deploy off, if EasyPanel offers it.

`<project>` below is the name EasyPanel gave to the Compose project. Find it on the server and write it down:

```
docker ps --format '{{.Names}}  {{.Label "com.docker.compose.project"}}' | grep imobflix
```

## What changed since 22/12

| Subject | What to do |
|---|---|
| Variables | None to add, none renamed. Leave `AGENCY_CREATION_ENABLED` out, so that agencies stay off, `SIGN_UP_OPEN` too, unless new sign-ups should start closed (`false`), `TERMS_VERSIONS`, so that nobody is asked to accept new terms and because the site has only the text of version 0.1, and nobody could sign up under another, `PROPERTIES_ENABLED`, so that Imóveis stays off, `PERSON_EVENT_RETENTION_DAYS` too, so that nothing is erased, `ANTHROPIC_API_KEY` and the five `ASSISTANT_…`, so that the chat stays off, and the six `FILE_UPLOAD*` and the three `PROPERTY_PHOTOS_*`, which have defaults (`deploy.md`, section 2) |
| Service names | Already `imobflix-<name>` in the branch of #42 |
| Migrations | Customers, finance, the active account in the sessions, the kind of each account (the existing ones become individual), the record of each person, the rule of an agency, with its deadline and who accepted it, and the versions of the terms each one accepted, was told of or dismissed. They only add. `imobflix-migrate` applies them alone |
| Volumes | The same four |
| Postgres | Both containers (Imobflix and Evolution) are created again, once, because they now start with `init: true`. The volumes and the data stay, and the site is down for a moment |
| Jobs | Inside the API, nothing to schedule: cleanups, and the charge reminder e-mails, which go out through Resend |
| Site forms | `POST /api/public/lead-forms/<key>/leads` is public, on the same domain. CORS is answered by the API, only to the sites listed in each form: do not add CORS in EasyPanel |
| Notice in the site form | Publish only a commit that has both the API and the screen of L1 (`docs/delivery/decisions.md`). With the API alone, the proof of consent is wrong and cannot be corrected |
| Upload | Caddy now accepts 21 MB, for files of up to 20 MB. If another proxy in front has a limit, it must be at least that |

**Never go back to before the version that knows the channel `assistant`** once the chat has written to the audit: the older API does not know that channel, and the Auditoria screen of the account stops opening. **Turn the chat on (`ANTHROPIC_API_KEY` and the five `ASSISTANT_…`) only in a deploy after the one of the new version**, once that one is on the air and checked. `9bbec372`, one of the versions that may be on the air today, does not know the channel: going back to it with a record of the chat, also through `restore-after-changes.md`, which keeps the audit, breaks the Auditoria page with an error 500. `3c6f6deb` reads it.

**Before turning the chat on,** ask one question through the public address and see the lines arrive one by one: a proxy in front of Caddy must neither hold `application/x-ndjson` until the end nor close a response that stays silent for 60 seconds.

## 1. Update the test environment

1. If you want to keep anything from the test, back up (`backup.md`).
2. In EasyPanel, the Compose service → Git source: change the branch from `fix/unique-service-names` to `main`.
3. Domains: `app.example.com` → `imobflix-caddy`, port 80; `files.example.com` → `imobflix-caddy`, port 9000.
4. On the server, list only the containers of this project:

   ```
   docker ps --filter label=com.docker.compose.project=<project> --format '{{.Names}}  {{.Label "com.docker.compose.service"}}'
   ```

   The second column must start with `imobflix-` on every line. If one does not, it is from before #42: stop the service in EasyPanel and repeat the command until the list is empty, with `docker stop <name>` for what is left. Two Postgres on the same volume can corrupt the database.
5. Press **Deploy**. The site is down for a moment. `imobflix-migrate` and `imobflix-rustfs-key` stop with exit code 0: that is normal.
6. Check, in this order:
   0. Postgres came back whole. The first command answers `docker-init`, and the second shows nothing:

      ```
      docker exec <postgres container> cat /proc/1/comm
      docker logs <postgres container> 2>&1 | grep -E 'untracked child|not properly shut down'
      ```

      If the first one answers `postgres`, the container was not created again: press **Deploy** once more. The data itself is checked by signing in with the old account, below.
   1. `curl -s -o /dev/null -w '%{http_code}\n' https://app.example.com/api/health` answers 200, and the rest of section 4 of `deploy.md` passes.
   2. Reload any tab that was open. One from before the update says "Atualize a página para continuar." when saving.
   3. Sign in with the account that already existed.
   4. **Clientes**: create an invented customer, and open it.
   5. **Financeiro**: create an entry, and see it in the list.
   6. **Configurações → Formulários do site**: create a form for a site of yours, paste the code in a page of that site, and send it. The person appears in **Clientes**.
   7. In that customer, attach a file of more than 11 MB and less than 20 MB, and open it.
7. If the Evolution instance was created before #42, its webhook still points to the old name `api`. Sending works, but the delivery status does not reach the log. Save as `webhook.json` the `webhook` part of the body in `deploy.md`, section 3, in the form `{"webhook": {…}}`, with the `url` of that section. `<instance>` is the value of `EVOLUTION_INSTANCE`. Run this and delete the file, which holds a key:

   ```
   docker exec -i <evolution container> sh -c 'wget -q -O - --header "apikey: $AUTHENTICATION_API_KEY" --header "Content-Type: application/json" --post-data "$(cat)" http://localhost:8080/webhook/set/<instance>' < webhook.json
   ```

**If it fails:** read the log of the service that stopped. The previous version refuses the updated database, so going back also needs the backup of step 1. In a test environment it is simpler to start from zero, as in part 2.

## 2. Before real data

Starting from zero **deletes everything**: database, files and the WhatsApp instance. Do it while there is only test data.

1. Write down `<project>` (top of this page) before anything else.
2. Destroy the Compose service in EasyPanel. Then list what is left of it:

   ```
   docker volume ls --filter label=com.docker.compose.project=<project>
   ```

   Remove only the four Imobflix volumes (`postgres-data`, `rustfs-data`, `evolution-postgres-data`, `evolution-instances`, each with `<project>_` before it), one by one, with `docker volume rm <name>`. If another name shows up, stop and ask.
3. Do the items of `pre-deploy-checklist.md` that can be done before the service exists.
4. Create the service again (`deploy.md`, sections 2 and 3), from `main`, with **new secrets**: do not reuse the ones of the test. Then sections 4 and 5.
5. Turn on the daily backup ("Turn it on", in `backup.md`). The one of the EasyPanel panel is not known to cover a Compose service. **You need a storage outside the server: choose it before this step.**
6. The next day, see that the copy of the night is there, prove the key, and restore the copy on another machine ("Prove the key" and "Test a backup", in `backup.md`). **Put real data in only after it passes and the whole checklist is done.**

From then on, every update starts with a backup.

## 3. The version that lets a person be in several accounts

The migration `20261224120000_several_accounts` drops the index that kept each person in one account. From the first person in two accounts on, going back needs `restore-after-changes.md`.

- **Never as the first update of an environment that has real data from before the active account.** The version on the air must already have the active account, the screen that switches it and the rule of an agency: `imobflix-migrate` applied `20261223200000_agency_rule`, whose index takes over from the one that goes away. Write down which commit is on the air before starting.
- Back up right before, and check the date of the file.
- If `imobflix-migrate` stops with `lock timeout`, the table was busy: that migration changed nothing, but the ones before it stay applied. Deploy the same version again. If it brought more than one migration, the previous version may already refuse the database.
