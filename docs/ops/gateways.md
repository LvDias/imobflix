# E-mail and WhatsApp gateways

How to choose and configure what sends the verification codes. Provider facts, exact payloads and sources: `docs/product/research/phase-1-evolution-resend.md`.

**Notice:** the WhatsApp gateway uses [Evolution API](https://github.com/evolution-foundation/evolution-api). Its licence asks for this notice to be visible to system administrators.

## Variables

The API reads them at startup and refuses to start if one is missing. No error message shows a value.

| Variable | Value |
|---|---|
| `EMAIL_GATEWAY` | `resend`. Only with `APP_ENV=development`: `mailpit`, or empty for memory |
| `RESEND_API_KEY` | key with sending permission only, restricted to our domain |
| `EMAIL_FROM` | `Imobflix <no-reply@our-domain>`, on the domain verified in Resend |
| `NEXT_PUBLIC_SUPPORT_EMAIL` | the support address of the site. An answer to an e-mail reaches it, but not an answer to one with a code or a link that only the person may use (codes, new password, invitations), nor to an alert: those have no `reply_to`. **This mailbox must have no automatic answer:** ours do not carry `Auto-Submitted`, left out because the documentation of Resend does not name it and a refusal would stop every e-mail, the codes too |
| `WHATSAPP_GATEWAY` | `cloud_api` or `baileys`. Only with `APP_ENV=development`: `mailpit`, or empty for memory |
| `EVOLUTION_URL` | address on the private network, such as `http://imobflix-evolution:8080` |
| `EVOLUTION_INSTANCE` | instance name |
| `EVOLUTION_API_KEY` | the **instance** key, never the global one. In `cloud_api` mode it is the Meta token |
| `EVOLUTION_WEBHOOK_KEY` | `openssl rand -hex 32`; the same value as `jwt_key` in the instance webhook. At least 32 characters |
| `MAILPIT_URL` | development only, such as `http://127.0.0.1:8025` |

There is no SMS gateway.

## Development

In Compose, e-mails and WhatsApp codes both land in Mailpit (`http://127.0.0.1:8025`). A WhatsApp code arrives as an e-mail to `<number>@whatsapp.localhost` with the subject `WhatsApp para +55…`. Nothing leaves the machine.

## Production setup

1. **Resend:** add the domain in the São Paulo region, then set SPF, DKIM and DMARC. The free plan stops at 100 e-mails a day.
2. **Evolution:** `deploy/compose.prod.yml` runs it on the private network, pinned, with its own database, the variables of section 1.2 and message storage off.
3. **Instance:** `imobflix-evolution-instance` creates it in the Deploy, with the body of section 1.4 (`deploy.md`, section 3). The webhook `url` is `http://imobflix-api:8080/api/webhooks/evolution`, on the private network, and `headers.jwt_key` is `EVOLUTION_WEBHOOK_KEY`. The public proxy answers 404 for `/api/webhooks/*`. If Evolution ever leaves this private network, it cannot reach the webhook, and `EVOLUTION_URL` must be https: the key travels in a header.
4. **`cloud_api`:** create the template `verification_code` in `pt_BR` directly with Meta (section 1.5) and wait for its approval.
5. **`baileys`:** scan the QR code with a dedicated number that can be lost. Meta can ban it.

To switch modes, change `WHATSAPP_GATEWAY`, `EVOLUTION_INSTANCE` and `EVOLUTION_API_KEY`, then restart the API.

## The daily ceiling of phone codes was reached

`ALERT_EMAIL` receives "Códigos por WhatsApp parados até 0h", once a day. Until midnight in São Paulo no other phone code goes out, so new sign-ups and changes of phone wait. Sign-in, recovery by e-mail and everything else go on. It also receives "Disco do servidor enchendo" when the disk has less than 25% free (see "The disk is filling up", below), and "Espaço das fotos e imagens acabando" when the photos of properties and the images of developments and floor plans, together, reach 80% of `PROPERTY_PHOTOS_TOTAL_GB`, each one at most once a day. "A fila de eventos está parada" also comes at most once a day: see "The queue of events is stuck", below. With less than 20% free no file can be sent; the one of a request to erase a customer still enters until 10%.

1. **See where the codes went.** On the server:

   ```
   docker exec <postgres container> psql -U imobflix -c "SELECT count(*) AS addresses, sum(today) AS codes, max(today) AS most_from_one FROM (SELECT (SELECT count(*) FROM unnest(hits) AS hit WHERE hit >= date_trunc('day', now(), 'America/Sao_Paulo')) AS today FROM auth.rate_limits WHERE scope = 'codes_per_ip') AS counted WHERE today > 0"
   ```

   It counts e-mail and phone codes together. An address sends at most 30 a day, and is stored only as a keyed hash: the database cannot say which one it is.
2. **Compare with the new accounts of the day:**

   ```
   docker exec <postgres container> psql -U imobflix -c "SELECT count(*) AS started, count(phone_verified_at) AS confirmed FROM auth.users WHERE created_at >= date_trunc('day', now(), 'America/Sao_Paulo')"
   ```

3. **Most of them confirmed: it is real use.** Raise `PHONE_CODE_DAILY_CEILING_CENTS` in EasyPanel (2000 is R$ 20.00, about 571 codes at R$ 0.035) and deploy again. It holds at once: what was already sent today still counts, so the new value must be above it.
4. **Few confirmed: do not raise it yet.** Take the addresses from the log of the proxy in front of the site, when it keeps one, and block them in the firewall of the server or of its provider, never in `TRUSTED_PROXIES` or `EASYPANEL_PROXY`. Raise the ceiling after the codes stop growing (step 1 again).
5. **The alert does not repeat on the same day.** After raising the ceiling, run step 1 again some hours later. The next day, put the usual value back if the raise was only for that day.

## The queue of events is stuck

`ALERT_EMAIL` receives "A fila de eventos está parada", once a day, while an event waits for more than 1 hour or has left the queue without being delivered. A failing event is tried for about 4 hours, and then nobody tries it again. Until it is delivered, its record of the audit, commission or subscription is missing.

1. **Find the cause and fix it.** Search the log of the API for `outbox`: each line has the `event_id` and the cause, in `error`. An event that only waits is then delivered by itself, within 1 hour.
2. **See which ones left the queue:**

   ```
   docker exec <postgres container> psql -U imobflix -c "SELECT id, event_type, failed_at FROM kernel.outbox WHERE failed_at IS NOT NULL AND processed_at IS NULL ORDER BY failed_at"
   ```

3. **Only after the cause is fixed, put each one back,** with its `id` in place of `<id>`:

   ```
   docker exec <postgres container> psql -U imobflix -c "UPDATE kernel.outbox SET failed_at = NULL, attempts = 0, next_attempt_at = now() WHERE id = '<id>' AND processed_at IS NULL"
   ```

   It must answer `UPDATE 1`. `UPDATE 0` means that the id is wrong, or that the event was already delivered: nothing changed.
4. **Run step 2 again after a minute.** The event must not be there. If it comes back after some hours, the cause is still there. An event that can never be delivered keeps the e-mail coming every day: ask for help, and do not delete it or mark it as delivered by hand.

## The disk is filling up

`ALERT_EMAIL` receives "Disco do servidor enchendo", at most once a day, with less than 25% free. Below 20% nobody can send a file. **The server is shared with other projects, so nothing here cleans more than Imobflix.** One of the team does it, with Luan's yes, never as part of a deploy.

1. **See if it is the backup.** While `backup.sh` runs, the disk has one more copy of everything, and the script deletes it at the end. When the e-mail came at that hour and `df -h /` now shows room, read `PROPERTY_PHOTOS_TOTAL_GB` in `deploy.md`: the disk is small for the copy.
2. **List the images of Imobflix.** Each deploy builds the API, the migrations and the site again, and the images of before stay. `<project>` is the Compose project, as in `backup.md`:

   ```
   project=<project>
   used=$(docker ps -aq --filter label=com.docker.compose.project=$project | xargs docker inspect --format '{{.Image}}')
   for id in $(docker images -aq --no-trunc --filter label=com.docker.compose.project=$project | sort -u); do
     case "$used" in *$id*) state='IN USE' ;; *) state='' ;; esac
     docker image inspect --format "{{index .Config.Labels \"com.docker.compose.service\"}}  {{.Created}}  {{.Id}}  $state" $id
   done | grep '^imobflix-' | sort
   ```

   If it lists nothing, or nothing `IN USE`, stop and ask for help: the project is not that one, or its images have no label and cannot be told from the ones of the others.
3. **Choose what goes.** For each service keep the one `IN USE` and the newest of the others, which is the one of the deploy before, to go back to. Only what is older may go.
4. **Remove one at a time, by its id,** and see `df -h /` after each one:

   ```
   docker rmi <id>
   ```

   It refuses an image that a container uses. Never add `-f`.

   If the free space does not change after the first one, stop and go to step 5: the build cache of the server may still hold the same layers, and it is not only ours to clean.
5. **Not enough?** Ask for a bigger disk.

**Never here:** `docker system prune`, `docker image prune`, `docker builder prune`, which also clean the other projects, and any command with `volume`, which can erase the database and the files.

## Files that should have gone were not erased

`ALERT_EMAIL` receives "Não apagados: arquivos que deviam sair", at most once a day, when the cleanup fails on the same file or folder in two rounds in a row. The rounds are an hour apart for the files of properties, and 6 hours apart for the files of customers, of who left an agency and of the profiles. The first time is not told, because the backup of each day pauses the storage for some minutes. Until it is fixed, the database says that the data was erased and the file is still on the server.

1. **Find the cause.** Search the log of the API for `the cleanup could not erase a file`: each line has the folder, which is the id of an account or of a departure, and the error of the storage.
2. **Fix the storage:** the container of the files stopped, its disk is full or read only, or its key changed (`S3_ACCESS_KEY`, `S3_SECRET_KEY`).
3. **Erase nothing by hand.** The cleanup tries again every hour for the files of properties, and every 6 hours for all the others. After that the line must not come back. If it does, ask for help.

What was failing is kept in memory: after the API starts again, two more rounds must fail before the next e-mail.

**An error of the database sends no e-mail.** When a cleanup stops before it reaches the files, only the log says so, in a line that ends in `will run again`: `contact documents were not cleaned`, `files of departures were not cleaned`, `photo files were not cleaned`, `files of properties were not cleaned` or, for the profiles, `cleanup failed`. The files stay on the server until a round works.

**When a defect of the code ends a routine,** the cleanups and every other one of the API, it starts again after a minute. If it stops again, it waits twice as long each time, up to an hour, and goes back to a minute after an hour running. The queue of events always waits a minute. The log has two lines: `the code panicked`, with the `file` and the `line` of the code, and `a routine stopped, will start again`, with its name in `routine` and the wait in `wait_seconds`. `ALERT_EMAIL` receives "Uma rotina do sistema parou" with that name, at most once a day. Send both lines to whoever fixes the code. A message of the defect is never written, because it may repeat what a person typed.

**Known limit:** if the same file or customer ends the routine every time, the two lines repeat, at the end every hour, and what comes after it waits for the fix. A routine that does a part of its work in each round, such as the one that erases at most 200 originals an hour, may do up to six of those parts in the first hour, and then one an hour again. The e-mail of the day names only the first routine that stopped: look in the log for others. An event does not: the defect counts as a failure of that event alone, `outbox delivery failed` with `the consumer panicked`, and the queue goes on.

## What to watch in the logs

No line has an address, phone, code or key. A line of a request has its `method` and the model of its `route`, such as `/api/contacts/{id}`; `unknown` is a path that is no route. A Meta message id contains the phone number, so the log shows a hash of it (`message`), the same in the send and in its status.

| Log | Level | Do |
|---|---|---|
| `request failed` | error | read `route` and `error`. `external service failed` is a file or a message: for a file, `status` and the code are what the storage answered, and `dispatch failure` means that it was not reached |
| `requests not ended`, `the catalogue stays off until the API starts again` | error | only with the catalogue between brokers on: the API started and the rest works. `ALERT_EMAIL` receives "O catálogo entre corretores ficou desligado", at most once a day. Read `error`, fix it and Deploy the API again |
| `the code panicked` | error | a defect of the code: send `file`, `line` and, inside a request, its `route` to whoever fixes it |
| `Resend accepted the e-mail` | info | not proof that it arrived. Search its `id` in the panel of Resend: a full mailbox, a wrong address and spam are only there |
| `Resend refused the e-mail` | error | read `status` and `name` (section 2.3): key, domain or quota |
| `Resend already knows the key of this e-mail` | warn | nothing if isolated: a first text most likely went, and it counts as sent. If the person says that it did not arrive, search the panel of Resend |
| `the morning e-mails of today reached their ceiling` | warn | 30 people were taken today and the others get none; section of `MORNING_EMAIL_ENABLED` in `deploy.md` |
| `Resend failed for now` | warn | nothing if isolated; the API tries up to 3 times with the same key |
| `Evolution did not answer` | error | check that Evolution is up. `not_sent=false` means the message may have gone out |
| `WhatsApp message not sent`, `Refused` or `Unknown` | error | read `status` and `meta_code` (section 1.6): key, instance, template, payment or number restricted |
| `WhatsApp message not sent`, other outcomes | warn | number without WhatsApp, or a Meta limit |
| `the WhatsApp number is disconnected from Evolution` | error | `baileys`: scan the QR code again |
| `WhatsApp status`, `failed` | warn | Evolution gives no reason; look in Meta's panel |

**Known limit:** a page that breaks in the browser writes nothing here. Only the person who saw it can tell.

Delivery status is only for diagnosis. It never confirms a phone, because Evolution accepts forged Meta statuses.
