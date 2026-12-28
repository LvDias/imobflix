# Next deploy

For Luan, in the order to run. Part 1 updates the environment that is on the air, whatever its version. Part 2 is for when real data comes in. The details of each step are in `deploy.md`.

**Before anything else, write down the commit that is on the air:** in EasyPanel, the Compose service, the Git source and its last deploy. **Commit of PR 229:** `3241a292a`. **Commit of PR 230:** `9e2ffe37e`. **Commit of the next batch (PR 241):** `942631faa`. **Commits to write here when each one is published, and in its list below:** the joined version (PR 239), `8ec866388`. If one of them is on the air, its list is "From the version of PR 229", "From the version of PR 230", "From the joined version" or "From the version of the next batch", in "What changes". On 2026-12-27, at 10:37, it was still PR 216 (`bfb37419`), which has its own list. **The commit that you write down is the one to go back to, always with the copy.** **Never go back to a commit before `343ee25b`:** it would connect the former volumes again (`deploy.md`, section 7). This page covers updating from the next batch, from the joined version and from the ones of PR 230, 229, 216 (`bfb37419`), 215, 214, 213 (`d01b4948`), 210 (`fbac0548`), 209 (`525bafa9`), 208, 207, 188 and 182, each in one Deploy, and from three older ones: `22e0d4ad`, the `main` before this version, `343ee25b`, and `07fa991c`, from the branch `deploy/varias-contas`.

**Make a copy before pressing Deploy** (step 2 of part 1), from whatever version you leave:

- **Going back without the copy takes the site down.** This version has 40 migrations that the one of PR 210 does not know, 38 of them not even the ones of PR 213 to 216, nor the one of PR 229, 31 not even the one of PR 230, 19 not even the joined version, and 12 not even the next batch: the previous version refuses the database, and the site stays out. Nothing is lost by that: choose this version again as the Git ref and press **Deploy**, and the site comes back as it was.
- **Going back with the copy loses what was created after it:** the accounts, the invitations and the customers, among the rest. Whoever created an account creates it again: with the sign-ups closed, by the same link when the invitation is from before the copy, and by a new invitation when it is from after. Whoever entered a team needs a new invitation. With `backup.md`, every pending invitation is cancelled: send them again.
- **The links to recover a password sent before the Deploy stop working,** except when the version on the air is the one of PR 213 to 216, 229 or 230, the joined one or the one of the next batch. The person asks for another one. Whoever asked for three within the last hour waits until one hour after the first.

With real data the copy is mandatory. With only test data, whoever deploys may skip it, knowing that then the only ways out are a new version or starting from zero.

**Before pressing Deploy, two variables in EasyPanel,** row "Sign-ups", below:

- `SIGN_UP_OPEN`, with `true` or `false`. Without it the Deploy stops.
- `OWN_ACCOUNT_INVITERS`, with the id of the account of Luan, when `SIGN_UP_OPEN` is `false`. It looks like `019b0000-0000-7000-8000-000000000001`: 36 characters, with no quotes and no comma at the end. **Without it, every individual account may invite somebody to create an account of their own. With a value that is not an id, the site stays down** until it is corrected.

Deploy the latest `main`, with its CI green. The API and the screens go out together, from the same commit. Keep automatic deploy off, if EasyPanel offers it.

`<project>` below is the name EasyPanel gave to the Compose project. Find it on the server and write it down:

```
docker ps --format '{{.Names}}  {{.Label "com.docker.compose.project"}}' | grep imobflix
```

`<postgres container>` is always the one of the service `imobflix-postgres`. The other Postgres, of `imobflix-evolution-postgres`, belongs to the WhatsApp: no step here uses it.

## What changes

Compared with `343ee25b`. From `22e0d4ad` it is the same, with fewer migrations: how many is in that row. What starts with **From `07fa991c`** is only for when that is the commit you wrote down. From an older version there is more: read the PRs in between.

**From the version of PR 182, in one Deploy, start here.** The commit on the air says `Merge pull request #182`. Of the lists below, only what they say of the screens is for this case, and what this one names. Of the table, only the rows "Sign-ups", "What stays off" and "Time down" count:

- **44 migrations:** an empty column in the accounts, for the ones that Imobflix suspends; an invitation may have no role, when it is only to create an account; an empty column in the deals, for the day one is lost; a table, which starts empty, for the dashboards that each person arranges; another one, also empty, for the links to recover a password; another one, also empty, for what a rent, a condominium, an IPTU, who pays them or a fee was before a change that counts only from a month on; the 7 of the list of PR 229; the 12 of the list of PR 230; the 7 of the list of the joined version; and the 12 of the list of the next batch. No row changes its content, and the deals lost before stay without a day.
- **`SIGN_UP_OPEN` has to be in the panel before the Deploy,** with exactly `true` or `false`. If it is already there, it stays. With `false`, `OWN_ACCOUNT_INVITERS` goes in too. No other new variable does: leave out `COMPOSE_PROFILES`, `POSTGRES_BACKUP_PASSWORD` and the ones that start with `BACKUP_` too, and the service of the backup stays off.
- **Leave the other variables as they are in the panel.** If Imóveis is on, `PROPERTIES_ENABLED`, `API_MEMORY_LIMIT` and `PROPERTY_PHOTOS_TOTAL_GB` stay: without the first one it goes off.
- **Created again, with the same volumes:** `imobflix-postgres`, `imobflix-rustfs` and its key, `imobflix-migrate`, `imobflix-api`, `imobflix-web` and `imobflix-caddy`. The two of the WhatsApp (Evolution) stay as they are. `imobflix-evolution-instance` is new: it looks for the WhatsApp instance, and stops. That is expected.
- **The site is down for about 15 seconds:** 13 in the rehearsal, with little data and the images ready. It may be some 10 more if somebody is opening a page: the site of before may take that long to stop, in this Deploy only. Do not press **Deploy** again meanwhile.
- **The partner of a commission shows from the first day,** as the list of PR 229 says.
- **An e-mail may arrive twice, once:** the ones that the list of PR 188 names.
- In step 7 of part 1, start at "Two more conditions".
- **Going back needs the copy of step 2,** finished before this Deploy. Only choosing the commit of PR 182 as the Git ref takes the site down: its `imobflix-migrate` refuses the updated database, and the API does not start. With the copy, `backup.md` loses what was written after it, and `restore-after-changes.md` says what it keeps. In both, every dashboard and the day of each loss are lost. If an account was suspended, see `suspend-account.md` first. Without a copy, the only ways out are a new version or starting from zero.

**From the version of the next batch, this is all there is, and of the table below only the row "What stays off" counts.** It is the one that brought together the balance of each account, who referred a property, what a customer looks for, the texts of the ad and the catalogue between brokers. **Its commit:** `942631faa`, PR 241. Whoever merges checks this list in git: if something else changes `deploy/`, a migration or a variable, it goes in here first.

- **On by themselves, with nothing to fill in.** `false` in the panel turns one off, without erasing. What needs Imóveis shows only where it is on (`PROPERTIES_ENABLED`):
  - **Customers:** the funnel of rentals ("Vendas" and "Aluguel" in Negócios, each with its own stages in Configurações); the address of the property and the amounts in words in the templates of contracts, which shows only with `CONTRACT_TEMPLATES_ENABLED` too; the open proposals on Início ("Propostas abertas"), only with `PROPOSALS_ENABLED` too; the agreed fee of the authorization when a deal is closed ("Honorários na autorização"), only with `PROPERTIES_ENABLED` too; and "Visitas" in the page of a property, only with `VISITS_ENABLED` and `PROPERTIES_ENABLED` too.
  - **Imóveis:** the search by the name of the owner; and the percentage of each landlord with the transfer proposed for each one, only with `RENTAL_MONTHS_ENABLED` too.
  - **Financeiro:** undoing a whole statement import ("Desfazer importação"), and the charges that enter the book by themselves ("Lançar sozinha no dia do vencimento").
  - **Segurança:** the morning e-mail ("E-mail da manhã"), which each person turns on. **Before many people use it, see the daily limit of the e-mail plan:** the access codes go by the same one. And the file with the customers and deals of the account ("Baixar clientes e negócios"), only for the owner of an individual account.
  - **Agenda:** the reminders with Imobflix closed ("Com o Imobflix fechado"), in the popup of the bell and in "Avisos da agenda", in Configurações. They need no key, and nobody gets one before turning it on in each device. From now on, Imobflix added to the home screen of a phone opens as an app of its own: on an iPhone, open a file, a printed page and the e-mail code there, and see that there is a way back ("Not proved yet", in `docs/product/reminders.md`). The server has to reach the push services of the browsers; `deploy.md` names them.
- **The public site of a broker ("Meu site"), only for the accounts that the version brings in `BROKER_SITES_WORKSPACES`,** in `deploy/compose.prod.yml`, and only with `PROPERTIES_ENABLED`. **With that list empty, it shows to nobody.** This counts over any line below that says the sites are off or that `BROKER_SITES_ENABLED` stops the API. **To stop every site: `BROKER_SITES_ENABLED=false`, and Deploy.** Emptying the list in the panel stops nothing: the one of the version comes back. Before an account enters the list: "Before turning on the sites of brokers", in `deploy.md`.
- **Two things are kept from the first day, also with their function off:** each statement import as a group, and, in a visit completed as happened, which line of the history is its result. What was done before this version has neither.
- **12 migrations.** No row changes its content, and none was in a rehearsal of this Deploy, nor had its time measured:
  - **Finance, 3:** two columns in the recurring charges, false and empty in all of them, with a check that reads them all (`20270101100000`); two tables, which start empty, for the imports kept to be undone (`20270101110000`); and an index in the entries, for the ones that a charge left waiting (`20270102130000`): it reads every entry, and nobody saves one while it is made.
  - **Properties, 1:** two empty columns, one in the people of the rentals, with two checks that read them all, and one in the rentals (`20270101120000`).
  - **Customers, 3:** an index in the history of the customers for the open proposals, which starts empty (`20270101130000`): it reads the whole history, and nobody saves there while it is made; an empty column in the follow-ups with an index, which reads every follow-up (`20270101150000`); and a column in the stages, "sale" in all of them, with its two unique indexes made again (`20270106100000`). **After the first rental stage exists, an image from before this one would read both funnels as one:** turn it off with the variable instead.
  - **The person, 3:** a table, which starts empty, for the devices that get the reminders (`20270105100000`); another one, also empty, for who wants the morning e-mail, and two more kinds in the record of the person (`20270101140000`); then a check that reads the whole record (`20270101140100`).
  - **The file of the account, 2:** a table, which starts empty, and one more kind of security notice (`20270107100000`); then a check that reads the notices still to be sent (`20270107100100`).
- **12 new variables, and none goes in now:** `RENT_FUNNEL_ENABLED`, `PUSH_NOTICES_ENABLED`, `CONTRACT_EXTRA_FIELDS_ENABLED`, `PROPOSALS_ON_HOME_ENABLED`, `AUTHORIZATION_FEE_HINT_ENABLED`, `PROPERTY_VISITS_ENABLED`, `OWNER_SEARCH_ENABLED`, `TRANSFER_SHARES_ENABLED`, `UNDO_IMPORT_ENABLED`, `AUTO_CHARGES_ENABLED`, `MORNING_EMAIL_ENABLED` and `ACCOUNT_EXPORT_ENABLED`. All come on by themselves. Leave every other variable as it is in the panel.
- **Created again:** `imobflix-migrate`, `imobflix-api`, `imobflix-web` and `imobflix-caddy`, whose Caddyfile changed. The site is down for some seconds, which were not measured from this version. Who is signed in stays signed in, and the links and invitations already sent go on working.
- In step 7 of part 1, start at "Two more conditions".
- **Check after,** besides step 8 of part 1: a new charge has "Lançar sozinha no dia do vencimento", Segurança has "E-mail da manhã", off for each person, and "Baixar clientes e negócios", Negócios has "Vendas" and "Aluguel", the bell of the Agenda has "Com o Imobflix fechado", and the line `settings in force` ("After every Deploy, read what counts", in `deploy.md`, section 3) says `rent_funnel="on"`, `notices_to_devices="on"`, `contract_extra_fields="on"`, `proposals_on_home="on"`, `undo_import="on"`, `auto_charges="on"`, `morning_email="on"` and `account_export="on"`; with Imóveis on, also `authorization_fee_hint="on"`, `property_visits="on"`, `owner_search="on"`, `transfer_shares="on"` and `broker_sites="on"`, with the number of accounts of the list in `broker_sites_accounts`. "Meu site" is in the menu of those accounts, and in no other.
- **Going back needs the copy of step 2,** finished before this Deploy, and the commit is `942631faa`. Only choosing it as the Git ref takes the site down, as the list of PR 230 says. With the copy, `backup.md` loses everything that was written after it, and `restore-after-changes.md` says what it keeps. What was typed in the new functions is lost too.

**From the joined version, everything in the list of the next batch, and what is here, and of the table below only the row "What stays off" counts.** It is the one that brought together the public sites of the brokers, the templates of contracts, the proposals, the fees of the rentals, the units and the files of a development, and the check of the CRECI. **Its commit, to write here when it is published:** `8ec866388`. Whoever merges checks this list in git: if something else changes `deploy/`, a migration or a variable, it goes in here first.

- **On by themselves, with nothing to fill in:** the balance of each account in Financeiro; and, where Imóveis is on (`PROPERTIES_ENABLED`), who referred a property ("Indicado por", in a property, and "Imóveis indicados", in a customer), what a customer looks for ("O que procura", "Imóveis que combinam" and "Quem procura um imóvel como este") and the texts of the ad by channel ("Textos do anúncio"). `false` in the panel turns one off, without erasing. **The catalogue between brokers ("Catálogo") comes in off,** because this version refuses it in production.
- **7 migrations more.** No row changes its content:
  - **Finance, 1:** two tables, which start empty, for the balances typed and the money moved between accounts, one index in the entries, and one empty column there (`20261231210000`). **The index reads every entry, and until it is made nobody reads or saves one.** The API is already stopped then, so what grows is the time down. **Time of the index, on a test machine with 4 cores:** 1.4 seconds with 1 million entries and 2.4 with 5 million. The server may take longer. A local database that ran the first version of this file refuses it (`was previously applied but has been modified`), and has to be created again. No server has it.
  - **Customers, 1:** a table, which starts empty, for what each customer looks for (`20261231180000`).
  - **The catalogue, 1:** its module, with seven tables that start empty (`20261231170000`).
  - **The person, 1:** a column in the accounts, zero in all of them (`20261231170100`). Whoever uses the site waits while it is added.
  - **Properties, 3:** four tables that start empty, for the offers of the catalogue, who sees each one and their photos, and an index and a rule in the tables of the properties on a site, which are empty while the sites are out (`20261231170200`); a table, which starts empty, for the texts of the ad (`20261231190000`); and, for who referred a property, another one, also empty, and two empty columns in the history of the properties, with an index and a check that reads the whole history (`20261231230000`).
  - **The numbers of the ones of the catalogue in the properties and of the texts of the ad are lower than one that is already there, and that is expected:** `imobflix-migrate` applies every one that is missing. On the same machine, with 1 million rows, the one of who referred a property took 1.3 seconds and the others less than 12 ms each, and the API was out for 3.7 seconds. Going back was rehearsed with little data: by `backup.md`, with nobody using the site in between, the API was out for 5.6 seconds and the screens for 0.6; by `restore-after-changes.md`, the site was out for 16.9 seconds. Not rehearsed by `backup.md`: putting the files of the copy back, because none had been erased.
- **10 new variables more, and none goes in now:** `ACCOUNT_BALANCES_ENABLED`, `PROPERTY_MATCH_ENABLED`, `AD_TEXTS_ENABLED`, `CATALOGUE_ENABLED`, with which the API does not start, `CATALOGUE_WORKSPACES` and the five numbers `CATALOGUE_…_PER_…`. The first three come on by themselves. Leave every other variable as it is in the panel.
- **Created again:** `imobflix-migrate`, `imobflix-api` and `imobflix-web`. Caddy stays as it is. On the test machine the API was out for 1.1 seconds with 100 thousand rows, 3.7 with 1 million and 4.5 with 5 million. The server may take longer. Who is signed in stays signed in, and the links and invitations already sent go on working.
- In step 7 of part 1, start at "Two more conditions".
- **Check after,** besides step 8 of part 1: Financeiro → Ajustes has "Saldo das contas", with Imóveis on a property has "Indicado por" and a customer has "O que procura", `/imoveis/catalogo` shows the page of an address that does not exist, also signed in, and the line `settings in force` ("After every Deploy, read what counts", in `deploy.md`, section 3) says `account_balances="on"`, `referrals="on"`, `catalogue="off" catalogue_accounts=0` and, with Imóveis on, `property_match="on"` and `ad_texts="on"`.
- **Going back needs the copy of step 2,** finished before this Deploy, and the commit is `8ec866388`. Only choosing it as the Git ref takes the site down, as the list of PR 230 says. With the copy, `backup.md` loses everything that was written after it, and `restore-after-changes.md` says what it keeps. What was typed in the new functions is lost too.

**From the version of PR 230, everything in the lists of the next batch and of the joined version, and what is here, and of the table below only the row "What stays off" counts.** The commit on the air says `Merge pull request #230`. **Its commit, to write here when it is published:** `9e2ffe37e`. Whoever merges checks this list in git: if something else changes `deploy/`, a migration or a variable, it goes in here first.

- **Three things new show from the first day, with no variable. The first,** at the top of **Início**, "Contatos novos pelo site", for who may see the customers, only while somebody who wrote through a form in the last 7 days waits for an answer. If its reading fails, the error shows there too.
- **The second, calmer screens, with no variable and nothing in the database:** new cards and filters in the dashboards; a transfer, an expense paid with personal money, the partner of a commission, a loan, a charge and the authorization of a property are registered in steps; the page of a development, the place of a property and the contacts of the profile keep what is rarely used in closed rows. Those of properties and developments show only where these areas are on. **Agenda opens in a calendar,** and the list of follow-ups is in the tab beside it. The addresses and what each form sends stay the same.
- **The third, reminders with sound, with no variable:** a card "Avisos com som" in the Agenda, until each person answers on each device, and "Avisos da agenda" in Configurações. Nothing sounds nor shows before the person turns it on there.
- **On by themselves from PR 237, with nothing to fill in:** where Imóveis is on (`PROPERTIES_ENABLED`), Empreendimentos with its units and reservations, and the months of the rentals with their fees in Financeiro; and everywhere, the templates of contracts, who referred a customer, visits, and proposals with a state. This counts over any line below that says they are off. `false` in the panel turns one off, without erasing.
- **In the profile, with no variable:** the cities are suggested as one types, and the common specialties are chosen by a touch.
- **Nothing else new shows, in any screen, while the variables below are out.** What came in switched off in PR 232: the public sites of the brokers ("Meu site"), the check of a CRECI by our team ("Conferência do CRECI" in the profile, and `/equipe`, an address that does not exist, for us too), the templates of contracts, the proposals of a deal with a state, the fees of the rentals in Financeiro, and the units of a development with their reservations. The files of a development have no variable of their own: they show only with `DEVELOPMENTS_ENABLED`. With `DEPARTURES_ENABLED`, also out, who does not accept new terms may still leave an agency. The lines "Proposta" of today stay as they are.
- **12 migrations more.** No row changes its content:
  - **The person, 1:** five tables, which start empty, for who is in our team, when each one entered, the checks, what happened to each and who opened it, and one more kind in the notices (`20261231100000`).
  - **Customers, 6:** a column in the forms, false in all of them, that says which one is of the site of a broker, and an empty table for the notices of who writes there (`20261230100000`); an empty table for the templates of contracts (`20261231120000`); one more kind of line in the history of a customer, its check, which reads the whole history, and an index in the same table, which starts empty (`20261231130000`, `20261231130100`, `20261231130200`): while the index is made, nobody saves in that history; and an empty column in the deals, with the check that a unit comes with its floor plan, and two more kinds in the check of what a request to erase takes (`20261231140100`): it reads every deal and every line of `confirmed_erasures`, and whoever saves a deal waits meanwhile.
  - **Properties, 3,** all of tables that start empty: the ones on the site of their broker and their photos (`20261230100000`), the units of a development, their reservations and their history (`20261231140000`), and the files of a development (`20261231220000`).
  - **Finance, 1:** an empty table for the review of the fees of the rentals, and one more origin of an entry (`20261231150000`). It reads every entry, and the finance waits meanwhile.
  - **The sites, 1:** four empty tables, for the sites, their addresses, the addresses that nobody may choose again and the own templates (`20261230100000`).
  - **The six of the customers have numbers lower than the last one that is already there, and that is expected:** `imobflix-migrate` applies every one that is missing. In the rehearsal of 2026-12-27, a new database and the one of PR 230 ended with the same schema. With 1 million entries and 1 million lines of history, the 12 took 1.7 seconds, and held the entries for 0.6 and the history for 0.1; `customers.deals` and `customers.confirmed_erasures` had almost no rows, so nothing was proved of them. A server with other systems may take longer.
- **9 new variables more, and none goes in now:** `BROKER_SITES_ENABLED` and `CRECI_REVIEW_ENABLED`, with any of which the API does not start, `BROKER_SITES_WORKSPACES`, `BROKER_SITES_INDEXED`, `CRECI_REVIEW_WORKSPACES`, `CONTRACT_TEMPLATES_ENABLED`, `PROPOSALS_ENABLED`, `RENTAL_FEES_ENABLED` and `DEVELOPMENT_UNITS_ENABLED`; these last four come on by themselves from PR 237. The fees recorded in the months while `RENTAL_FEES_ENABLED` is out never go to a review. Leave every other variable as it is in the panel, `SIGN_UP_OPEN` and `OWN_ACCOUNT_INVITERS` included.
- **Created again:** `imobflix-migrate`, `imobflix-api`, `imobflix-web`, which now has a fixed address in the private network, and `imobflix-caddy`, whose Caddyfile changed. The site is down for some seconds: about 7 in the rehearsal, with little data and the images ready. Who is signed in stays signed in, and the links and invitations already sent go on working.
- In step 7 of part 1, start at "Two more conditions".
- **Check after,** besides step 8 of part 1: check 9 of section 4 of `deploy.md`, that the server of the pages reaches the API. Início opens, with "Contatos novos pelo site" only if somebody waits. "Meu site" is not in the menu, `/equipe` shows the page of an address that does not exist, also signed in, and a deal has the block "Propostas". The line `settings in force` ("After every Deploy, read what counts", in `deploy.md`, section 3) says `broker_sites="off"`, `creci_review="off"`, `contract_templates="on"` and `proposals="on"`; with Imóveis on, also `rental_fees="on"` and `development_units="on"`.
- **Going back needs the copy of step 2,** finished before this Deploy, and the commit is `9e2ffe37e`. Only choosing it as the Git ref takes the site down: its `imobflix-migrate` refuses the updated database, with `was previously applied but is missing` in the log, and the API does not start. Choose this version again, press **Deploy**, and the site comes back. With the copy, `backup.md` loses everything that was written after it, and `restore-after-changes.md` says what it keeps: **both lose the customers and the deals created after the copy,** and the second one signs everybody out. In the rehearsal, with the commands ready, the site was down for about 11 and 17 seconds: take that as the least, because a person who reads and types takes much longer. Nothing of this list is lost while the variables are out.

**From the version of PR 229, everything in the list of PR 230, and what is here, and of the table below only the row "What stays off" counts.** The commit on the air says `Merge pull request #229` (`3241a292a`), and **that is the commit to go back to, with the copy, in the place of the one of PR 230:**

- **New from the first day, with no variable:** in **Financeiro → Comissões**, a confirmed commission has "Dividir com parceiro", for who opens its book. The share of another broker becomes a planned expense of that book. The commissions that already exist keep the same entries and the same numbers.
- **7 migrations more:** four of who referred a customer: a table, which starts empty, two more kinds of line in the history of a customer, a mark in that table, and another table, also empty, for what of it goes with a broker who leaves; one of the partner of a commission: six empty columns in the commissions, and one more origin of an entry; one of the visits: three columns in the follow-ups; and one with two indexes, to find the old notices to who brought a customer. No row changes its content, except that mark, and only where a referral already exists: here there is none. In the rehearsal, with 500,000 invented lines of history, the first two took less than one second. The others were not in it. The one of the partner reads every commission and every entry: with much data, its time was not measured.
- **3 new variables more, and none goes in now:** `REFERRALS_ENABLED` and `VISITS_ENABLED`, which come on by themselves from PR 237, and `OWNER_NOTICE_RETENTION_DAYS`, without which no old notice is erased by time.
- **Check after,** besides what the list of PR 230 says: a commission confirmed before has the same entries and the same amounts, and shows "Dividir com parceiro". A customer has "Indicado por", and there is "Marcar visita": both come on by themselves from PR 237. The line `settings in force` ("After every Deploy, read what counts", in `deploy.md`, section 3) says `referrals="on"`, `visits="on"` and `owner_notices_kept_days=all`.
- **Going back, with the copy:** in both guides, the partners of a commission recorded after the copy are lost, and so is what of the referrals and of the visits that version has no place for.

**From the version of PR 216 (`bfb37419`), on the air since 2026-12-27, everything in the lists of PR 230 and of PR 229, and what is here.** The commit on the air says `Merge pull request #216`, and **`bfb37419` is the commit to go back to, with the copy, in the place of the one of PR 229:**

- **Painel:** each person may have up to ten, start one from a ready arrangement, from a copy or empty, name it, switch, erase it and choose which one opens first on that device. The panel that somebody already arranged stays as it is. "Voltar ao painel pronto" left: "Excluir painel", in "Opções", erases one, and the ready one is in "Novo painel".
- **Financeiro:** "Baixar em planilha", in Lançamentos and in Fluxo de caixa, saves what the filters or the year show. Lançamentos goes up to 5.000 in one file.
- **Imóveis, where it is on, from PR 219:** a property opens with its notices and the place of its photos together, so the buttons no longer move under the finger.
- **Empreendimentos, on since PR 237:** "Nova tabela" adjusts the prices by a percentage, and "Simular parcelas" divides the price of a floor plan. Texts of both wait for the legal review: until then, they are not shown to a real customer.
- **Terms and privacy pages:** "Licenças de terceiros", from PR 218.
- **PR 217** changes only the guides to restore, and **PR 221** makes the site stop by itself in a Deploy.
- **Caddy and the site have one more change:** Caddy no longer keeps connections to the site open, and the site has 5 seconds to stop. The site is down for some seconds: 2 in the rehearsal, with invented data and the images ready, before that change and with only the first two migrations. It may be a few more, and the site of before may still take some 10 seconds to stop, in this Deploy only.
- **Going back, with the copy:** `backup.md` also loses the panels created or changed after it, and `restore-after-changes.md` keeps them. That version shows only the oldest panel of each person: the others stay saved.

**From the version of PR 215, 214 or 213, everything in the lists of PR 230, of PR 229 and of PR 216, and what is here.** The commit on the air says the number of one of them (`d01b4948` is PR 213), and **that is the commit to go back to, with the copy, in the place of `bfb37419`:**

- **The screens:** the place to send a file shows a small preview of it, in a customer, a deal, a property and a rental, and so does each saved file in the list. Each preview of a saved file is in the audit, as "Viu a prévia"; what was "Consultou" for a file is now "Abriu", also in the records of before. From PR 215, only what is about the saved files is new.
- **The API, from PR 213:** two changes at the same time to customers that were merged no longer end with one of them refused.
- **Caddy, from PR 213 or 214:** its Caddyfile also lets the preview of a PDF show up.
- **Time down:** about 7 seconds in the rehearsal from PR 213, with the same limits as the one of PR 216.

**From the version of PR 210, 209 or 208, this is all there is, and of the table below only the rows "Sign-ups" and "What stays off" count.** The commit on the air says `Merge pull request #210` (`fbac0548`), `Merge pull request #209` (`525bafa9`) or `Merge pull request #208`. **Best from PR 209, with PR 210 and this version in the same Deploy:** the site goes down only once. Whoever merges checks this list in git: if something else changes `deploy/`, a migration or a variable, it goes in here first.

- **From any of the three,** the partner of a commission, in the list of PR 229, and the screens in the lists of PR 216 and of PR 215, above, come too.
- **From PR 209,** what PR 210 changed in the screens comes too, and from PR 208 also what PR 209 did: it is in each PR. Neither has a migration or a variable.
- **40 migrations, from any of the three:** a table, which starts empty, for the links to recover a password; another one, also empty, for what a rent, a condominium, an IPTU, who pays them or a fee was before a change that counts only from a month on; the 7 of the list of PR 229; the 12 of the list of PR 230; the 7 of the list of the joined version; and the 12 of the list of the next batch. No row changes its content.
- **1 new variable to set before the Deploy:** `OWN_ACCOUNT_INVITERS`, when `SIGN_UP_OPEN` is `false`. How to get the id, and how to check it afterwards, is in the row "Sign-ups".
- **Leave the other variables as they are in the panel.** If Imóveis is on, `PROPERTIES_ENABLED`, `API_MEMORY_LIMIT` and `PROPERTY_PHOTOS_TOTAL_GB` stay: without the first one it goes off. `SIGN_UP_OPEN` stays too: without it the Deploy stops. If the service of the backup is on, its variables stay as well.
- **The links to recover a password sent before the Deploy stop working.** The new ones are valid for 90 minutes. Who is signed in stays signed in, and the invitations already sent go on working.
- **Created again:** `imobflix-migrate`, `imobflix-api`, `imobflix-web`, which now has a fixed address in the private network, and `imobflix-caddy`, whose Caddyfile changed. The site is down for some seconds: about 8 in the rehearsal, with invented data and the images ready, before Caddy was in this list. The site of before may still take 10 seconds to stop, in this Deploy only: the correction is in the version that comes in.
- In step 7 of part 1, start at "Two more conditions". Check after also what the lists of the next batch, of the joined version, of PR 230 and of PR 229 say.
- **Going back needs the copy of step 2,** finished before this Deploy. Only choosing the previous commit as the Git ref takes the site down: its `imobflix-migrate` refuses the updated database, with `migration 20261229170000 was previously applied but is missing` in the log, and the API does not start. `backup.md` loses everything that was written after the copy, and `restore-after-changes.md` says what it keeps. In both, the accounts, the invitations and the customers created after it are lost, and the links to recover a password stop working. The previous version does not know `OWN_ACCOUNT_INVITERS`: every individual account may again invite somebody to create an account of their own.

**From the version of PR 207, everything in the list of PR 210, and the screen of a deal.** The commit on the air says `Merge pull request #207`:

- What is missing to close, the next action and the last three contacts come first and stay open. The rest is in closed rows, as in the screen of a customer: each says what it has, and "Abrir tudo" opens them all.
- **What is in another place:** the whole history is behind "Ver tudo", and "Remover negócio" is inside the row "Remoção do negócio". Nothing was taken out.

**From the version of PR 188, everything in the lists of PR 210 and of PR 207, and what is here.** The commit on the air says `Merge pull request #188`:

- **The screens:** they show less at once, keep what was typed, and ask before throwing it away. When an answer is lost, the forms and most of the actions that change money, a deal, a customer or a property say that they could not confirm, instead of saying that it failed. The button that confirms a question waits half a second.
- **Buttons with another name:** "Alterações", in a rental and in an authorization, is now "Histórico". The buttons of a photo and of a person of a deal are inside "Mais ações", and so are most of the ones of a floor plan.
- **The API:** the e-mails, the notices, the departures of an agency, the chat and the payment of a charge change. The departures and the chat stay off, as they are. No amount, permission or saved data changes.
- **An e-mail may arrive twice, once,** and once more when going back: a notice about a customer, a notice of the term of who left or an announcement of the terms that Resend accepted just before the Deploy, when its answer was lost.

| Subject | What to do |
|---|---|
| Variables | None renamed. **One has to be there before the Deploy: `SIGN_UP_OPEN`,** row "Sign-ups". **Every other new one stays out, except `OWN_ACCOUNT_INVITERS`, in the same row: the row "What stays off" has the list.** The others that are not in EasyPanel today stay out too: each has a default (`deploy.md`, section 2). Only with Luan's GO to turn Imóveis on in this deploy: `PROPERTIES_ENABLED=true`, `API_MEMORY_LIMIT=3g` and `PROPERTY_PHOTOS_TOTAL_GB=5`, all in the same change, after "Before turning on the photos of properties" (`deploy.md`). It turns on Locação, the rental contract inside each property, too: there is no variable for only one of them |
| Memory | The same limits. **From `07fa991c`:** the API, the site and Caddy have a limit from now on. In both cases **the server must have room for them:** step 6 of part 1 |
| Sign-ups | **`SIGN_UP_OPEN` is mandatory from this version on.** `true`: anyone who finds the site can create an account. `false`: only whoever opens an invitation sent to that same e-mail can. Luan decides which one, and it is set before pressing **Deploy**. Without it, or with its name misspelled, the Deploy stops and says `required variable SIGN_UP_OPEN is missing a value`: what to do is in `deploy.md`, section 6. Write exactly `true` or `false`: with any other value the API does not start, and the site stays down. **With `false`, set `OWN_ACCOUNT_INVITERS` too,** to the id of the account of Luan ("The id of an account", in section 3 of `deploy.md`), so that only that account invites people to create their own. With an empty database there is no id yet: it goes in with the second Deploy, the one that closes the sign-ups. After the Deploy, do "Check who may invite", in the same section: the log says `1` for a wrong id too, so it also takes the screen |
| Service names | `imobflix-<name>`, the same as in both. Only a version from before #42 has others: step 5 of part 1 |
| Migrations | 78, in seven modules: the dashboards that each person arranges (1), the finance (6: the partner of a commission, the review of the fees of the rentals, the balance of each account, the charges that enter by themselves, the imports kept to be undone, and what finds the entries that a charge left waiting), customers (36: the requests about customers of a broker who left, the files lost in a departure, what keeps a follow-up or a contact from being saved twice, the development linked to a deal, the stage that the captor of a property reads, the notices to that captor, what leaves of the properties with a customer to be erased, the request that waits to confirm it again, the same for a customer who left, the files of an account erased whole, what keeps a deal from being registered twice, the day a deal is lost, the four of who referred a customer, the visits, what finds the old notices to erase, the form of the site of a broker, the templates of contracts, the three of the proposals of a deal, the unit linked to a deal, what a customer looks for, what finds the open proposals, what a visit became, and the funnel of each stage), the sites of the brokers (1), the catalogue between brokers (1), properties (21: the files, the signed authorizations, the rentals, the developments, their images, the months of the rentals, whose each property of an agency is, the change of who looks after it, the requests to change its side, the properties that leave with a broker, the copy they take, what the page of an arrival says, the files lost on the way, what an amount of a rental was before a change, the properties on the site of their broker, the units of a development, its files, who referred a property, the texts of the ad, the ones offered in the catalogue, and the percentage of each landlord) and the person (12: the e-mails of a departure, the account closed at the request of its owner, the account that Imobflix suspended, the invitation only to create an account, the links to recover a password, the check of the CRECI with who is in our team, what ends the addresses released in the catalogue, the two of the morning e-mail, the devices that get the reminders, and the two of the file of the account). **From `22e0d4ad`:** only 65 of these 78: the dashboards (1), the finance (6), the sites of the brokers (1), the catalogue between brokers (1), the person (12), customers (25: the development linked to a deal, the stage that the captor reads, the notices to that captor, what leaves with a customer to be erased, the request that waits to confirm it again, the same for a customer who left, the files of an account erased whole, what keeps a deal from being registered twice, the day a deal is lost, the four of who referred a customer, the visits, what finds the old notices to erase, the form of the site of a broker, the templates of contracts, the three of the proposals of a deal, the unit linked to a deal, what a customer looks for, what finds the open proposals, what a visit became, and the funnel of each stage) and properties (19: all but the files and the signed authorizations). **From `07fa991c`:** 116, these 78 and 38 more, in four modules: the chat (8), the person (4: the terms each one accepted, was told of or dismissed, and "Baixar meus dados"), customers (21: what holds a deal, requests to change who brought a customer, requests to erase, their notices, the privacy notice of the site forms, the property linked to a deal, and the departure of a broker, with what is held, the package and the arrival) and properties (5: the property, its owners, the registry number, what an erasure leaves, and the photos). They change no existing data, except that each stage of the board gains the simple one that a captor reads. `imobflix-migrate` applies them alone, also with everything off. **From then on, a commit that lacks any of them refuses the database:** "If the new version started and does not work", below |
| What stays off | **This is the only list. Before pressing Deploy, see that none of these is in EasyPanel.** What each one does, and what it needs before it is turned on, is in `deploy.md`, section 2.<br>Imóveis and Locação: `PROPERTIES_ENABLED`, unless it is turned on as in "Variables".<br>Agencies: `AGENCY_CREATION_ENABLED`, and their Imóveis, `AGENCY_PROPERTIES_ENABLED`: with `true` in this one the API does not start.<br>The public sites of the brokers: `BROKER_SITES_ENABLED` and `BROKER_SITES_WORKSPACES`, because the version already brings both, and `BROKER_SITES_INDEXED`, with which the API does not start.<br>The catalogue between brokers: `CATALOGUE_ENABLED`, with which the API does not start, `CATALOGUE_WORKSPACES` and the five numbers `CATALOGUE_…_PER_…`. Its scripts (`catalogue-block.md`, `catalogue-hold.md`, `catalogue-totals.md`) have nothing to do while it is off, but a plain restore always shuts it (`backup.md`, step 5).<br>The check of the CRECI: `CRECI_REVIEW_ENABLED`, with which the API does not start, and `CRECI_REVIEW_WORKSPACES`.<br>The departure of a broker: `DEPARTURES_ENABLED`, its copy and arrival, `DEPARTURE_PACKAGES_ENABLED`, and the terms that erase, `DEPARTURE_WAIT_TERM_ENABLED` and `DEPARTURE_ORIGINALS_TERM_ENABLED`: with `true` in either of these two the API does not start.<br>New terms: `TERMS_VERSIONS`. The site has only the text of version 0.1, and nobody could sign up under another.<br>Erasing the record of sign-ins: `PERSON_EVENT_RETENTION_DAYS`.<br>Erasing the old notices to who brought a customer: `OWNER_NOTICE_RETENTION_DAYS`.<br>The chat, and "Melhorar com IA" in the profile: `ANTHROPIC_API_KEY` and the five `ASSISTANT_…` |
| What comes on | **From any version of this page but the one of PR 230, the joined one and the one of the next batch:** "Dividir com parceiro", in a confirmed commission, which has no variable: the list of PR 229 says what it does. **From `07fa991c`:** "Baixar meus dados", in Configurações → Segurança, which has no variable. Check 12 of step 8. **From any of the three:** about 10 minutes after the deploy, `ALERT_EMAIL` may receive "A fila de eventos está parada" ("Imobflix: a fila de eventos está parada" in the versions before that subject changed), and again once a day. It is about an event that had already stopped, and that nothing counted before. The site goes on working: follow `gateways.md` |
| Volumes | The same four. **From a commit before `343ee25b`, such as `07fa991c`:** four new ones, which start empty: `postgres-data-2`, `rustfs-data-2`, `evolution-postgres-data-2` and `evolution-instances-2`. The new version does not see the accounts, the customers, the files or the WhatsApp connection of the former ones (`postgres-data`, `rustfs-data`, `evolution-postgres-data` and `evolution-instances`), which stay on the server as they are. **Do not remove the former ones** unless the owner asks for it: what is in them may have no other copy |
| Containers | Only `imobflix-migrate`, `imobflix-api`, `imobflix-web`, `imobflix-caddy`, whose Caddyfile changed, `imobflix-postgres` and `imobflix-rustfs` with its key, whose network and variables changed, are created again. `imobflix-evolution-instance` is new: it finds the WhatsApp instance or creates it, and stops. The volumes and the data stay. **From `07fa991c`: all of them, once**, because the limit of the logs changed, the one of the WhatsApp (Evolution) included, and so did the volumes. Both Postgres also start with `init: true` from then on |
| Time down | About 15 seconds, because Postgres and the storage of the files are created again too, and the API, the site and Caddy wait for them. **From `07fa991c`:** about 30 seconds. In both cases up to some 3 minutes if a table is busy. The times are from the rehearsals, with little data and the images ready: from the version of PR 182, the API and the pages were out for 13 seconds. From `22e0d4ad` and `343ee25b` it was not measured, but the same containers are created again. EasyPanel builds the images first, for some minutes, which was not rehearsed there. If somebody is opening a page, it may be some 10 seconds more: the site of before may take that long to stop, in this Deploy only. In the first seconds an error 500 may show up: the old API is still up and the database is not |
| Jobs | Inside the API, nothing to schedule: cleanups, and the charge reminder e-mails, which go out through Resend |
| Site forms | `POST /api/public/lead-forms/<key>/leads` is public, on the same domain. CORS is answered by the API, only to the sites listed in each form: do not add CORS in EasyPanel |
| Forms that already exist | **From `07fa991c`:** they go on receiving, but **without the privacy notice**, until someone includes it and pastes the code in the site again: step 9 of part 1 |
| Upload | **From `07fa991c`:** Caddy now accepts 21 MB, for files of up to 20 MB, and gives 150 seconds for one to arrive. If another proxy in front has a limit, it must be at least that |
| Free disk | From this version on, no file can be sent while the disk has less than 20% free: photos of the profile, files of customers and statements too. Everything else goes on, and the file of a request to erase a customer still enters until 10% are free. `ALERT_EMAIL` is told once a day from 25% free down |
| Site | **From `07fa991c`:** the pages answer only GET and HEAD. A form sent before its page was ready opens the same page again, and any other method gets 405; the API stays as it was |

**Turn the chat and "Melhorar com IA" on (`ANTHROPIC_API_KEY` and `ASSISTANT_WORKSPACES`; the others have a default, in `deploy.md`, section 2) only in a deploy after this one**, once the new version is on the air and checked.

**Before turning the chat on,** ask one question through the public address and see the lines arrive one by one: a proxy in front of Caddy must neither hold `application/x-ndjson` until the end nor close a response that stays silent for 60 seconds.

## 1. Update what is on the air

**With only test data, updating from `22e0d4ad`, the deploy can go without commands on the server:** no backup, no count of the accounts in step 2, and nothing of steps 5 to 7 but closing the site for everybody and pressing **Deploy**. The risk: if the server has no room, or a volume has two containers, it is only seen after the deploy, and without a copy the test data may be lost. If somebody from outside may have signed up or sent a form, it is not only test data. With real data, every step counts.

1. Write down the commit that is on the air (top of this page), and `<project>`.
2. **Back up.** The version on the air may not have `deploy/backup.sh`, and `07fa991c` does not: take the file from the commit you are about to deploy, with step 2 of "Turn it on", in `backup.md`. If the backup was never turned on, do steps 1 to 6 of that section, which start by choosing the storage. Step 6 is the e-mail that tells when a backup fails: create its key before step 3, which asks for it. If the backup is already on, run `./backup.sh`. Go on only after `backup finished`, and write down the ID of this copy, from `./backup.sh snapshots`.

   Only with nothing but test data may this step be skipped. Without a copy, if the new version fails and cannot be fixed, everything is lost: accounts, customers, finance, files and the WhatsApp connection. The only way is to start from zero, as in part 2. Before the first real customer, the backup is mandatory.

   **Before skipping it, count the accounts of people,** because the sign-ups of the version on the air may be open:

   ```
   docker exec <postgres container> psql -U imobflix -d imobflix -At -c "SELECT count(*) FROM auth.users"
   ```

   The number must be the one of the accounts that the owner created. If it is larger, somebody from outside signed up, and the copy cannot be skipped. The same if somebody from outside sent a form of a site. This counts the forms sent, in every account:

   ```
   docker exec <postgres container> psql -U imobflix -d imobflix -At -c "SELECT count(*) FROM customers.lead_submissions"
   ```

   With `0`, nobody sent one. With any other number, see who they are in **Clientes**, with the filter **Origem** on **Site**, in each account that has a form: unless every one is a test of the owner, the copy cannot be skipped.
3. In EasyPanel, the Compose service → Git source: the branch is `main`. Change it if it is another one. Set `SIGN_UP_OPEN` now, to `true` or `false` (table above), and, with `false`, `OWN_ACCOUNT_INVITERS`. Read both names again, and compare the id with what the command showed.

   **`SIGN_UP_OPEN=false` with an empty database locks everybody out, the owner included:** nobody has a login, and only who has one can invite. The database starts empty when updating from a commit before `343ee25b`, such as `07fa991c` ("Volumes", above), and when starting from zero (part 2). Then deploy with `SIGN_UP_OPEN=true`, create the owner's account in `/cadastro` right away, confirm the e-mail and the phone, and only then set `SIGN_UP_OPEN=false` and deploy again. Until that second deploy anyone can sign up: after it, see who did, as in step 6 of part 2.
4. Domains: `app.example.com` → `imobflix-caddy`, port 80; `files.example.com` → `imobflix-caddy`, port 9000.
5. **First, do check 8 of section 4 of `deploy.md`,** before every Deploy, even when the list below looks right. Then, on the server, list only the containers of this project:

   ```
   docker ps --filter label=com.docker.compose.project=<project> --format '{{.Names}}  {{.Label "com.docker.compose.service"}}'
   ```

   The second column, the name of the service, must start with `imobflix-` on every line, as in `<project>-imobflix-api-1  imobflix-api`. The first one starts with `<project>`: that is normal. If a service does not, it is from before #42. **If the container is on one of the four former volumes, the ones without `-2`, leave it and ask for help. With two containers on a volume of Postgres, stop nothing and ask for help.** Never stop a Postgres here. Any other one: stop it with `docker stop <name>`, and repeat the command until every service starts with `imobflix-`, except the ones you left. Two Postgres on the same volume can corrupt the database.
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

   Then press **Deploy**. After the images are built, the site is down for about 15 seconds, or about 30 from `07fa991c`, or up to some 3 minutes if a table is busy: the update tries again by itself for up to 2 minutes, with the site down, and the log shows one line for each attempt. **While the log shows `attempt N: a table is busy`, nobody presses Deploy again.** `imobflix-migrate` and `imobflix-rustfs-key` stop with exit code 0: that is normal.
8. Check, in this order:
   0. **First, check 6 of section 4 of `deploy.md`:** the API sees the real address of each visitor, tried from two networks. **If it fails, fix it before any real customer.** Repeat it after every update of EasyPanel.
   1. **One container for each volume,** after every Deploy, this one and the next ones: check 8 of section 4 of `deploy.md`. Then, Postgres came back whole. The first command answers `docker-init`, and the second shows nothing:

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
   11. In a private window, `/cadastro` is open or closed, as decided in step 3. And the log says what counts: "After every Deploy, read what counts", in `deploy.md`, section 3. With `/cadastro` closed, do "Check who may invite" too, in the same section.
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

**If the API does not start and its log says `OWN_ACCOUNT_INVITERS must be empty or account ids separated by commas`:** the value of that variable is wrong, and the log does not show it. Correct it in EasyPanel, or empty it, and press **Deploy** on this same version. **Do not go back to the previous version for this:** it refuses the database, and the site stays down.

**If the new version started and does not work:** read the log of the service that has the error, and save it before any other Deploy, which erases it (`deploy.md`, section 6). The previous version refuses the updated database, so going back needs the copy of step 2 and the commit of step 1. **If that commit is from before `343ee25b`, do not go back to it:** fix the problem in a new version, and ask for help. Which commits need the copy, and what each one loses: "Go back to a version without Locação or Empreendimentos", in `deploy.md`, section 7. Only from `343ee25b` on:

- **Someone already used the new version:** follow `restore-after-changes.md`, which keeps what must not go back.
- **Nobody did:** "Restore", in `backup.md`. In its step 7, before pressing **Deploy**, choose the commit of step 1 as the Git ref.
- **There is no copy:** fix it in a new version. With only test data, it is simpler to start from zero, as in part 2.

**If the problem is only in Imóveis or in Locação, do not go back:** turn them off, as in "Turn Imóveis and Locação off" (`deploy.md`, section 7). It needs no copy and erases nothing. If it is only in Empreendimentos, turning off `DEVELOPMENTS_ENABLED` is enough, and if it is only in the months of the rentals, `RENTAL_MONTHS_ENABLED`: same section.

## 2. Before real data

Starting from zero **deletes everything**: database, files and the WhatsApp instance. Do it while there is only test data.

1. Write down `<project>` (top of this page) before anything else.
2. **If the backup of the test is on,** which is when the server has the folder `/opt/imobflix-backup`, take it out of the way: its schedule would go on running without the site, and with its password. Its copies stay in the storage:

   ```
   rm -f /etc/cron.d/imobflix-backup &&
   mv /opt/imobflix-backup /opt/imobflix-backup-of-the-test
   ```

3. **Destroying the service erases its variables too.** Before it, open them in EasyPanel and write down the name of the service and the value of each of these that is there. Without one of them the new service starts all the same, with the default, and nothing warns:

   - `TERMS_VERSIONS`: without it, the sign-up records the acceptance of the provisional text;
   - every name that ends in `_ENABLED`: the area would be off;
   - `API_MEMORY_LIMIT`, `WEB_MEMORY_LIMIT`, `CADDY_MEMORY_LIMIT`, `API_CPUS`;
   - every name that starts with `PROPERTY_PHOTOS_`, `FILE_UPLOAD`, `PHONE_CODE_` or `ASSISTANT_`, `PERSON_EVENT_RETENTION_DAYS` and `OWNER_NOTICE_RETENTION_DAYS`;
   - `EVOLUTION_PUBLIC_URL`, `EVOLUTION_META_PHONE_NUMBER_ID` and `EVOLUTION_META_BUSINESS_ID`, only with `cloud_api`.

   No secret is on this list, because all of them change. The deploy does not start without the required ones, and `EASYPANEL_PROXY` is found again in step 7.

   Now destroy the Compose service in EasyPanel. Then see that no container of it is left:

   ```
   docker ps -a --filter label=com.docker.compose.project=<project> --format '{{.Names}}  {{.Status}}'
   ```

   Nothing may be listed. If a name is, run `docker stop <name>` and then `docker rm <name>`, one by one, until the list is empty. That erases no volume.

   Now list the volumes that are left of it:

   ```
   docker volume ls --filter label=com.docker.compose.project=<project>
   ```

   Remove only the four Imobflix volumes (`postgres-data-2`, `rustfs-data-2`, `evolution-postgres-data-2`, `evolution-instances-2`, each with `<project>_` before it), one by one, with `docker volume rm <name>`. **The four former ones, with the same names without `-2`, show up on this list too, and that is expected: do NOT remove them, unless the owner asks for it.** If any other name shows up, stop and ask. If the answer is `volume is in use`, a container is still there: go back to the first list, and force nothing.

   At the end, the list has none of the four that end in `-2`. **If one is still there, do not go on:** the database in it keeps the passwords of the test, and the new ones would not open it.
4. Do the items of `pre-deploy-checklist.md` that can be done before the service exists.
5. Create the service again (`deploy.md`, section 2), from `main`, **with the same name** and with **new secrets**: do not reuse the ones of the test. With another name `<project>` changes, and the lists of step 3 would come empty with everything still there: write the new one down.
   - Write again what you wrote down in step 3, `TERMS_VERSIONS` above all. Where `deploy.md` says "leave out", your list wins, except for `SIGN_UP_OPEN`, below.
   - Generate again, one by one, all that section 2 calls a secret, and choose other names for `RUSTFS_ACCESS_KEY` and `S3_ACCESS_KEY`.
   - What comes from outside is changed there: a new `RESEND_API_KEY` in the panel of Resend and, with `cloud_api`, a new permanent token of Meta in `EVOLUTION_API_KEY`. Then delete the ones of the test in both places.
   - Add `POSTGRES_BACKUP_PASSWORD`, a new secret, even with the backup service off: only an empty database creates its role, and it cannot be added later from the panel.
   - Set `SIGN_UP_OPEN=true`, even to have the sign-ups closed later: the database is empty, and closed it would lock you out too.
   - **Do not create the domain `app.` yet.** Without it nobody opens the site, and nobody signs up while the WhatsApp is not ready.

   Press **Deploy** and wait until the log of `imobflix-evolution-instance` says `WhatsApp instance ready: created now` (`deploy.md`, section 3). Evolution takes a minute to answer for the first time. With `baileys` it says that no phone is connected yet: connect it as that section says.
6. **Your account, and then close the sign-ups.** Do it without a pause, because from the domain until the second Deploy anyone can sign up.
   1. Create the domain `app.` (`deploy.md`, section 2).
   2. Create your account in `/cadastro` right away, and confirm the e-mail and the phone. If a code does not arrive, take the domain out before looking for the cause.
   3. Change it to `SIGN_UP_OPEN=false` and press **Deploy**. Then open `/cadastro` in a private window: it has to say "O cadastro está fechado no momento". If the form shows up, the value is still `true` or the Deploy did not end: check both. It is the line `SIGN_UP_OPEN` itself that has to say `false`: another one next to it, with the name misspelled, is ignored. In the same Deploy, set `OWN_ACCOUNT_INVITERS` to the id of the account of Luan ("The id of an account", in section 3 of `deploy.md`) and do "Check who may invite", in the same section.
   4. Only now see how many signed up. Before that Deploy somebody could still enter after you looked. Sign in once, to see that your account is there, and read `people_ready` and `people_unfinished` in the line `settings in force` of the log of the API that this last Deploy started:

      | `people_ready` | `people_unfinished` | What to do |
      |---|---|---|
      | 1 | 0 | only you are in: go on |
      | 2 or more | any | somebody else is in. **Put nothing real in:** take the domain `app.` out and ask for help |
      | 1 | 1 or more | somebody started and can still finish, and the number does not say who. See it with the command below |
      | 0, or missing | any | your sign-up did not end, or the database did not answer. Put nothing real in, and ask for help |

      ```
      docker exec <postgres container> psql -U imobflix -d imobflix -At -c "SELECT email, created_at, phone_verified_at IS NOT NULL FROM auth.users ORDER BY created_at"
      ```

      One line for each person. Yours has `t` at the end; `f` is who did not confirm the phone. **If there is an e-mail that is not yours, put nothing real in:** take the domain `app.` out and start again from step 3. Nothing is lost, because nothing real is in yet.

   5. If `TERMS_VERSIONS` is on your list, see that it is on: in the line `settings in force` of the log of the API ("After every Deploy, read what counts", in `deploy.md`, section 3), `terms` has the number and the day of each version, also before that day. `/termos` alone proves nothing before the day, because it announces the version with or without the variable. If `terms` says `none`, write the variable again and deploy.

   If you closed the sign-ups before having an account, change it back to `SIGN_UP_OPEN=true`, deploy and go back to item 2.
7. Do sections 4 and 5 of `deploy.md`; checks 1 to 3 are a button on GitHub, with no command. The real sign-up that check 5 asks for is the one you just made.
8. Turn on the daily backup ("Turn it on", in `backup.md`), with a bucket and a `RESTIC_PASSWORD` that the test never used. The one of the EasyPanel panel is not known to cover a Compose service. **You need a storage outside the server: choose it before this step.**
9. The next day, see that the copy of the night is there, prove the key, and restore the copy on another machine ("Prove the key" and "Test a backup", in `backup.md`). **Put real data in only after it passes and the whole checklist is done.**

From then on, every update starts with a backup.
