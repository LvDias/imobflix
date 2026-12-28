# Production deploy

For Luan. Agents never deploy. The stack is `deploy/compose.prod.yml`, run as a **Compose service in EasyPanel**. Finish `pre-deploy-checklist.md` first.

```
browser ── EasyPanel (TLS) ─┬─ app.example.com ───── caddy ─┬─ /api/*  → api
                            │                               └─ the rest → web
                            └─ files.example.com ─── caddy ─── GET /imobflix-private/* → rustfs
api → postgres, rustfs: private network. api ⇄ evolution: another private network
```

The diagram leaves out the prefix: every service is called `imobflix-<name>`.

Caddy (`deploy/Caddyfile`) routes and sets the security headers; the page CSP comes from `frontend/proxy.ts`. Never point a domain straight at `imobflix-api`, `imobflix-web` or `imobflix-rustfs`: RustFS answers its administration API on the same port as the files.

## 1. Before the first deploy

1. DNS: `app.` and `files.` point to the server. They must be different hosts.
2. HSTS covers every subdomain of the site's host for a year. Use a host whose subdomains are all https.
3. Resend domain verified, and the WhatsApp number or Meta template ready (`gateways.md`).
4. The network `10.231.77.0/24` is free on the server (`ip route`). If not, change the subnet, the addresses of Caddy and of `imobflix-web` and `TRUSTED_PROXIES` together in the Compose file.

## 2. Create the service

EasyPanel → project → **Compose** service, Git source:

| Field | Value |
|---|---|
| Repository | this one, with the service's SSH key as a read-only deploy key |
| Branch | `main` |
| Build path | `/deploy` |
| Compose file | `compose.prod.yml` |

Environment (turn on **Create .env file**). Generate each secret separately with `openssl rand -hex 32` and keep a copy in a password manager. Without `AUTH_ENCRYPTION_KEY`, the encrypted data in a backup cannot be read.

| Variable | Value |
|---|---|
| `WEB_URL` | `https://app.example.com`, no final slash |
| `S3_PUBLIC_ENDPOINT` | `https://files.example.com`, no final slash |
| `API_INTERNAL_URL` | **do not create it:** the Compose file has it, with the private address of the API. The public sites of the brokers use it, and so does the area of our team: wrong or missing, the sites do not open, `/equipe` is a 404 for everybody, the team too, and the rest of the app goes on as it is |
| `POSTGRES_PASSWORD`, `POSTGRES_OWNER_PASSWORD`, `POSTGRES_APP_PASSWORD`, `EVOLUTION_POSTGRES_PASSWORD` | four different secrets; only letters and digits, because they go inside a URL |
| `RUSTFS_ACCESS_KEY`, `RUSTFS_SECRET_KEY` | root key of the file storage: a name of your choice, not the development one, and a secret. The API never receives it |
| `S3_ACCESS_KEY`, `S3_SECRET_KEY` | the API's key, limited to the bucket: another name, but not `imobflix-backup`, and another secret |
| `POSTGRES_BACKUP_PASSWORD` | one more secret, for the role that only reads. It has to be there **before the first Deploy of an empty database**, even with the backup service off: Postgres only creates the role then. Changing it restarts Postgres |
| `COMPOSE_PROFILES`, and the variables that start with `BACKUP_` | leave out: "The backup service", below |
| `AGENCY_CREATION_ENABLED` | leave out: agencies stay off. Set it to `true` only after the departure of a broker (T6) is deployed, the legal review is read and Luan gives the GO; turned off again, it also refuses repeating the creation of an agency that exists |
| `DEPARTURES_ENABLED` | leave out until the departure of a broker is ready, with Luan's GO. `true` lets a person leave an agency or be removed from it. Outside development the API does not start with `AGENCY_CREATION_ENABLED=true` and without this one, or people would be in an agency that nobody can remove them from. **The first time, turn it on together with `DEPARTURE_PACKAGES_ENABLED`.** After that it stays on, after a restore too, when `DEPARTURE_PACKAGES_ENABLED` waits: access can always be ended, and the customers wait hidden. A value that is not `true` or `false` stops the API at startup |
| `DEPARTURE_PACKAGES_ENABLED` | leave out until the departure of a broker is on, with Luan's GO. `true` turns on, once an hour, the copy of the customers who left an agency, their arrival in the individual account and the end of a hold after its term. With any value that is not `true` or `false` the API does not start and keeps restarting, and the reason is only in its log, in EasyPanel. After a restore it stays off until the anonymizations are done again (`backup.md`, `restore-after-changes.md`). The files that a failed copy left are cleaned with it on or off |
| `DEPARTURE_WAIT_TERM_ENABLED`, `DEPARTURE_ORIGINALS_TERM_ENABLED` | leave out: nothing of a departure is erased by a term. Before going back to a version without the copy of the properties of a broker, leave the first one out: that version counts the 90 days without looking at them. They erase for good, so this version refuses `true` outside development: the API does not start and keeps restarting, and the reason is only in its log, in EasyPanel. The second erases the copy of the agency 30 days after a customer or a property left, and needs `DEPARTURE_PACKAGES_ENABLED`; the first erases, after 90 days, the documents that wait for who has no individual account, and needs the second. Before a version that accepts them: the legal list of what a closed deal requires, what "Before the copies of the agencies are erased by a term", in `customers-ownership.md`, asks for, and Luan's GO |
| `SIGN_UP_OPEN` | **always there, before every Deploy.** `true`: anyone may sign up; it is the value of the first deploy, while the database is empty. `false`: only whoever opens an invitation sent to that same e-mail can sign up; whoever has a login, or is in the middle of confirming one, goes on as before. Missing, empty or with its name misspelled, the Deploy stops with `required variable SIGN_UP_OPEN is missing a value`: section 6. **Any other value, such as `no`, passes the Deploy and stops the API at startup, with the site down** until it is corrected. A change counts from the next Deploy |
| `OWN_ACCOUNT_INVITERS` | leave out: any individual account may invite somebody to create an account of their own. With one or more account ids separated by commas, and only while `SIGN_UP_OPEN=false`, just those accounts may; the others do not see that choice, and may still invite people to their team. The command that shows the id is in section 3, "The id of an account". Invitations already sent hold until they expire or are cancelled. An id looks like `019b0000-0000-7000-8000-000000000001`: no quotes, and no comma at the end. **A value that is not a list of ids passes the Deploy and stops the API at startup, with the site down:** correct the variable and press **Deploy** again, on the same version. A misspelled name is ignored, and every individual account goes on inviting. After the Deploy, "Check who may invite", in section 3 |
| `TERMS_VERSIONS` | leave out: nobody is asked to accept anything. To ask everybody to accept a new version of the terms and of the privacy policy: `1.0@2027-01-15`, the number and the day it starts, in the time of São Paulo. From the deploy until that day it is only announced; from that day, whoever did not accept opens nothing of the account until accepting. Only after the legal review is read and Luan gives the GO. **First publish the version in the site, then turn it on here, with the same number and day:** its two texts in `frontend/lib/legal-texts.ts`, its number, day and what changed in `legalVersions` of `frontend/lib/legal.ts`, `:notice` included, and its hash in `frontend/lib/legal.test.ts`, which fails until it is there. The texts may go before the day: `/termos`, `/privacidade` and the sign-up follow `GET /api/terms`, and until then the new one is only announced on those pages. A version turned on here that the site does not have closes the sign-up from its day on, and nobody can accept it. The day is written in the two places, and no test compares them: check it. For another version, add it at the end, `1.0@2027-01-15,1.1@2027-06-01`, and never remove one that already started. For a correction that changes no right or use, `1.2@2027-08-01:notice` only shows a notice from that day. Each version that asks for acceptance sends one e-mail to every person, starting at the deploy: before it, check that the plan of Resend covers all of them on top of the daily codes, because at the limit the codes stop too. A wrong value stops the API at startup. The consent to receive news has a version of its own, outside this variable: `marketingConsentVersion` of `frontend/lib/legal.ts` and `MARKETING_CONSENT_VERSION` of the backend change together, and only when the text of that consent changes |
| `PROPERTIES_ENABLED` | leave out: Imóveis stays off, and its routes answer 404. A value that is not `true` or `false` stops the API at startup. `true` turns on Imóveis **and Locação**, the rental contract inside each property, in individual accounts: there is no variable for only one of them, and agencies have neither. Set it to `true` only with Luan's GO, after "Before turning on the photos of properties", below. Empreendimentos has a variable of its own, on the next line. To turn them off: section 7 |
| `DEVELOPMENTS_ENABLED` | leave out: it is on by itself. With `false`: Empreendimentos stays off, and its routes answer 404. A value that is not `true` or `false` stops the API at startup. It only counts with `PROPERTIES_ENABLED` on. Turned off again, what was registered stays, a deal keeps its link without showing it, and the export of a customer still names the developer. Going back to a version without it: section 7 |
| `DEVELOPMENT_UNITS_ENABLED` | leave out: it is on by itself. With `false`: the units of a development and their reservations stay off, and their routes answer 404. A value that is not `true` or `false` stops the API at startup. It only counts with `PROPERTIES_ENABLED` and `DEVELOPMENTS_ENABLED` on. Turned off again, nothing is erased: a deal keeps its unit without showing it, and anonymizing a customer still takes the deals out of the units. **With units already typed, some removals ask for a screen that is off:** a floor plan with units ("Há unidades nesta planta…") and a development with a reservation in force ("Há uma unidade reservada neste empreendimento…") are still refused. To do what the message asks, the switch has to be `true` again until the units are removed or the reservation is released |
| `RENTAL_MONTHS_ENABLED` | leave out: it is on by itself. With `false`: the months of the rentals stay off, and their routes answer 404. A value that is not `true` or `false` stops the API at startup. It only counts with `PROPERTIES_ENABLED`. Turned off after being used, nothing is erased and every customer in it is still held, but nobody records nor removes a payment: a property with money to transfer or to return is not removed, and a rental with payments is not taken out as a mistake, until it is on again |
| `AD_TEXTS_ENABLED` | leave out: it is on by itself. With `false`: the texts of the ad by channel (`docs/product/ad-texts.md`) stay off, their routes answer 404 and the record of a property has no row for them. A value that is not `true` or `false` stops the API at startup. It only counts with `PROPERTIES_ENABLED`. Turned off after being used, nothing is erased, and what an erasure takes from the property still takes its texts |
| `RENTAL_FEES_ENABLED` | leave out: it is on by itself. With `false`: the fees of the rentals do not go to Financeiro, and the routes of their review answer 404. A value that is not `true` or `false` stops the API at startup. It only counts with `RENTAL_MONTHS_ENABLED`. What was recorded in the months while it was off never goes to the review: that fee is typed in Financeiro by hand. Turned off after being used, the entries stay in the books and nothing is erased; what waits for a review waits until it is on again |
| `TRANSFER_SHARES_ENABLED` | leave out: it is on by itself. With `false`: a rental has no percentage of each landlord, and the months propose no transfer for each one. A value that is not `true` or `false` stops the API at startup. It only counts with `RENTAL_MONTHS_ENABLED`. Turned off after being used, nothing is erased: the percentages saved do not show, and count again when it is on |
| `CONTRACT_TEMPLATES_ENABLED` | leave out: it is on by itself. With `false`: "Modelos de contrato" stays off, and its routes answer 404. A value that is not `true` or `false` stops the API at startup. Turned off again, what was saved stays, and shows when it is on again |
| `CONTRACT_EXTRA_FIELDS_ENABLED` | leave out: it is on by itself. With `false`: the templates of contracts have no field for the address of the property nor for the amounts in words (`../product/contract-templates.md`, criteria 23 to 30). A value that is not `true` or `false` stops the API at startup. It only counts with `CONTRACT_TEMPLATES_ENABLED`; without `PROPERTIES_ENABLED` the address is always missing. Turned off after some use, it erases nothing: a template that has these fields still opens and is filled, with their names left in the text as they were typed, and the screen names them. |
| `AGENCY_PROPERTIES_ENABLED` | leave out: an agency has no Imóveis, and its routes answer 404. This version refuses `true` outside development: the API does not start and keeps restarting, and the reason is only in its log, in EasyPanel |
| `BROKER_SITES_ENABLED`, `BROKER_SITES_WORKSPACES`, `BROKER_SITES_INDEXED` | leave out: the sites are on by themselves, only for the accounts that the version brings in `deploy/compose.prod.yml`, and only with `PROPERTIES_ENABLED`. For everybody else there is no menu, and the routes answer 404. **To stop every site in an emergency: `BROKER_SITES_ENABLED=false`, and Deploy.** Emptying `BROKER_SITES_WORKSPACES` in the panel stops nothing: the list of the version comes back. A list in the panel takes its place whole, so it says every account that stays. This version refuses `BROKER_SITES_INDEXED=true` outside development: the API does not start and keeps restarting, and the reason is only in its log, in EasyPanel. `BROKER_SITES_WORKSPACES` is a list of account ids separated by commas: a wrong one also stops the API, with the switch off too. `*`, for every broker whose CRECI our team checked, only with `CRECI_REVIEW_ENABLED=true`: without it the API does not start. Before it: `creci-check.md`. Who is barred by our team has no site, with a list or `*`, and also with the review off |
| `CATALOGUE_ENABLED`, `CATALOGUE_WORKSPACES`, `CATALOGUE_PAGES_PER_DAY`, `CATALOGUE_SHOWN_PER_DAY`, `CATALOGUE_SHOWN_PER_30_DAYS`, `CATALOGUE_OPENED_PER_DAY`, `CATALOGUE_OPENED_PER_30_DAYS` | leave out: no broker sees a property of another one, and the routes of the catalogue answer 404. This version refuses `CATALOGUE_ENABLED=true` outside development: the API does not start and keeps restarting, and the reason is only in its log, in EasyPanel. `CATALOGUE_WORKSPACES` is a list of `id:UF-number` separated by commas, with `-J` after the number of a company, the id of the account and the CRECI that was checked, and never `*`. The other five are whole numbers above zero, and the one of a day is not larger than the one of its 30 days. A wrong one also stops the API, with the switch off too. To turn it off for a while, see "Turn the catalogue off", in section 7. Who looks at the most: `catalogue-totals.md`. To close it for one account, `catalogue-block.md`, and to take out one offer, `catalogue-hold.md` |
| `REFERRALS_ENABLED` | leave out: it is on by itself. With `false`: a customer and a property have no "Indicado por", and its routes answer 404. It is apart from the ones of the departure: none turns another on or off. Turned off after some use, it erases nothing: the history of the customer and of the property and the export still have what was recorded. One exception: while it is off, making the person who referred a property one of its owners erases that referral. |
| `VISITS_ENABLED` | leave out: it is on by itself. With `false`: there is no "Marcar visita", and the API refuses to schedule a visit with 422. A value that is not `true` or `false` stops the API at startup. It depends on no other variable; without Imóveis, a visit takes only a typed place. Turned off after some use, it erases nothing: nobody schedules another visit, and the ones already scheduled go on as visits until their result. |
| `PROPERTY_VISITS_ENABLED` | leave out: it is on by itself. With `false`: the page of a property has no "Visitas", and its route answers 404. A value that is not `true` or `false` stops the API at startup. It only counts with `VISITS_ENABLED` and `PROPERTIES_ENABLED`, and in an agency with `AGENCY_PROPERTIES_ENABLED`. Whether a visit happened is recorded with it off too, from this version on: the ones completed before are not counted (`../product/visits.md`, criterion 28). Turned off after some use, it erases nothing. |
| `OWNER_SEARCH_ENABLED` | leave out: it is on by itself. With `false`: the search of Imóveis finds by title, district, city, condominium and code only, and its route by the owner answers 404. A value that is not `true` or `false` stops the API at startup. It only counts with `PROPERTIES_ENABLED`, and in an agency with `AGENCY_PROPERTIES_ENABLED`. It stores nothing, so it can be turned off at any time. |
| `ACCOUNT_BALANCES_ENABLED` | leave out: it is on by itself. With `false`: Financeiro has no "Saldo das contas", and its routes answer 404. A value that is not `true` or `false` stops the API at startup. Turned off after some use, it erases nothing: what was typed comes back when it is on again, and a book with a movement between accounts still cannot be removed |
| `UNDO_IMPORT_ENABLED` | leave out: it is on by itself. With `false`: "Importar extrato" does not list the imports made, and the routes that undo one answer 404. A value that is not `true` or `false` stops the API at startup. Imports are kept as a group also while it is off, so the ones made since the version of `undo-import.md` can be undone once it is on; older ones never. Turned off after some use, it erases nothing |
| `AUTO_CHARGES_ENABLED` | leave out: it is on by itself. With `false`: a charge has no "Lançar sozinha no dia do vencimento", the API refuses to mark one with 422, and nothing enters a book by itself. A value that is not `true` or `false` stops the API at startup. It depends on no other variable. Turned off after some use, it erases nothing: what entered is still paid and removed by its charge, and the marks count again when it is on, for due dates of the last 7 days. |
| `PROPERTY_MATCH_ENABLED` | leave out: it is on by itself. With `false`: there is no "O que procura", no "Imóveis que combinam" and no "Quem procura um imóvel como este", and their routes answer 404. A value that is not `true` or `false` stops the API at startup. Without `PROPERTIES_ENABLED`, and in an agency without `AGENCY_PROPERTIES_ENABLED`, `true` changes nothing. Turned off after some use, it erases nothing: what was written down is still exported and erased with the customer. |
| `PROPOSALS_ENABLED` | leave out: it is on by itself. With `false`: a deal has no "Propostas", and the API refuses with 422 to register or answer a proposal with a state. A value that is not `true` or `false` stops the API at startup. It depends on no other variable. Turned off after some use, it erases nothing: the proposals show in the timeline as plain lines, without the state, and one that has an answer is not changed or removed until it is on again. |
| `RENT_FUNNEL_ENABLED` | leave out: it is on by itself. With `false`: the API refuses with 422 to create a rental deal, and an account that never used it has only the funnel of sales. A value that is not `true` or `false` stops the API at startup. It depends on no other variable. Turned off after some use, it erases and hides nothing: the rental deals that exist go on in their board until none is left, and only new ones are refused. **From this version on, the way back is this variable, and never an image from before the migration `20270106100000`**, which would read both funnels as one |
| `PROPOSALS_ON_HOME_ENABLED` | leave out: it is on by itself. With `false`: Início has no "Propostas abertas", and its route answers 404. A value that is not `true` or `false` stops the API at startup. Without `PROPOSALS_ENABLED`, `true` changes nothing. Turned off after some use, it erases nothing. |
| `AUTHORIZATION_FEE_HINT_ENABLED` | leave out: it is on by itself. With `false`: "Fechar negócio" says nothing about the fee agreed in the authorization of the property. A value that is not `true` or `false` stops the API at startup. Without `PROPERTIES_ENABLED`, and in an agency without `AGENCY_PROPERTIES_ENABLED`, `true` changes nothing. It has no route of its own: it only shows what the person may already read, and turning it off erases nothing. |
| `ACCOUNT_EXPORT_ENABLED` | leave out: it is on by itself. With `false`: Segurança has no "Baixar clientes e negócios", its three routes answer 404 and nothing is prepared. A value that is not `true` or `false` stops the API at startup. It depends on no other variable. On, only the owner of an individual account sees it. The file has every customer of the account, but the ones who asked to be erased, and lives for 24 hours in `rustfs`, at most 32 MB for each account. Turned off after some use, the files that were ready are erased within a minute |
| `MORNING_EMAIL_ENABLED` | leave out: it is on by itself. With `false`: Segurança has no "E-mail da manhã", the API refuses with 422 to turn it on, and nobody receives it. A value that is not `true` or `false` stops the API at startup. It depends on no other variable. On, it still starts off for each person. Turned off after some use, it erases no choice: who had turned it on receives it again when it is on. The code stops at 30 people a day, over all accounts, because these e-mails share the daily limit of the plan, 100 on the free one, with the sign-up codes, the password recovery and the security notices: raise `MOST_IN_A_DAY` only when the plan allows |
| `PUSH_NOTICES_ENABLED` | leave out: it is on by itself, and needs no key. With `false`: no reminder leaves while Imobflix is closed, its routes answer 404, the screen does not offer it, and a home screen opens the site in the browser. A value that is not `true` or `false` stops the API at startup. Turned off after some use, nothing is erased, and the devices get them again when it is back on. The API makes the key that signs the notices from `AUTH_ENCRYPTION_KEY`: if that one changes, each device subscribes again by itself the next time its person opens Imobflix there, and gets nothing until then. The server has to reach `fcm.googleapis.com`, `updates.push.services.mozilla.com`, `*.push.apple.com` and `*.notify.windows.com` |
| `CRECI_REVIEW_ENABLED`, `CRECI_REVIEW_WORKSPACES` | leave out: nobody asks for the check of a CRECI, and the area of our team does not exist. This version refuses `CRECI_REVIEW_ENABLED=true` outside development: the API does not start. `CRECI_REVIEW_WORKSPACES` is a list of account ids separated by commas, or `*`: a wrong one also stops the API, with the switch off too |
| `PERSON_EVENT_RETENTION_DAYS` | leave out: nothing is erased from the record of sign-ins and account changes that each person sees. Set the number of days, 180 or more, only after the legal answer: older events are erased for good within 6 hours |
| `OWNER_NOTICE_RETENTION_DAYS` | leave out: no notice to who brought a customer is erased by time. Set the number of days, 180 or more, only after the legal answer and the yes of Luan: within 6 hours, the old name, WhatsApp and e-mail of the changes older than that are erased for good, seen or not, and the notices seen longer ago than that are deleted. One that nobody saw stays, without the old values. Suggested: 180 `[confirmar]` |
| `ANTHROPIC_API_KEY`, `ASSISTANT_MONTHLY_BUDGET_USD`, `ASSISTANT_ACCOUNT_MONTHLY_BUDGET_USD`, `ASSISTANT_MODEL`, `ASSISTANT_WORKSPACES` | leave out: the chat with Claude and "Melhorar com IA" of the profile do not exist and their routes answer 404. The same five turn on both, for the same accounts: the button of the profile appears at once to everybody in them, and the chat only after the owner of the account turns it on. **Only the key and `ASSISTANT_WORKSPACES` have to be typed:** the other three come from `compose.prod.yml`, and a value in EasyPanel wins over them. With the key, one missing or wrong keeps both off, the rest starts, and the log names the variable. Budgets in whole dollars for each calendar month in São Paulo: `ASSISTANT_MONTHLY_BUDGET_USD`, `10`, is the most that all the accounts spend together, about 33 cents a day if spread over the month; `ASSISTANT_ACCOUNT_MONTHLY_BUDGET_USD`, `5`, is the most of each account, and of one person across accounts, about 17 cents a day. **No ceiling in dollars is by day:** all of the month may go in one day, and then the AI stops until the 1st. What limits the day is 30 uses for each person. Improving a text reserves some 14 cents at most and then charges the real cost, usually less. Before the key, set a monthly spend limit in the workspace of the Anthropic Console, never above the first one, and leave that workspace in the global geography: another one costs more than the server counts. `ASSISTANT_MODEL` is `claude-opus-5-6`, the only one that the server accepts; `ASSISTANT_WORKSPACES` has no default, because it opens the chat too: it lists the account ids, separated by commas (section 3, "The id of an account"). `*` (every account) only after the legal reading |
| `ASSISTANT_ALERT_EMAIL` | who receives one e-mail a month when the chat reaches 80% of `ASSISTANT_MONTHLY_BUDGET_USD`. Leave it out and the alert goes only to the log, and the month is already marked as warned: an address set after that gets its first e-mail only in a later month. Set it only in production: the id of the e-mail depends on nothing but the month, so of two environments with the same Resend account the second one to reach 80% may have its e-mail dropped as a repeat. A wrong address keeps the chat off, as the variables above |
| `FILE_UPLOADS_PER_PERSON_PER_DAY`, `FILE_UPLOADS_PER_ACCOUNT_PER_DAY` | leave out: 200 files a day per person and 1.000 per account, customer files, files and signed authorizations of properties, files of developments, profile photo and CRECI card together. The one of the account must be the larger |
| `FILE_UPLOADS_AT_ONCE`, `FILE_UPLOADS_AT_ONCE_PER_ACCOUNT`, `FILE_UPLOADS_AT_ONCE_PER_PERSON` | leave out: 10 files being sent at the same time in the whole API, 3 per account and 2 per person, for a small server. Each takes up to 20 MB of memory. Each must be larger than the next |
| `FILE_UPLOAD_SECONDS` | leave out: 120 seconds to send one file. Keep it below the 150 seconds of `read_body` in the Caddyfile |
| `PROPERTY_PHOTOS_PER_PERSON_PER_HOUR` | leave out: 120 photos of properties and images of developments and floor plans, together, per person in an hour, apart from the daily limits above |
| `PROPERTY_PHOTOS_MAX_GB`, `PROPERTY_PHOTOS_TOTAL_GB` | leave out: 10 GB of photos of properties and images of developments and floor plans, together, per account and 20 GB in the whole server, originals and versions. The other files of a property, the signed authorizations and the files of a development are not counted, only limited to 50 files per property, 50 per development and by the daily limits above. **Before `PROPERTIES_ENABLED`, measure the free disk (`df -h /`) and the time of the backup, and choose the second one.** Count the data twice, because each night the backup puts one more copy of the database and of all the files on this disk until it ends, and still leave 20% free. With 100 GB, 35 GB of data and 15 GB of everything else, 50 GB are free, and only 15 GB during the backup: files are refused until it ends. **Required before it too: `API_MEMORY_LIMIT` and the steps of the section "Before turning on the photos of properties", below.** Whatever the numbers, and with Imóveis off too, no file of any kind can be sent when the disk has less than 20% free, and nothing is erased |
| `API_MEMORY_LIMIT`, `WEB_MEMORY_LIMIT`, `CADDY_MEMORY_LIMIT` | leave out: `1536m`, `768m` and `1280m`, the most memory that the API, the site and Caddy may use. Above it the service is stopped and starts again by itself, and what was in progress has to be sent again. Never below these values. The API needs `3g` before `PROPERTIES_ENABLED`. **The server must have room for the sum:** "Memory of the server", below |
| `API_CPUS` | leave out: `2`, the most processor cores that the API may use. The server must have at least that: "Memory of the server", below |
| `EASYPANEL_PROXY` | leave out in the first deploy; see section 5 |
| `AUTH_HMAC_KEY`, `AUTH_ENCRYPTION_KEY`, `AUTH_JWT_KEY` | three different secrets |
| `AUTH_JWT_PREVIOUS_KEY` | leave out: only while `AUTH_JWT_KEY` is being changed (`access-token-keys.md`) |
| `PHONE_CODE_DAILY_CEILING_CENTS`, `PHONE_CODE_PRICE_MILLS` | leave out: at most 2000 cents a day in codes by WhatsApp, at 35 thousandths of a real each (`gateways.md`) |
| `RUST_LOG` | leave out: `info`. Never `debug` or `trace` with real data: nobody checked what the libraries write there |
| `RESEND_API_KEY`, `EMAIL_FROM` | see `gateways.md` |
| `ALERT_EMAIL` | required: without it the deploy does not start. Who receives the alerts of the operation: the spending on codes by WhatsApp, the space of the photos, the disk of the server, the queue of events that stopped, a routine that stopped by a defect and files that the cleanup could not erase (`gateways.md`), and, with the departure of a broker on, a notice that did not go out or a file that is missing. A mailbox that somebody reads every day |
| `NEXT_PUBLIC_SUPPORT_EMAIL` | support address shown on screen, read when the image is built, and in the e-mails with a code or a link |
| `WHATSAPP_GATEWAY` | `cloud_api` or `baileys` |
| `EVOLUTION_GLOBAL_API_KEY`, `EVOLUTION_META_WEBHOOK_TOKEN`, `EVOLUTION_WEBHOOK_KEY` | three different secrets |
| `EVOLUTION_INSTANCE` | `otp-cloud` or `otp-baileys` |
| `EVOLUTION_API_KEY` | `cloud_api`: the permanent Meta token. `baileys`: another secret |
| `EVOLUTION_META_PHONE_NUMBER_ID`, `EVOLUTION_META_BUSINESS_ID` | only for `cloud_api`: the `phone_number_id` of Meta, which is not the phone number, and the id of the WhatsApp Business Account. They are only read when the instance is created |
| `EVOLUTION_PUBLIC_URL` | only for `cloud_api`: `https://evolution.example.com` |

Domains:

| Host | Service | Port |
|---|---|---|
| `app.example.com` | `imobflix-caddy` | 80 |
| `files.example.com` | `imobflix-caddy` | 9000 |
| `evolution.example.com`, path `/webhook/meta` only | `imobflix-evolution` | 8080 (only for `cloud_api`; Meta calls it) |

No other service gets a domain, and nothing publishes a port.

## 3. Deploy and create the WhatsApp instance

Press **Deploy**. Two services run once, before the API, and stop with exit code 0: `imobflix-migrate` applies the migrations and the database permissions, and `imobflix-rustfs-key` creates the API's key and removes any earlier one. **It is normal to see both stopped.** A third one, `imobflix-evolution-instance`, also stops, and nothing waits for it (below). If one fails, the API does not start: read that service's log. The API also refuses to start if a variable is missing or invalid: the reason is in its log, without the value.

**After every Deploy, read what counts.** A variable with its name misspelled never reaches the API, which starts with the default and no error. One line of its log says what is on, never a secret:

```
docker logs <api container> 2>&1 | grep 'settings in force' | tail -n 1
```

- `sign_up`: `open` or `closed`. `own_account_inviters`: `all individual accounts`, or how many accounts are on the list, never which ones. It says `all individual accounts` also while `sign_up` is `open`, because the list does not count then. When the variable did not arrive, the line before says `OWN_ACCOUNT_INVITERS is not set`. `terms`: `none`, or the number and the day of each version.
- Each switch is `on` or `off`. The ones of Imóveis already count what they depend on: `developments`, `rental_months` and `agency_properties` are `off` while `properties` is. The ones of the departure of a broker show each its own variable.
- `person_events_kept_days` and `owner_notices_kept_days`: `all`, or the days. `photos_gb_per_account` and `photos_gb_total`: the limits of the photos.

- What the API sees of the server, for the checks of section 4: `database_role`, `database_role_is_superuser`, `database_role_rewrites_audit`, `database_log`, `visitor_addresses` and `open_files`.
- `people_ready` and `people_unfinished`: how many people confirmed the e-mail and the phone, and how many started and did not finish. Without who was removed. Only the numbers of when the API started.
- If the database does not answer, all of these but `open_files` are missing and the line before says so. The API starts all the same.

If something is not what the panel should say, read the name of that variable letter by letter. The line does not show the memory nor the processor (`API_MEMORY_LIMIT`, `API_CPUS`), `EASYPANEL_PROXY`, the limits of `FILE_UPLOADS_…`, nor the variables of the backup. With `RUST_LOG` above `info`, it does not come out. This is how much memory the API may use, in bytes: `docker inspect -f '{{.HostConfig.Memory}}' <api container>`. `3g` is 3221225472.

**The id of an account, for `OWN_ACCOUNT_INVITERS`.** On the server, with the e-mail that the owner of the account uses to sign in. **Somebody else chose this e-mail, and an address may carry commands for the server. Never put it inside a command.** Copy this line alone and press Enter. Nothing shows. Then type the e-mail, by hand, and press Enter:

```
read -r E_MAIL
```

Now this one, changing only `<postgres container>`:

```
docker exec -i -e PGOPTIONS='-c default_transaction_read_only=on' <postgres container> psql -U imobflix -d imobflix -v ON_ERROR_STOP=1 -At -v email="$E_MAIL" <<'SQL'
SELECT w.id FROM auth.users u JOIN auth.members m ON m.user_id = u.id AND m.role = 'owner' AND m.deleted_at IS NULL JOIN auth.workspaces w ON w.id = m.workspace_id AND w.kind = 'individual' AND w.deleted_at IS NULL WHERE lower(u.email) = lower(:'email') AND u.email_verified_at IS NOT NULL AND u.deleted_at IS NULL;
SQL
```

It only reads, and shows only the id: copy the whole line to the variable. Nothing at all means that nobody with that e-mail confirmed owns an individual account: check the e-mail letter by letter. Never write a real e-mail or id in this repository, which is public.

**Check who may invite,** after a Deploy with `SIGN_UP_OPEN=false` and `OWN_ACCOUNT_INVITERS`:

1. In the line `settings in force`, `own_account_inviters` is the number of accounts on the list. `all individual accounts` means that the variable is missing, empty or misspelled.
2. **The number is the same with the id of another account, or one that does not exist, so look at the screen too.** In an account that is on the list, open **Membros** and press **Convidar pessoa**: "Criar a própria conta" is the last choice. If it says that this choice does not show because the sign-ups are closed, the id is wrong: get it again with the command above.
3. In an individual account that is not on the list, the same screen does not have that choice, and says why. If there is no other account yet, do this one when there is.

Close the screen without sending anything.

**The WhatsApp instance is created by itself.** In every Deploy `imobflix-evolution-instance` looks for `EVOLUTION_INSTANCE` in Evolution, creates it if it is missing, and stops. It waits up to 5 minutes for Evolution, and the site does not wait for it: without the instance only the messages by WhatsApp stop. It stops with 0 also when it fails, so that the WhatsApp never fails a Deploy: **only the last line of its log says how it ended.**

| Last line | What to do |
|---|---|
| `WhatsApp instance ready: …` | nothing. With `baileys` a phone is connected. With `cloud_api` it does not prove that the token of Meta works: only a code that arrives does |
| `ERROR, NO WHATSAPP MESSAGE LEAVES: …no phone is connected…` | only with `baileys`: connect the phone, below, and press **Deploy** again to read the line that says it is ready. Right after the instance is created this is expected |
| `ERROR, NO WHATSAPP MESSAGE LEAVES: the instance is there, but EVOLUTION_API_KEY is not its key` | the key changed in the panel and not in Evolution, which keeps the one of when the instance was created. Put the former one back. If it does not work any more, choose another `EVOLUTION_INSTANCE`, such as `otp-cloud-2`, and press **Deploy** |
| `ERROR, NO WHATSAPP MESSAGE LEAVES: to create the instance, set EVOLUTION_META_PHONE_NUMBER_ID…` | write the two variables and press **Deploy** |
| `ERROR, NO WHATSAPP MESSAGE LEAVES: Evolution refused to create the instance…` or `…Evolution did not answer in 5 minutes…` | read the log of `imobflix-evolution`, and press **Deploy** again |

It does not change an instance that exists. After a new `EVOLUTION_WEBHOOK_KEY`, change its webhook too (`next-deploy.md`, step 10 of part 1).

For `baileys`, the phone still has to be connected once. This asks Evolution for the QR code: open the value of `base64` in the answer as an address in the browser and scan it with the sending phone. If it comes without `base64`, run it again:

```
docker exec <evolution container> sh -c 'wget -q -O - --header "apikey: $AUTHENTICATION_API_KEY" http://localhost:8080/instance/connect/otp-baileys'
```

## 4. Check

**Checks 1 to 3 are a button on GitHub, with no command:** **Actions > Is the site closed where it should be > Run workflow**, on `main`. Green is nine lines with `ok`. It needs two secrets, once, both without a final slash (**Settings > Secrets and variables > Actions > New repository secret**): `SITE_ORIGIN`, the same of `site-watch.md`, and `FILES_ORIGIN`, equal to `S3_PUBLIC_ENDPOINT`. Without one of them the run fails and says so. The button only exists after this file is on `main`.

**The log is public.** It only says what passed and what did not, never an address nor what came: for that, use the commands below. A line `NOT ok` about the webhook, the files or their administration tells everybody that something is open: fix it before anything else. With almost every line `NOT ok`, look first at the two secrets and at the domains.

The same, by command, and what came:

```
curl -sI https://app.example.com/entrar
curl -sI https://app.example.com/api/health
curl -s -o /dev/null -w '%{http_code}\n' -X POST https://app.example.com/api/webhooks/evolution
curl -s -o /dev/null -w '%{http_code}\n' https://files.example.com/imobflix-private/
curl -s -o /dev/null -w '%{http_code}\n' https://files.example.com/rustfs/admin/v3/info
```

1. `/entrar`: 200, `strict-transport-security`, and a `content-security-policy` with a `nonce-` that changes on each call and with `https://files.example.com`.
2. `/api/health`: 200 and `default-src 'none'; frame-ancestors 'none'`.
3. The webhook: 404. The bucket: 403. The RustFS administration: 404.
4. The protections of the database are on. In the line `settings in force` (section 3): `database_role` is `imobflix_app`, `database_role_is_superuser` and `database_role_rewrites_audit` are `false`, and `database_log` is `terse`. This says the same from the server, and also who else is connected:

   ```
   docker exec <postgres container> psql -U imobflix -c "SELECT rolname, rolsuper, has_table_privilege(rolname, 'audit.records', 'UPDATE, DELETE') AS rewrites_audit FROM pg_roles WHERE rolname = 'imobflix_app'" -c "SELECT DISTINCT usename FROM pg_stat_activity WHERE client_addr IS NOT NULL" -c "SHOW log_error_verbosity"
   ```

   `f` and `f`; only `imobflix_app` connected; `terse`. With any other value than `terse`, the Postgres log shows the CPF, e-mail or phone of whoever tries to register a repeated one.
5. Make a real sign-up: both codes arrive. Upload a profile photo and see it on the screen.
6. **The API sees real visitor addresses. After a deploy, do this check before the others.** The IP limits depend on it. EasyPanel must send `X-Forwarded-For` with the visitor's address. Enter once with a wrong password from two networks (home and mobile data), and within an hour restart the API. In the line `settings in force`, `visitor_addresses` must be 2 or more. It is only a number: how many different addresses the limits have seen in the last hour, of who signs up, enters with a wrong password, recovers a password or sends a form. If it is 1, everybody shares one limit: stop and fix the proxy. **Required before the first real customer, and again after every update of EasyPanel.**
7. **How many files each service may keep open.** Every connection is one, and in Caddy a request that goes to the API or to the site takes two while it lasts: 20,000 serve about 10,000 at the same time. `deploy/compose.prod.yml` sets this number in the three, so there is nothing to do after a Deploy. The one of the API is `open_files`, in the line `settings in force`. The site and Caddy are other containers, and the API does not see theirs. To see the three, on the server; this only reads:

   ```
   for name in api web caddy; do grep 'open files' /proc/$(docker inspect -f '{{.State.Pid}}' $(docker ps -q --filter label=com.docker.compose.service=imobflix-$name))/limits; done
   ```

   Three lines, each with 20000 twice. If one has another number, nothing stops now: write it down and tell the Maestro, before the first real customer.
8. **One container for each volume, after every Deploy.** A service that changed its name, or a container left from before, may go on running on the same volume, and two Postgres on one volume can corrupt the database. Not while a backup runs: it also opens the volume of the files. With only `<project>` changed (`next-deploy.md`, top), this only reads:

   ```
   for volume in postgres-data-2 rustfs-data-2 evolution-postgres-data-2 evolution-instances-2 postgres-data rustfs-data evolution-postgres-data evolution-instances; do echo "$volume: $(docker ps --filter volume=<project>_$volume --format '{{.Names}}={{.Label "com.docker.compose.service"}}' | xargs)"; done
   ```

   Eight lines, as `<name>=<service>`. The first four, which end with `-2`, are the volumes in use, **each with exactly one container**, of `imobflix-postgres`, `imobflix-rustfs`, `imobflix-evolution-postgres` and `imobflix-evolution`, in this order. With no container, `<project>` is wrong or the service is not running. The last four are the volumes from before the change of names: a version from before it uses these, and shows the first four empty. After the change of names, the last four may still show one old container each, restarting. That is expected until somebody removes them. **With two in any line, do not press Deploy again and remove nothing:**

   - **If the volume is one of the two Postgres, stop nothing and ask for help.** Stopping one Postgres while another one is running on the same volume loses data that was already saved, and can corrupt the database. Do not stop the service in EasyPanel either, nor restart the server.
   - On one of the other two, stop the one of another service, with `docker stop <name>`, and repeat. If both are of the right service, stop nothing and ask for help.
9. **The server of the pages reaches the API,** which the public sites of the brokers need. The container is the one of `imobflix-web`:

   ```
   docker exec <web container> node -e "fetch(process.env.API_INTERNAL_URL + '/api/health').then((answer) => console.log(answer.status), () => console.log('no answer'))"
   ```

   `200`. With `no answer`, only those sites and `/equipe` do not open, and nothing else stops: check that `API_INTERNAL_URL` is not in the panel, and tell the Maestro.

## 5. Tell Caddy which address is EasyPanel's

`TRUSTED_PROXIES`, in the API, is already right: it is Caddy's fixed address. **Do not change it.** What depends on your server is whom **Caddy** believes: by default, any private address. To restrict it to EasyPanel's proxy (Traefik):

1. Keep the site open and reloading in a browser, and on the server run:

   ```
   docker exec <caddy container> netstat -tn | grep ':80 ' | grep -v 127.0.0.1
   ```

   The fifth column is who connects to Caddy, as `::ffff:<address>:<port>`. You need only the address. The lines left out are the health check.
2. Confirm that this address is Traefik's. This lists the addresses of every container named after it. If it lists nothing, look for the address with `docker network inspect <network>`:

   ```
   docker ps -q --filter name=traefik | xargs docker inspect -f '{{.Name}} {{range $name, $net := .NetworkSettings.Networks}}{{$name}}={{$net.IPAddress}} {{end}}'
   ```

3. Set `EASYPANEL_PROXY` to that address with `/32`, such as `10.11.0.5/32`, press **Deploy** and repeat check 6.

The address can change when EasyPanel or the server restarts. Then Caddy stops believing the proxy and **every visitor shares one IP limit**, so sign-ins start to be refused. After each EasyPanel update, repeat check 6; if it fails, find the address again or remove the variable. If only Imobflix runs on this server, leaving the variable out is acceptable.

If the address in step 1 is a gateway (it ends in `.1`) and not Traefik's, stop and ask: Docker is hiding the visitor's address before it reaches us.

## 6. Update

1. Read the PRs since the last deploy for new variables and migrations. Write down the commit that is on the air. For the next one, this is done: follow `next-deploy.md`.
2. Back up (section 8), and wait until it **finishes**. Never deploy while the database is being copied, nor with somebody using the site: a migration may find a table busy, which keeps the site down for longer or stops the update. The backup also pauses the storage of the files: before the Deploy, wait until `docker inspect -f '{{.State.Health.Status}}' <rustfs container>` answers `healthy`.
3. **When this Deploy is because of an error, save the log first.** A container that is created again loses its log, and with it the cause. On the server, for each service that has the error:

   ```
   (umask 077; docker logs -t <container> > <service>-<date>.log 2>&1)
   ```

   Delete the file when the cause is found.
4. Press **Deploy**. The site is unavailable while the containers change: about 7 seconds when only the API and the site are created again, a few more when Caddy is too, about 30 when all of them are, or up to some 3 minutes if a table is busy. If `imobflix-migrate` or `imobflix-rustfs-key` fails, **the site stays down until a new deploy works**: read that service's log.
   - `imobflix-migrate` still running, with `attempt N: a table is busy` in the log: wait. It tries again by itself for up to 2 minutes, with one line for each attempt. Nobody presses **Deploy** meanwhile.
   - `imobflix-migrate` stopped with `lock timeout`: the table stayed busy. Press **Deploy** again, on the same version. It is not known whether EasyPanel cuts a service that takes 2 minutes: if it does, treat it as stopped with an error.
   - Any other error: do not try again. Save the log and ask for help.
   - After `imobflix-migrate` fails, never deploy the previous code by itself: the migrations before the one that failed stay applied, and it refuses the database. The log then says `migration <number> was previously applied but is missing in the resolved migrations` (`VersionMissing` in the code).

   Rehearsed with `docker compose`. How EasyPanel does it inside was not tested.
   - **The API does not start and its log says that a variable `must be` something:** the value is wrong, and the log does not show it. The site stays down until it is corrected in the panel and **Deploy** is pressed again, on the same version. Do not go back to the previous version for this.
   - **The Deploy stops with `required variable <name> is missing a value`:** that name is not in the panel, is empty or is misspelled. Compose reads the variables before it touches a container, so the version that was on the air goes on. That is so with `docker compose`, and was not seen in EasyPanel: open the site, and if it answers, correct the name and press **Deploy** again. If it does not answer, correct the name all the same, press **Deploy**, and tell whoever keeps this guide.
5. Repeat checks 1 to 4, and check 8, and read what counts (section 3).

**When an update, or going back, renames a service** (as the `imobflix-` prefix did), the old container may keep running: two Postgres then write to the same volume, which can corrupt the database, and the new Caddy fails with `Address already in use`. **First, do check 8 of section 4. If both are already running, stop nothing and ask for help.** With only one set running, before pressing **Deploy**, back up and stop the service in EasyPanel, and confirm with `docker ps` that none of its containers is left running.

## 7. Go back

**Never to a commit before `343ee25b`.** It would connect the former volumes again (`postgres-data`, `rustfs-data`, `evolution-postgres-data` and `evolution-instances`), which no version uses any more. From now on, going back is to `343ee25b` or a newer commit. When the previous one is older, fix the problem in a new version. A copy from before `343ee25b` can still be restored: do it with `343ee25b` or a newer commit on the air, and never choose the older one.

**With the backup service on:**

- **Only the Git ref changes, and no copy comes back:** turn the service off first, with "To turn it off", in "The backup service".
- **A copy comes back too: do not turn it off.** That empties what opens the copies. Start with "With a copy of the backup service", in `backup.md`, which stops it.

Choose the previous commit as the Git ref and press **Deploy**. If the update brought a new migration and it was applied, this is not enough: migrations are not undone, and the `imobflix-migrate` of the previous version refuses a newer database. Then also restore the backup from before the update (`backup.md`), which **loses what was written since**. When people already used the new version, follow `restore-after-changes.md` instead: a plain restore also brings back old passwords, cancelled invitations and erased customers.

A version from before the e-mails of a departure must never send the notices of this database: it does not know their three kinds, and they would stay in the queue. Before its API runs on it, delete them: `DELETE FROM auth.notices WHERE departure_id IS NOT NULL;`. After a restore of a backup from before those e-mails there is nothing to delete.

Before going back to a version from before the catalogue between brokers, look for events that only the newer one consumes: `SELECT event_type, count(*) FROM kernel.outbox WHERE event_type IN ('property.offer_closed', 'property.offer_access_ended') AND processed_at IS NULL GROUP BY 1;`. The older version leaves them in the queue, and the erasure of an account waits for its events. With any, wait for the newer version to finish them before going back.

**Going back to a version from before the catalogue loses everything of it:** offers, who sees each one, requests, released addresses, blocks and what was seen. First compare the list of blocked accounts and the list of offers held, kept outside the database, with this, and write there what is missing:

```
docker exec -i <postgres> psql -v ON_ERROR_STOP=1 -U imobflix -d imobflix <<'SQL'
SELECT 'blocked account' AS what, workspace_id AS account, NULL::uuid AS offer, NULL::uuid AS property, blocked_at AS since FROM catalogue.blocks
UNION ALL SELECT 'offer held', workspace_id, id, property_id, held_at FROM properties.catalogue_offers WHERE held_at IS NOT NULL ORDER BY 1, 5;
SQL
```

It ends with the number of lines; `(0 rows)` means that there is nothing to keep. **When a version with the catalogue comes back, the tables are new and empty:** before turning it on, follow "When the copy is from before the catalogue", in `backup.md`.

### Turn Imóveis and Locação off

**If the problem is only in Empreendimentos,** set only `DEVELOPMENTS_ENABLED=false` and press **Deploy**, on the same version: Imóveis and Locação stay on, and nothing is erased.

**If it is only in the units and reservations,** set only `DEVELOPMENT_UNITS_ENABLED=false`, the same way. If units were already typed, removing their floor plan, or a development with a reservation in force, waits until it is on again (section 2).

**If it is only in the months of the rentals,** set only `RENTAL_MONTHS_ENABLED=false`, the same way. Nothing is erased, and the contracts stay on. What cannot be done until it is on again is in its row, in section 2.

**If it is only in "Taxas de aluguel", in Financeiro,** set only `RENTAL_FEES_ENABLED=false`, the same way. The months and the books go on working.

**If it is only in the amount proposed for each landlord, or in their percentages,** set only `TRANSFER_SHARES_ENABLED=false`, the same way. Each transfer is typed by hand, as before.

For the others, take `PROPERTIES_ENABLED` out and press **Deploy**, on the same version. It is the first thing to try when the problem is only there. Empreendimentos and the months of the rentals go off too, even with their variables at `true`. Turning it off erases nothing: properties, photos, files, rentals, their months and developments come back when it is `true` again. Until then nobody sees or changes them, and the notices of rentals do not show. Whoever is in a rental stays protected: with one in force, or ended less than 5 years ago, a customer is not anonymized. To end a rental, turn it on again. **Before anonymizing a customer who only owned a property in the past, turn it on again too:** with it off, Anonimizar does not warn that the texts and files of that property may still have their name.

**While it is off,** two things still reach the properties, without anybody being able to open them:

- anonymizing the only owner of a property that no rental holds **empties that property for good,** and turning it on again does not bring the data back;
- the owner of a property cannot be removed until it is on again.

### Turn the catalogue off

To turn the catalogue off for a while, change only `CATALOGUE_ENABLED` and keep `CATALOGUE_WORKSPACES`, then press **Deploy**. On again, a released address opens until its same last day. With an empty list, every request and release ends at the next start, also with the catalogue off, and the brokers have to ask again. An account that leaves the list loses its own the same way.

**Two servers on one database need the same list:** the one with an empty or a shorter list ends the requests and releases of the accounts that it does not have, when it starts and every 5 minutes, also with the catalogue off.

### Go back to a version without Locação or Empreendimentos

The deploy applies these migrations also with Imóveis, Empreendimentos, agencies and the departure of a broker off. These are the 66 that `22e0d4ad` does not have. `343ee25b` lacks them and 13 more, from `20261225140000` to `20261227100100`: the files and the signed authorizations of properties, the requests of a departure, and what keeps a contact from being saved twice.

| What came | Migrations | Files, in `backend/crates/` |
|---|---|---|
| E-mails of the departure of a broker | `20261226101700` | `auth/migrations/20261226101700_departure_notices.sql` |
| Locação | `20261228100000` | `properties/migrations/20261228100000_properties_rentals.sql` |
| Empreendimentos | `20261228110000`, `20261228110100`, `20261228110200` | `properties/migrations/20261228110000_properties_developments.sql`, `properties/migrations/20261228110100_properties_development_photos.sql`, `customers/migrations/20261228110200_customers_deal_development.sql` |
| Months of the rentals | `20261228120000` | `properties/migrations/20261228120000_properties_rental_months.sql` |
| Properties of an agency | `20261228130000`, `20261228135000`, `20261228140000`, `20261228150000`, `20261228160000`, `20261228180000`, `20261228190000` | `properties/migrations/20261228130000_properties_listing.sql`, `properties/migrations/20261228135000_properties_captor_history.sql`, `properties/migrations/20261228140000_properties_side_requests.sql`, `properties/migrations/20261228150000_properties_departure.sql`, `properties/migrations/20261228160000_properties_departure_packages.sql`, `properties/migrations/20261228180000_properties_arrivals.sql`, `properties/migrations/20261228190000_properties_departure_losses.sql` |
| The stage of a deal that the captor of a property reads | `20261228145000` | `customers/migrations/20261228145000_customers_simple_stage.sql` |
| The notices to the captor of a property | `20261228146000` | `customers/migrations/20261228146000_customers_property_notices.sql` |
| What leaves of the properties with a customer to be erased | `20261228170000` | `customers/migrations/20261228170000_customers_confirmed_erasures.sql` |
| A request to erase that waits to be confirmed again | `20261228171000` | `customers/migrations/20261228171000_customers_erasure_items.sql` |
| The same, for a customer who left with a broker | `20261228172000` | `customers/migrations/20261228172000_customers_departure_items.sql` |
| The files of an account erased whole | `20261229100000` | `customers/migrations/20261229100000_customers_erased_accounts.sql` |
| An account closed at the request of its owner | `20261229110000` | `auth/migrations/20261229110000_account_closures.sql` |
| What keeps a deal from being registered twice | `20261229120000` | `customers/migrations/20261229120000_customers_deal_action.sql` |
| An account that Imobflix suspended | `20261229130000` | `auth/migrations/20261229130000_suspended_accounts.sql` |
| An invitation only to create an account | `20261229140000` | `auth/migrations/20261229140000_invitations_to_create_an_account.sql` |
| The day a deal is lost | `20261229150000` | `customers/migrations/20261229150000_customers_lost_on.sql` |
| The dashboards that each person arranges | `20261229160000` | `dashboards/migrations/20261229160000_dashboards.sql` |
| The links to recover a password | `20261229170000` | `auth/migrations/20261229170000_recovery_links.sql` |
| What a rent, a condominium, an IPTU or a fee was before a change | `20261229180000` | `properties/migrations/20261229180000_properties_rental_earlier_amounts.sql` |
| The properties on the site of their broker | `20261230100000` | `properties/migrations/20261230100000_properties_site_listings.sql` |
| The sites of the brokers | `20261230100000` | `sites/migrations/20261230100000_sites.sql` |
| The form of the site of a broker | `20261230100000` | `customers/migrations/20261230100000_customers_broker_site_form.sql` |
| The partner of a commission | `20261229190000` | `finance/migrations/20261229190000_commission_partners.sql` |
| The balance of each account, and the money moved between them | `20261231210000` | `finance/migrations/20261231210000_account_balances.sql` |
| The statement imports kept as a group, to be undone | `20270101110000` | `finance/migrations/20270101110000_undo_imports.sql` |
| The charges that enter the book by themselves | `20270101100000` | `finance/migrations/20270101100000_charges_that_enter.sql` |
| What finds the entries that a charge left waiting | `20270102130000` | `finance/migrations/20270102130000_waiting_charges.sql` |
| Who referred a customer, and what of it goes with a broker | `20261229160000`, `20261229160100`, `20261229160200`, `20261229160300` | `customers/migrations/20261229160000_customers_referrals.sql`, `customers/migrations/20261229160100_customers_referral_kinds_validated.sql`, `customers/migrations/20261229160200_customers_referral_authors.sql`, `customers/migrations/20261229160300_customers_departure_referrals.sql` |
| The visits of a customer to a property | `20261231110000` | `customers/migrations/20261231110000_customers_visits.sql` |
| Whether a visit happened, for the page of its property | `20270101150000` | `customers/migrations/20270101150000_customers_visit_results.sql` |
| What a customer looks for, compared with the properties | `20261231180000` | `customers/migrations/20261231180000_customers_property_searches.sql` |
| The texts of the ad by channel | `20261231190000` | `properties/migrations/20261231190000_properties_ad_texts.sql` |
| The proposals of a deal with a state | `20261231130000`, `20261231130100`, `20261231130200` | `customers/migrations/20261231130000_customers_proposals.sql`, `customers/migrations/20261231130100_customers_proposal_kinds_validated.sql`, `customers/migrations/20261231130200_customers_accepted_proposal.sql` |
| The funnel of each stage | `20270106100000` | `customers/migrations/20270106100000_customers_rent_funnel.sql` |
| What finds the open proposals for Início | `20270101130000` | `customers/migrations/20270101130000_customers_open_proposals.sql` |
| What finds the old notices to erase | `20261231160000` | `customers/migrations/20261231160000_customers_old_notices.sql` |
| The units of a development and their reservations | `20261231140000`, `20261231140100` | `properties/migrations/20261231140000_properties_units.sql`, `customers/migrations/20261231140100_customers_deal_units.sql` |
| The broker's own templates of contracts | `20261231120000` | `customers/migrations/20261231120000_customers_contract_templates.sql` |
| The review of the fees of the rentals | `20261231150000` | `finance/migrations/20261231150000_rental_fees.sql` |
| The files of a development | `20261231220000` | `properties/migrations/20261231220000_properties_development_files.sql` |
| The check of the CRECI of a broker, and who is in our team | `20261231100000` | `auth/migrations/20261231100000_creci_checks.sql` |
| Who referred a property | `20261231230000` | `properties/migrations/20261231230000_properties_referrals.sql` |
| The catalogue between brokers | `20261231170000` | `catalogue/migrations/20261231170000_catalogue.sql` |
| What ends the addresses released to an account | `20261231170100` | `auth/migrations/20261231170100_access_epoch.sql` |
| The file with the customers and deals of an account | `20270107100000`, `20270107100100` | `auth/migrations/20270107100000_account_exports.sql`, `auth/migrations/20270107100100_account_export_notice_kind.sql` |
| The morning e-mail | `20270101140000`, `20270101140100` | `auth/migrations/20270101140000_morning_emails.sql`, `auth/migrations/20270101140100_morning_email_event_kinds.sql` |
| The properties offered in the catalogue | `20261231170200` | `properties/migrations/20261231170200_properties_catalogue_offers.sql` |
| The percentage of each landlord in the transfers | `20270101120000` | `properties/migrations/20270101120000_properties_transfer_shares.sql` |
| The devices that get the reminders with the site closed | `20270105100000` | `auth/migrations/20270105100000_push_devices.sql` |
| The logo on the photos | `20270108100000` | `properties/migrations/20270108100000_properties_photo_logos.sql` |

**The own templates of the sites ("Criar modelo") bring no migration:** the table came with the sites, and `imobflix-migrate` gives the API its permissions. Going back to a version without them, with every migration above, loses nothing: a site that uses an own one appears with "Vitrine" meanwhile, and gets its own look again with the newer version, unless its broker chose another template in between.

**Turning a variable off does not undo them.** To know whether a commit has one, look for its file in that commit, on GitHub.

| Go back to | How | What is lost |
|---|---|---|
| a commit that has every migration already applied, these and any newer one | only the Git ref and **Deploy** | nothing |
| a commit from `343ee25b` on that lacks any of them | the backup from before the update, with `backup.md` or `restore-after-changes.md` | what the guide used says. Without the ones of the files and the authorizations (`20261225140000` and `20261225140100`), also every file and signed authorization of a property. Without the one of Locação, also every rental, with its people, adjustments, history and files. Without the ones of Empreendimentos, also every development, with its floor plans, price lists and images, and the link of the deals to it. Without the ones of the units, also every unit and reservation, and the unit of each deal. Without the one of the files of a development (`20261231220000`), also every one of these files. Without the one of the logos (`20270108100000`), also the logo of each account, and the photos that had it are made again without it. Without the one of the months of the rentals, also every month, with what was received, returned, deducted and transferred, the fees and the changed amounts: `backup.md` loses them, and **`restore-after-changes.md` stops with `ERROR` and applies nothing** if any month was recorded. Then choose a commit that has this migration. Without the ones of the properties of an agency, nothing more is lost while no agency has a property. If one has, `backup.md` loses whose each property is, who looks after it, the requests to change its side and which ones left with a broker, and **`restore-after-changes.md` stops with `ERROR` and applies nothing:** choose a commit that has them. Without the one of the check of the CRECI, nothing more is lost while nobody asked for one: if somebody was refused, suspended or changed the data after an approval, `restore-after-changes.md` stops with `a CRECI is barred` and applies nothing. Without the one of the suspended accounts, nothing more is lost while no account is suspended. If one is, it opens again with the site: `restore-after-changes.md` stops with `an account is suspended` and applies nothing, and `backup.md` says nothing. Follow "After a restore", in `suspend-account.md`. Without the one of the invitations to create an account, nothing more is lost: like any invitation sent after the backup, their links stop working. Without the one of the day a deal is lost, also that day, in every deal. Without the one of the dashboards, also every dashboard that a person arranged. Without the one of the links to recover a password, nothing more is lost: the ones already sent stop working, and the person asks for another. Without the ones of who referred a customer, also every referral, with its note and reasons. Without the one of who referred a property, the same of the properties, with the lines of their history that say that it changed or was removed. Without the one of the visits, also the property and the note of each visit. Without the one of what a customer looks for, also what was written down of each one. Without the one of the texts of the ad, also every one of them. Without the one of the partner of a commission, also every partner, with the entry of the share. Without the ones of the sites of the brokers, nothing more is lost while no site has an address. If one has, **`restore-after-changes.md` stops with `ERROR` and applies nothing:** choose a commit that has them. After `backup.md`, every site is lost, and whoever chooses its address later receives who opens the card of that broker. Without the ones of the proposals, also the state, the deadline and who made each one, and their answers in the history. Without the one of the templates of contracts, also every template. Without the one of the fees of the rentals, also every review, with the entries it made: after updating again, `restore-after-changes.md` does not bring them back, so check the fees in the months against the book. Without the one of the balance of each account, also every balance typed and every movement between accounts. Without the ones of the morning e-mail, also who turned it on: they do it again after updating. Without the ones of the catalogue between brokers, also everything of it: read "Going back to a version from before the catalogue" on this page first |
| a commit before `343ee25b` | never | |

**A version without `20261229180000` does not know from which month an amount changed.** It shows the rent, the condominium, the IPTU and the fee of the contract, and who pays them, also in the past months without a record, so the total, what is late and the fee of those months go up or down. Months with a record do not change, and nothing is written. After updating again, the past months of those changes stay as that version showed them, until this is done:

**Only after going back with `restore-after-changes.md`, and once this version or a newer one is on the air again,** copy from `imobflix_before`, the database put aside by that guide, what each amount was before. Do it right after the Deploy, before anybody corrects a rental, and before the day `imobflix_before` is deleted. After `backup.md` there is nothing to copy: the contract went back too. In an empty folder, on the server:

```
umask 077
docker exec -i <postgres container> psql -U imobflix -d imobflix_before -v ON_ERROR_STOP=1 -qAt > earlier-amounts.sql <<'SQL' &&
SELECT 'CREATE TEMP TABLE was (version BIGINT NOT NULL, kept JSONB NOT NULL) ON COMMIT DROP;';
SELECT format('INSERT INTO was VALUES (%L, %L);', r.version, to_jsonb(e))
  FROM properties.rental_earlier_amounts e
  JOIN properties.rentals r ON r.workspace_id = e.workspace_id AND r.id = e.rental_id
 ORDER BY e.workspace_id, e.rental_id, e.position;
SELECT $copy$
SELECT id FROM properties.rentals WHERE id IN (SELECT (kept->>'rental_id')::uuid FROM was) ORDER BY id FOR UPDATE \g /dev/null
CREATE TEMP TABLE found ON COMMIT DROP AS
SELECT DISTINCT w.kept->>'workspace_id' AS account, w.kept->>'rental_id' AS rental,
       CASE WHEN r.id IS NULL THEN 'not here'
            WHEN NOT EXISTS (SELECT FROM was k WHERE k.kept->>'rental_id' = w.kept->>'rental_id' AND NOT EXISTS (
                     SELECT FROM properties.rental_earlier_amounts e WHERE e.workspace_id = r.workspace_id AND e.rental_id = r.id AND to_jsonb(e) = k.kept))
                THEN 'already copied'
            WHEN EXISTS (SELECT FROM properties.rental_earlier_amounts e WHERE e.workspace_id = r.workspace_id AND e.rental_id = r.id)
                THEN 'refused, has changes of its own'
            WHEN r.version <> w.version THEN 'refused, changed after going back'
            ELSE 'copied' END AS result
  FROM was w LEFT JOIN properties.rentals r
    ON r.workspace_id = (w.kept->>'workspace_id')::uuid AND r.id = (w.kept->>'rental_id')::uuid;
INSERT INTO properties.rental_earlier_amounts
SELECT (jsonb_populate_record(NULL::properties.rental_earlier_amounts, w.kept)).*
  FROM was w JOIN found f ON f.rental = w.kept->>'rental_id' AND f.account = w.kept->>'workspace_id' WHERE f.result = 'copied';
UPDATE properties.rentals SET version = version + 1 WHERE id IN (SELECT rental::uuid FROM found WHERE result = 'copied');
SELECT result, account, rental FROM found ORDER BY 1, 2, 3;
SELECT 'total', result, count(*) FROM found GROUP BY result ORDER BY result;
SELECT 'CHECKED';
$copy$;
SQL
  docker exec -i <postgres container> psql -U imobflix -d imobflix -qAt -v ON_ERROR_STOP=1 --single-transaction < earlier-amounts.sql
```

**It must end with `CHECKED`.** With an `ERROR`, nothing was copied. If it says that `properties.rental_earlier_amounts` does not exist, the version on the air is still the one from before it, or the one that was left never had it. Each rental that had a change is in one line, with the account and its `id`, and the lines that start with `total` say how many had each result. **With any `refused`, there is something to do by hand:**

- `copied`: its past months show again what they showed before going back. The contract does not change, but it counts as changed now: whoever had it open is told so when saving, and opens it again.
- `already copied`: this command already ran, and nothing changed now. There is nothing to do.
- `refused, changed after going back`: somebody corrected, adjusted, renewed or ended it, or changed its control or its people, since then. What was kept no longer fits the contract, and nothing of it was copied. Tell the account: whoever looks after the rental opens it, and in **Meses** corrects each past month that shows a wrong amount, with "Mudar valores do mês".
- `refused, has changes of its own`: it was already corrected in this version, before this command. Nothing of it was copied. Do the same as in the line above.
- `not here`: the rental is not in this database, because it was lost when going back. If it was registered again, it has another `id` and none of what was kept: tell the account to check its past months, and correct them with "Mudar valores do mês".

A month that got a record after going back keeps the amounts it had then, also in a rental that was `copied`: compare it with the statement of the bank. The file has only ids and amounts: delete it at the end, with `rm earlier-amounts.sql`.

In a version without Locação nothing holds the data of who was in a rental. Both guides give the list of these people, from the copy that was put aside. **Anonymize none of the people on that list until a version with Locação is on the air and the rental is registered again.**

## 8. Backup

Daily, encrypted, copied off the server, and tested by restoring it once before real users. It is `deploy/backup.sh`, not the backup of the panel: how to turn it on, restore and test is in `backup.md`.

**Destroying the Compose service in EasyPanel removes its files.** Back up first.

## Memory of the server

Before pressing **Deploy** the first time with the memory limits, and before raising any of them. The server must have room for the most that every container of Imobflix may use:

| Container | MB |
|---|---|
| API, the site and Caddy: their limits | 1,536 + 768 + 1,280 |
| Postgres, which has no limit: measured use, with slack | 512 |
| RustFS, which has no limit: measured use, with slack | 512 |
| Evolution and its Postgres, which have no limit: a guess, not measured | 768 + 256 |
| Slack for the server | 512 |
| **Sum** | **6,144** |

Postgres and RustFS have no limit on purpose: stopped in the middle of their work, they do more harm than using more memory.

If a container stops several times within 10 seconds of starting, Docker waits longer each time before starting it again.

On the server, with only `<project>` changed (`next-deploy.md`, top):

```
ids=$(docker ps -q --filter label=com.docker.compose.project=<project>); used=0
[ -z "$ids" ] || used=$(docker stats --no-stream --format '{{.MemUsage}}' $ids | awk '{ n = $1 + 0; if ($1 ~ /GiB/) n *= 1024; if ($1 ~ /KiB/) n /= 1024; sum += n } END { printf "%d", sum }')
free=$(awk '/^MemAvailable:/ { printf "%d", $2 / 1024 }' /proc/meminfo)
echo "free now: $free MB, used by Imobflix now: $used MB, room: $((free + used)) MB"
```

**Compare the sum with `room`, not with the free memory.** What Imobflix uses now goes back to the server in the deploy, and is already in the sum: without adding it back, it would count twice. What other applications use is already out of the free memory.

Two examples, with invented numbers:

- `free now: 5900 MB, used by Imobflix now: 700 MB, room: 6600 MB`: 6,600 is more than 6,144. It fits, although 5,900 alone would not.
- `free now: 3100 MB, used by Imobflix now: 700 MB, room: 3800 MB`: it does not fit.

The API also has a limit of processor cores, `API_CPUS`, and leaving it out gives 2: its memory was measured with 2, and more cores take more memory. Docker refuses to start a container that asks for more cores than the server has, so run `nproc` too. **It must answer 2 or more.** Raise `API_CPUS` only together with a new measure of the memory.

**If `nproc` answers 1, or if `room` is below the sum, do not press Deploy: stop and ask for help.** Do not lower a limit to make it fit. Also ask for help if `used by Imobflix now` is 0 with the site on the air, because the `<project>` is wrong, or if `docker stats --no-stream` shows Evolution above 500 MB.

## Before turning on the photos of properties

Required before `PROPERTIES_ENABLED`, which also turns on Locação, in this order:

1. **The memory of the API was measured with everything at the same time,** on 2026-12-25, outside the server, with this Compose, `3g` and 2 cores: the photo that takes the most, the drawings of floor plans, files, statements, copies of the own data, passwords and reading. The peak was 1,207 MB, and it did not grow in the last 13 of the 14 rounds. The small requests that the limits allow add 131 MB: 1,338 MB. `3g` must be at least 25% above the peak, so up to 2,457 MB fits. **Ask for a new measure** if a later version changes how files or photos are received, prepared or copied, before raising `API_CPUS`, and before turning on the chat or `DEPARTURE_PACKAGES_ENABLED`, which were not in it.
2. Do "Memory of the server", above. With `3g` for the API, the sum is 7,680 MB. If it does not fit, do not turn it on: ask for help.
3. In EasyPanel, set `API_MEMORY_LIMIT=3g` in the same change as `PROPERTIES_ENABLED=true`, and press **Deploy**. One photo is prepared at a time.
4. See that the limit is in use. It must answer `3221225472 3221225472`:

   ```
   docker inspect -f '{{.HostConfig.Memory}} {{.HostConfig.MemorySwap}}' <api container>
   ```

If a photo ever takes more than the limit, the API stops and starts again by itself, up to three times, and then that photo is shown as failed. The others go on.

## Before turning on the sites of brokers

They are on by themselves, for the accounts of the list and nobody else. **Before an account enters the list,** in `deploy/compose.prod.yml` or in the panel:

1. It is the account of Luan, with invented data. **The one of a real customer waits for the lawyer,** and for our team to look at the CRECI (`creci-check.md`).
2. `PROPERTIES_ENABLED` is on, with the memory of "Before turning on the photos of properties". Without it no site exists.
3. The measure with 40 visitors passed in the version to publish: in GitHub, Actions → **Visitors of a site** → **Run workflow**. It takes some minutes, and the lines `MEASURED` say the memory and the times.
4. The id is the one of "The id of an account", in section 3. A wrong one in the panel stops the API.

**To stop every site at once:** `BROKER_SITES_ENABLED=false` in the panel, and Deploy. The pages answer 404, and nothing is erased. To take out only one account, write the list again in the panel without it. If nobody would be left, use the stop: an empty list is the same as none, and the one of the version comes back.

`frontend/e2e-stack/broker-site.spec.ts` proves the two below with the Caddyfile of production. Do them again by hand, on a stack and never on the site itself, only if that test did not run:

1. Signed in, in "Meu site", go to a missing site without reloading the page: in the console of the browser, `next.router.push("/corretor/nunca-existiu-aqui")`. The screen must say "Esta página não está disponível.", and "Voltar" must bring "Meu site" back.
2. The same with a site that was turned off. The screen must be the same.

Caddy takes out of the answer where Next sent an address, because for `/equipe` that says that the area exists. It does so for every page, and the page of a missing site is sent like that too: opened by its address it does not need those headers, and opened from inside the app it is proved only by that test.

## Before turning on the properties of agencies

This version refuses `AGENCY_PROPERTIES_ENABLED=true` outside development. When one accepts it, before setting it, and again after any restore, count the properties on the wrong kind of account: one of an agency that does not say whose it is, or one of an individual account that does. Removed ones count too:

```
docker exec <postgres container> psql -U imobflix -d imobflix -v ON_ERROR_STOP=1 -At -c "SELECT count(*) FROM properties.properties p JOIN auth.workspaces w ON w.id = p.workspace_id WHERE (w.kind = 'agency') <> (p.belongs_to IS NOT NULL)"
```

It must answer `0`. Any other number: do not turn it on, and ask for help. Nobody sees those properties, not even the owner of the account, and choosing whose they are is up to the agency, never a guess.

## The database roles

| Role | Who uses it | What it can do |
|---|---|---|
| `imobflix` | you, for backup and support | superuser |
| `imobflix_owner` | the `imobflix-migrate` service only | owns the tables, changes the schema |
| `imobflix_app` | the API | reads and writes rows, table by table (`backend/app/src/grants.sql`). It cannot change the schema, nor change or delete a stored audit record |
| `imobflix_backup` | the `imobflix-backup` service | reads everything, writes nothing. Without `POSTGRES_BACKUP_PASSWORD` it does not exist |

Limit: the API itself delivers the audit, so whoever controls the API container can stop new records from being stored and insert false ones. What is already stored stays intact.

`deploy/postgres/roles.sh` creates the last three. It may run again at any time.

- **New database:** nothing to do. Postgres runs it when the volume is empty.
- **Database that already existed**, or a new password for one of the two: set `POSTGRES_OWNER_PASSWORD` and `POSTGRES_APP_PASSWORD` and press **Deploy**. It fails, because Postgres does not know them yet: `imobflix-migrate` stops with the wrong owner password, or the API keeps restarting with the wrong app password. Then run this, which also hands the existing tables to `imobflix_owner`, and press **Deploy** again:

  ```
  docker exec <postgres container> /docker-entrypoint-initdb.d/roles.sh
  ```

- **Postgres outside this Compose (managed):** `roles.sh` needs a real superuser, which most providers do not give, and was only tested with this Compose: ask for a development task first. Whatever the provider, set `log_error_verbosity` to `terse` in its panel **before the first sign-up** and confirm with `SHOW log_error_verbosity`. If it does not allow that, do not use it: its logs would keep CPFs, e-mails and phones.

## Container restrictions

Our services and both databases run with a read-only disk, no Linux capability and `no-new-privileges`. They write only to their volumes and to memory. Exceptions:

- `imobflix-caddy` keeps `NET_BIND_SERVICE`, to listen on port 80.
- `imobflix-evolution` has only `no-new-privileges`: its image runs as root and writes inside its own folders. It is on a separate network, without access to our database or files.

## The backup service

**Not in use yet:** the backup of today is the script of `backup.md`, and this service was only rehearsed with an invented storage, never with B2 itself. Leave its variables out until this section says otherwise.

`imobflix-backup` copies the database and the files, encrypted, every day at 03:30 of Brasília. If it starts and the copy of the day is missing, it makes it right away. Its log, in EasyPanel, says `cópia: desligada`, `cópia: ligada`, `backup finished` or `ERRO`, with the name of what is missing. **`backup finished` is only for a copy with every file that the database mentions.** The mark `complete` says the same: each of those files was read whole. It does not say that the content is the right one: a file changed or damaged in the storage, and still delivered, passes. A backup that is badly set never stops the site.

| Variable | Value |
|---|---|
| `COMPOSE_PROFILES` | `backup`. Without it the service does not exist, and a Deploy downloads nothing of it |
| `BACKUP_REPOSITORY` | `s3:https://<endpoint>/<bucket>` |
| `BACKUP_PASSWORD` | the password of the copies. Without it nobody opens them: password manager first, panel after |
| `BACKUP_KEY_ID`, `BACKUP_KEY_SECRET` | the key that writes and does not erase: password manager first, panel after |
| `BACKUP_FILES_SECRET` | a new secret: the key that only reads the files of the site, created by the Deploy |
| `BACKUP_RESEND_KEY` | a key of Resend only for this. The e-mails go from `EMAIL_FROM` to `ALERT_EMAIL` |
| `BACKUP_KEEP_DAYS` | optional: 7 or more. Empty deletes nothing. The last complete copy stays 14 days more while the new ones miss files |
| `BACKUP_NOW` | optional: any new word asks for one more copy, now. See "A copy before a new version", below |

- **To turn it on,** fill in `COMPOSE_PROFILES` and the six variables, and press **Deploy**. **It is only on when `imobflix-backup` shows up in EasyPanel and its log says `backup finished`.** Without `COMPOSE_PROFILES`, or with another word in it, the service does not exist and nothing warns you. From then on, a Monday without the e-mail "Resumo semanal do backup" means that the backup stopped.
- **A copy before a new version: ask for it before the PR enters `main`.** A Deploy takes the newest `main`, and the copy waits for the migration: asked for after the merge, it comes out already in the new version, and does not take you back.
  1. Before the merge, write a new word in `BACKUP_NOW` and press **Deploy**.
  2. Wait for `backup finished`, with that word, in the log. With `ERRO`, do not merge. A word that made an incomplete copy is used up: after the repair, write another one.
  3. Only then merge the PR, and press **Deploy** again. Publish soon after the copy: what is saved in between is not in it.
- **After a copy that was cut,** by a Deploy, a restart or a server that went down, the next `backup finished` may take some 45 minutes, and the log repeats `repository is already locked`. The copy itself is made before that: what waits is its mark, and the clean-up. **Do not press Deploy meanwhile:** the copy would stay without the mark, as one that was not checked, and another one is made when the service starts. After three without the mark since 03:30, no other is made until the next 03:30, and the e-mail "Cópia não conferida" says so. A new word in `BACKUP_NOW` tries again before that. **What nothing warns about on the same day:** a service that dies and does not come back. Only the missing summary of Monday tells it.
- **One that fails is tried three times,** 3 minutes apart, before the e-mail. If the e-mail says that only the clean-up failed, the copy was made.
- **"Cópia incompleta: faltam arquivos":** the copy was made, with the whole database, and the storage of the site lost some files. It comes every day until it is solved, and says until when the last complete copy stays. **Solve it before that day.** Each line `falta:` in the log has the kind of file and the ids of who mentions it, never a name; from 50 on, only the total. Whoever has the terminal gets the lost files back with "Files that the storage lost", in `backup.md`.
- **"Cópia não conferida":** the copy was made, but nobody knows whether it misses a file, because the database did not answer or the check itself failed. The reason is in the log, after `não deu para conferir`. If the next day says the same, ask for help.
- **To turn it off,** empty `BACKUP_REPOSITORY` and `BACKUP_PASSWORD` and the other four, press **Deploy**, and see `cópia: desligada`. Only then take `COMPOSE_PROFILES` out: without it first, the Deploy leaves the old container running, still copying. **With the backup on, do all of this before going back to an older version only by the Git ref. If a copy comes back too, do not:** it empties what opens the copies, so start with "With a copy of the backup service", in `backup.md`. With neither, the container stays running, no longer finds the database, and sends "O backup falhou" every day, without any copy.
- **It needs a database created with `POSTGRES_BACKUP_PASSWORD`.** In an older one it ends with `ERRO` and says why.
- **Nothing is written in the clear:** the database and the files go in one stream to restic. A copy that stops halfway does not exist.
- **It only reaches Postgres and the storage of the files,** in a network of its own, and has no access to Docker.

## Decisions behind this setup

- **Every service name starts with `imobflix-`.** EasyPanel puts services that have a domain on a network shared with every project on the server. With the plain name `web`, the first deploy (22/12/2026) showed the sign-in page of another project.
- **`/api/webhooks/*` is 404 on the public site.** Evolution runs in the same Compose project and calls `http://imobflix-api:8080` directly, so the webhook works without being public. It also checks a JWT.
- **Caddy replaces `X-Forwarded-For`** with the address EasyPanel reports, and the API trusts only Caddy. Caddy believes that header from any private address, so another container on the EasyPanel network could forge one: run nothing untrusted on this server. Evolution is on a separate network and cannot reach Caddy, Postgres or RustFS through ours. `EASYPANEL_PROXY` closes this (section 5).
- **The site only answers GET and HEAD**, with at most 1 KB sent. A form sent before its page was ready (POST) opens the same page again, empty, and Caddy does not pass on what was in it. Any other method gets 405: what is sent goes to `/api`. A page that needs another method, such as a server action or a `route.ts`, needs a change in the Caddyfile first.
- **Caddy gives 150 seconds for a whole request to arrive**, the body included. The API ends an upload before that (`FILE_UPLOAD_SECONDS`).
- **A change in the Caddyfile only reaches the air when Caddy is created again,** and a deploy does that because `CADDYFILE_SHA256`, in `compose.prod.yml`, changes with it. The CI refuses one without the other, and says what to write.
- **Caddy opens a connection to the API for each request.** The API closes the one it answered before reading the whole body, and a POST sent on it at that moment would be a 502. Caddy never sends a POST twice.
- **It does the same with the site,** so that its container stops by itself. Next.js ends only when every connection is closed. With connections kept open, one that Caddy opened and never used held it until Docker killed it, 10 seconds later. The answers in progress still have 5 seconds to end (`stop_grace_period`): a page or a file that takes longer, on a slow network, is cut, and loading it again after the deploy brings it. Nothing that was being saved goes through this container.
- **Why Caddy answered 502 or 504 is in its log,** in the lines with `http.log.error`, without the address, the headers or the visitor. After a 504 the API may write nothing: it was cut. A query that took more than 1 second and ended is in the log of the API, with its route and without its values.
- **Caddy waits 60 s for the API.** A sign-up can take about 46 s, when both providers are slow. A proxy in front with a shorter limit would break it.
- **There is no general limit of requests per address.** The limits of the API are on what is costly or sensitive, such as signing in, codes and files. A flood of simple requests is stopped at the firewall of the server or in front of it, not here.
