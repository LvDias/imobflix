# Check of a broker's CRECI by our team

**Approved to build switched off, by the Maestro, 2026-12-27.** Turning it on for real brokers waits for "What holds turning it on", at the end. `CRECI_REVIEW_ENABLED`, and until the security reading of the code it only turns on with `APP_ENV=development`. Track: Full (migrations, personal document, a new role). `security-qa` read this design, and reads the code of parts A and B before the switch may be on. Screens: `screens/creci-check.md`, `screens/platform-entry.md`, `screens/platform-creci-queue.md` and `screens/platform-creci-case.md`.

Goal: a broker asks, a person of our team compares the card and the profile with the page of the council, and the broker reads "CRECI conferido", with the day. After it, no list of accounts is written by hand.

Marks, as in `broker-site.md`: **[B]** in the brief. **[R]** our recommendation. **[Qn]** follows question n, at the end. **[confirmar]** legal or council reading, never decided here. **†** a text that waits for review. "S 12" is criterion 12 of `broker-site.md`, and "K 1" is criterion 1 of `catalogue.md`. **`marketplace-map.md` is not in this repository yet.** The catalogue is in this build, switched off, and who is barred is out of it.

## Words

| Here | On screen | What it is |
|---|---|---|
| Check | "conferência do CRECI" † | the comparison made by a person of our team |
| Checked | "CRECI conferido" † | our last decision was to approve, and the data are still the same |
| Team | "equipe do Imobflix" † | who works for the product. Never the team of an agency |
| Area | "Área da equipe" † | the pages under `/equipe` |
| Case | "pedido" or "conferência" † | one broker, seen by the team |
| Council | "conselho" | the CRECI of a state |

"Verificado" is never said, here or on a public page. We looked on one day; the council is who certifies.

## What was read, and what it changes

Read on 2026-12-26. No broker was searched and no form was sent.

| Fact | Source | Effect here |
|---|---|---|
| The registration number is mandatory in all advertising and printed matter of the profession | Decree 81.871/1978, art. 4: [Planalto](https://www.planalto.gov.br/ccivil_03/decreto/antigos/d81871.htm), [text of the Câmara](https://www2.camara.leg.br/legin/fed/decret/1970-1979/decreto-81871-29-junho-1978-430918-normaatualizada-pe.pdf) | The number that is checked is the one that is shown |
| Only a broker with a **written contract of mediation or a written authorization to sell** may advertise in public | same, art. 5 | Another gate, per property (S 17). A checked CRECI never replaces it. Whether it reaches rent **[confirmar]** |
| Working in the area of another council depends on a registration there | same, art. 30 | The state is part of what is checked. Whether an ad seen in another state needs one **[confirmar]** |
| Suspension of up to 90 days, and cancellation, are sanctions. A suspension for unpaid fees lasts until they are paid | same, arts. 39 and 42 | An approval ages: it is checked again |
| A company has a certificate of registration, not a card, and a broker registered as manager or director | same, arts. 29 and 32 | A "Pessoa jurídica" sends the certificate, and the team looks at both **[confirmar]** |
| A secondary registration has the letter "S" after the number | [Resolution COFECI 327/92](https://intranet.cofeci.gov.br/arquivos/legislacao/resolucao_327_1992.pdf), art. 33 | Letters are compared, never removed |
| The yearly regularity card is valid until 15 April of the next year. The identity card given at registration has no end | [Resolution COFECI 1.409/2018](https://intranet.cofeci.gov.br/arquivos/legislacao/resolucao_1409_18.pdf), art. 2. Whether it is still in force **[confirmar]** | A card in hand does not prove the situation of today. The page of the council does |
| That card has filiation, RG, CPF, birth date, signature and a QR code on the back | same, art. 5 | We ask only for the front |
| CRECI-GO has a public search by number, by CPF or CNPJ, and by other fields | [page](https://www.crecigo.conselho.net.br/form_pesquisa_cadastro_geral_site.php). Its code loads Cloudflare Turnstile | A person does it. No server of ours calls it |
| CRECI-GO issues a certificate of good standing by number and kind of person, and validates one by its code | [page](https://www.crecigo.conselho.net.br/form_emite_certidao_regularidade.php) | A second way to check |
| CRECI-SP searches by number, CPF, name, city and others | [page](https://www.crecisp.gov.br/cidadao/buscaporcorretores). Its form carries a reCAPTCHA field | Each council has fields of its own: the screen has no fixed recipe |
| CRECI-ES says to search by number or full name | [page](https://crecies.gov.br/profissional-regularizado) | as above |
| No national search of brokers was found in the first page of COFECI nor in its page of services | [COFECI](https://www.cofeci.gov.br/), [services](https://www.cofeci.gov.br/servi%C3%A7os-para-o-corretor) | We found none, which does not prove that there is none **[confirmar]** |

**Not found, so [confirmar] with the councils:** the words that each one shows for a situation; whether our use of a public search is allowed by its terms; an official access for systems; how the digital card is validated by its QR code.

**No robot:** nothing here calls, reads, fills in or gets around the page of a council. If an official access appears, it is another spec.

## 1. What is checked

1. **Six things of the profile, the checked data:** full name, professional name, CPF or CNPJ, CRECI number, state and type. The check keeps a copy of them as they were.
2. **Checked is computed at each reading and never stored:** the last decision is "approved", no request is waiting, and the six are still equal to the copy. So:
   - Changing any of them ends the check **in the same instant**, without a line of code in the forms of the profile. Otherwise somebody could be approved and then put the number or the name of another person.
   - Going back to the same data brings it back: it is what we checked. **A suspension does not work like that:** changing data neither avoids nor ends it (criteria 29 and 33).
   - The photo of the card is not one of the six after the decision. The broker may remove it, and the check stays. [R]
3. **The situation typed by the person goes on counting.** Whoever says "Suspenso" or "Cancelado" leaves the public pages at once, as today (`missing_publishing_items`), checked or not. `missing_publishing_items` does not change.
4. **An intern never asks:** that registration does not allow advertising in their own name (`phase-1.md`, 48).
5. **What a check proves:** on that day, a person of our team saw that registration as active on a source of the council, with the same name, and a card that matches. **What it does not prove:** that who sent it is that person, or that it is still active today. Whoever holds a photo of the card of somebody else may pass. The signs of criterion 19 reduce it and do not end it.

## 2. The broker

6. **Asks by themselves,** in the step CRECI of the profile, never by saving it. Cards sent until today came under another text, and nobody of ours opens one before its owner asks.
7. **To ask,** the profile needs: the six data saved, situation "Ativo", a type other than "Estagiário", and the photo of the card. What is missing comes as a list of links.
8. **While it waits,** changing one of the six, or replacing or removing the card, takes the request out of the queue: what the team would see is no longer what was asked. The screen warns before, and the broker asks again. As in criterion 2, it is a comparison, not a write.
9. Up to **5 requests a day** for each person. After "Conferido" there is nothing to ask until something changes.
10. **The answer** is on the same step and by e-mail. The e-mail has no number, name, reason or photo: "A conferência do seu CRECI terminou. Abra o Imobflix para ver." † The three results have the same subject and text.
11. **Reads the history:** asked, card opened, approved, refused, suspended, each with day and hour. It says "equipe do Imobflix", never who. The same goes in "Baixar meus dados".
12. **We promise no term** for the answer. [R]

## 3. The team

### Who, and how they enter

13. **A role apart** [B]: a row in `auth.platform_members`, for a person and not for an account. It gives nothing in any account, and no role of an account gives it. There is one role: whoever is in the team does everything in the area. [R]
14. **Only we add and remove somebody,** with `docs/ops/platform-team.sql`, as the owner of the tables. The API may only read that table, so a flaw in the API never writes the row of the team. It refuses who has no confirmed e-mail and phone, or no two-step verification. **It writes which enrolment of the two steps the person had** (`two_factor_id`). Another enrolment closes the area until the script runs again: otherwise who has the mailbox and the password would turn the two steps on with a phone of their own, and enter. **At least two people [Q1].**
15. **Same login, one more door.** The person signs in at `/entrar` and opens `/equipe`. The area asks for the **password and the code**, with `AuthContext::confirm_identity`. That spends nothing: the code is spent by `spend_identity` **in the transaction that inserts the entry**, and then `finish_identity`, as `app/src/departures.rs` does. So one code opens one entry, also when sent twice at once. Without two steps, or with another enrolment, it answers 403 `two_factor_required` before looking at the password. **And again at the insert:** `insert_entry`, in `postgres_platform_entry_repository.rs`, refuses an identity without a second step, which `spend_identity` accepts for a departure, and inserts by a `SELECT` of the row of the team with that same `two_factor_id`. The entry is valid for **4 hours and only in that session** [Q2], and never from before the person was added, or put back, in the team: a session lives up to 90 days, too long for the documents of others.
16. **Checked at every request:** the session, the row of the team, two-step verification still on **and still the enrolment written in that row**, and the entry. Removing somebody works at the next request. An entry from before the row of the team, before the two steps of now, or before a new password opens nothing: the person enters again.
17. **For everybody else the area does not exist:** everything under `/api/platform` answers the 404 of a route that does not exist, also without a session, and never 401. **Who is of the team is decided before anything else:** before the method, the body, the new Terms, the channel and the refusal of a write from another site. Otherwise a wrong method would answer 405, and somebody with new Terms to accept would read the error of the Terms, and both would say that the area is there. For somebody signed in, the page is the one of an address that does not exist. Its address is in the public code of the site, so it is not a secret and protects nothing. **Known limits:** with the switch on, `GET /api/openapi.json` lists these routes to anybody (the request of the broker and `creci_check` of the profile are there also with it off), and somebody signed in waits a query or two longer for their 404 than for the one of an unknown address. Both say that the area exists, and nothing else. No menu, no field in `GET /me`.

### What they see

18. **The queue and nothing beside it** (`marketplace-map.md`, release 5). No list of users, no search by name, e-mail or CPF. Who asked to close their login (`erase-account.md`) leaves every list, and their case is a 404, also for a decision already on the screen.

| List | What is in it | Order |
|---|---|---|
| "Para conferir" † | requests that wait and whose data did not change | the oldest first |
| "Conferir de novo" † | checked, with the day to check again today or before | the oldest day first |
| "Buscar uma inscrição" † | state and **exact** number, compared as in 19, of somebody already decided, to suspend. A number of their history finds them too, so changing it hides nobody | up to 20, by day |

19. **In a case:** full name, professional name, CRECI number, state and type, CPF or CNPJ **masked**, profile photo, the day it was asked, history, and the link to the page of the council. And the signs, which never decide alone:
    - "Outra pessoa já foi conferida com este número." † Same state, and same number without spaces, dots, case and the zeros on the left. It counts who is checked with it, and who was ever suspended with it, also while they wait again. A number of only zeros is no number: it is the same as nobody's, and the search refuses it. Normal for a company; for a person, it asks for care.
    - "Já recusamos ou suspendemos esta pessoa antes." † Only in this login, also while they wait.
    - "Outro login com este CPF ou CNPJ já foi recusado ou suspenso. Pode ser de outra pessoa." † Another login whose check has the same CPF or CNPJ, also while it waits. A sign of its own, because whoever typed the document of somebody else would make us accuse its owner. A refusal for a photo that could not be read does not count. **Known limit:** it compares the document of now. When the login that was refused or suspended asks again with another document, the other login loses this sign; that one keeps its own "Já recusamos ou suspendemos".
20. **Never in the area:** e-mail, phone, address, bank data, accounts, customers, properties, finance, the CPF in full.
21. **Nobody checks their own request.** The server refuses it and the database too, by a `CHECK`. **Nor through another login:** a check with the CPF or CNPJ of the profile, or of the individual account, of who decides is their own, to open the card and to decide. The server alone knows this one: the `CHECK` only sees the login. **Known limit:** somebody of the team with two logins and another document in both is not noticed. Nor is who changes the document of their own profile, decides on their other login and puts it back: only the document of the individual account stops them.

### The card

22. **Only in a waiting request.** Not when checking again, not in the search: there the page of the council is enough.
23. **One look, one record.** `POST …/card-views` writes `card_opened`, with who, whose, when and in which session, **and only then** reads the photo. Without the record there is no photo. If the storage fails afterwards, the record stays: it says more than what happened, never less. **It proves no look by itself:** a second event, `card_shown`, is written when the clean photo is ready, before its bytes are answered, and without it there is no photo either. It has the moment of its `card_opened`, so that a photo that took long does not prove the card that took its place. It is in no list, not even the one of the broker: there it would be the same look twice.
    **Every case opened has its record too,** also without a decision: `auth.creci_case_views` says who, whose, when and in which session, for the case, the profile photo and each person that a search showed. A search that found nobody is a row without a person, and never says the number. It is written before the answer: refused, nothing is answered. Without it, who opens case after case for no reason would only be seen in the cards. The queue leaves no row, because it is the work itself, nor does an id that is of nobody, which the limits of 25 hold. `docs/ops/creci-check.md` reads it once a month.
24. **The photo comes in the answer itself,** not as a signed link: a link works for anyone who receives it, and its address has the id of the account. The same goes for the profile photo. **Both leave without their metadata,** turned the right way up: a photo of a phone says where it was taken. The stored file does not change. One that cannot be read is a 422 on `card`. It is not kept by the page, and closing the case drops it. Nothing stops a photo of the screen: the area says that each look is recorded. [R]
25. Up to **30 looks, 30 searches, 60 opened cases, 60 profile photos and 30 decisions an hour** for each person of the team. Without the last one, a stolen entry could take every site down in minutes.

### The decision

26. **Approve** asks for: the card opened by **the same person** after the request, and that reached them (`card_shown`); where they looked ("Consulta no site do conselho", "Certidão de regularidade", "Contato com o conselho" †); and four confirmations: number, state and type; name; active situation; photo and name of the card. It writes the day to check again: **180 days** later [Q3].
27. **Refuse** asks for a reason of the list, and "Outro motivo" for a text. **Suspend** asks for the same, and serves for anybody who was ever approved: checked, with changed data, or waiting again. With a request waiting, it also takes it out of the queue.

| Code | Broker reads † | Refuse | Suspend |
|---|---|---|---|
| `card_unreadable` | "Não conseguimos ler a foto da carteira. Envie outra, sem cortes nem reflexo." | yes | |
| `registration_differs` | "O número, o estado ou o tipo não são os que aparecem na carteira ou no conselho." | yes | yes |
| `name_differs` | "O nome do perfil não é o que aparece na carteira ou no conselho." | yes | yes |
| `not_found` | "Não encontramos esta inscrição na consulta do conselho." | yes | yes |
| `not_active` | "O conselho não mostra esta inscrição como ativa." | yes | yes |
| `reported` | "Recebemos um aviso e precisamos conferir a sua inscrição." | | yes |
| `other` | the text of the team, 10 to 300 characters | yes | yes |

There is **no internal note:** all that the team writes about a person, that person reads. The screen says so.

28. **Check again** uses the same form, without the card. Approving writes a new day; what is wrong is a suspension. **When we are late nothing leaves the air** [Q4]: the delay is ours, and the row says "Atrasada" †.
29. **Suspending here is not suspending the account.** It ends the check, and with it what depends on it (section 4), until a new approval: criterion 33. The CRM goes on. Closing the whole account is still `docs/ops/suspend-account.md`, which this area cannot do. [R]
30. After a refusal or a suspension **the broker may ask again.** A suspension made by mistake is undone by approving a new request. There is no "undo" button. [R]
31. **Two people in the same case:** the decision carries `version` and compares the six data again with the profile locked. Approving also looks again for another person checked with the same number: one that appeared since the case was read is 409, by `same_number` of the body. An old version, or data that changed meanwhile, is 409 and writes nothing. **A 409 does not say that somebody else decided:** the answer to a decision may be lost on the way, and the same decision sent again is a 409 too. So the screen reads the case again before it says who decided, and the history of the case says it. **A suspension compares nothing:** it has no `version`, does not look at the six data, and repeated is the same suspension, without a second event nor a second notice. "Was ever approved" is read in the events, because `decision` is replaced. Otherwise the broker would stop it by changing one letter or by asking again.

## 4. What depends on being checked

32. `AuthContext::creci_check(user_id)` is the only question that others ask. It answers `checked` with the day, `barred` (criterion 33) or `not_checked`, and never the reason. It answers `barred` also with the review off. It is read at each request, and the answer is **never kept**, not even for seconds (S 12, K 1).

| Who asks | Who does not take part, by criterion 33 |
|---|---|
| Site of the broker (S 12, S 13) | the site answers 404. Address, texts and choices stay, and it comes back by itself |
| Catalogue between brokers, release 6 (K 1) | sees nothing, their offers are out, and the addresses released to them or by them **end** (K 29). The offers come back by themselves; the released addresses do not. At once when our team did it, and with up to 5 minutes of tolerance when the broker did (K 29) |
| Portal, release 12 | nothing enters and nothing is seen there. Its spec decides the rest |
| Registering, customers, deals, finance, sending a property by hand | nothing changes |

33. **It takes the place of the lists written by hand, by one rule for all of them.** Today they are `BROKER_SITES_WORKSPACES` (S 50) and `CATALOGUE_WORKSPACES` (K 38). A list says who we looked at, and does not notice when the number changes. Each variable keeps its own accounts, and **this table is the only place where the rule is written**: `broker-site.md` and `catalogue.md` cite it.

| `CRECI_REVIEW_ENABLED` | The list | Who takes part in what that list opens |
|---|---|---|
| off, or not built yet | ids | the accounts of the list, less the **barred** ones |
| off, or not built yet | `*` | nobody: **the API does not start.** So it is from the first version of the site and of the catalogue |
| on | ids | the accounts of the list, less the barred ones. It is the time to move |
| on | `*` | every individual account whose owner is checked (criterion 2) |

**Barred** is any of these, and the switch does not matter:
- our team suspended them;
- the last refusal was for any reason but `card_unreadable`. A bad photo is not news about the registration, so it takes nobody out;
- they were approved, and one of the six data is not the same any more. Put back, it counts again, as in criterion 2;
- they lost an approval that way and asked again: they wait outside.

**`*` opens the panel to every individual account, and the site only to who is checked:** otherwise nobody would find out what is missing. "Meu site" says that the check is what is missing and how it is; the reason our team gave stays in the profile. With a list by hand, who is barred also keeps the panel. The visitor gets the 404 of a site that never existed.

**The check is read in the same query as the profile, at each request:** no page of a site costs one more, and a check that cannot be read is an error, never an open site. A picture that a browser already has may stay in it for up to 1 hour, as when the broker turns the site off.

**Only an approval ends it.** A new request, a refusal for a bad photo, turning the review off or changing the data does not. So `barred_at` is stored, and only the third case is computed.

**Order of the change, for each list:** turn the review on; ask each broker of the list to ask for the check; run the query of `docs/ops/creci-check.md`, which counts the accounts of the list whose owner is not checked; at zero, change the value to `*`. Nobody leaves the air but who is barred. Going back is putting the ids again: who is barred stays out.

**Until the review is on,** our team looks only at the public page of the council and does not open the card (S 50). It bars nobody by this rule: it takes the id out of the list.

34. **Opening little by little** (`marketplace-map.md`, "Every release"): `CRECI_REVIEW_WORKSPACES`, ids or `*`, is for whom the block of the profile appears. The profile is of the person and not of the account, so what counts is that **any account of theirs** is in the list, whichever is open now; a membership in a listed agency counts too. Who has none learns nothing: no block, and the same 404 of a route that does not exist. Required with the switch on, read as `ASSISTANT_WORKSPACES`. A wrong value of either variable stops the API.
35. **Turned off,** the block and the area do not exist, the routes answer 404, and nothing is erased. Who is barred stays barred.

## 5. Server

**Everything in `crates/auth`,** where the profile and the card already are. A crate of its own would need ports for the profile, the file, the notice and the password, and the comparison of criterion 2 has to be in the same query as the profile. Known limit: the area grows into a crate of its own when a second subject enters it, such as moderation.

### Tables

One migration: five new tables, and one more value in the `CHECK` of `auth.notices`. It begins with `SET LOCAL lock_timeout = '3s';`.

```
auth.platform_members
  id UUID PK · user_id → auth.users · added_at · removed_at NULL
  two_factor_id UUID                          -- the enrolment of auth.two_factors; no foreign key: turning it off deletes that row
  UNIQUE (user_id) WHERE removed_at IS NULL

auth.platform_entries                         -- one row for each time somebody enters
  id UUID PK · user_id → auth.users · session_id UUID · entered_at · expires_at
  CHECK (expires_at > entered_at AND expires_at <= entered_at + interval '4 hours')
  INDEX (session_id, expires_at)

auth.creci_checks                             -- one row for each person: how it is now
  user_id UUID PK → auth.users
  -- copy of what was asked or decided
  full_name · professional_name · document_type · document
  creci_number · creci_state · creci_type  CHECK (creci_type <> 'intern')
  card_workspace_id UUID NULL · card_key TEXT NULL   -- only to compare while it waits; null after the decision
  asked_at TIMESTAMPTZ NULL                   -- null: nothing waits
  decision TEXT NULL CHECK (approved, refused, suspended)
  reason TEXT NULL CHECK (the seven codes) · message TEXT NULL (10..300)
  source TEXT NULL CHECK (council_search, council_certificate, council_contact)
  decided_at NULL · decided_by_user_id NULL · check_again_on DATE NULL
  barred_at TIMESTAMPTZ NULL                  -- criterion 33: only an approval empties it
  version BIGINT · created_at · updated_at
  CHECK (decision <> 'approved' OR (barred_at IS NOT NULL) = (asked_at IS NOT NULL))   -- asked again after an approval: always barred
  CHECK (decision <> 'suspended' OR barred_at IS NOT NULL)
  CHECK (decided_by_user_id <> user_id)
  CHECK (asked_at IS NOT NULL OR decision IS NOT NULL)
  CHECK ((decision IS NOT DISTINCT FROM 'approved') = (check_again_on IS NOT NULL))
  CHECK (reason is there only for refused and suspended; message only, and always, for 'other'; source only for approved)
  INDEX (asked_at, user_id) WHERE asked_at IS NOT NULL
  INDEX (check_again_on, user_id) WHERE decision = 'approved' AND asked_at IS NULL
  INDEX (creci_state, ltrim(upper(regexp_replace(creci_number, '[^[:alnum:]]', '', 'g')), '0'))

auth.creci_check_events                       -- only grows
  id UUID PK · user_id → auth.users (whose CRECI) · team_user_id NULL (null: the person)
  event TEXT CHECK (asked, card_opened, card_shown, approved, refused, suspended)
  creci_number · creci_state · reason NULL · message NULL · source NULL
  consent_version INT NULL                    -- only of asked: the text the person read; the server refuses any but the one of today
  session_id UUID · occurred_at
  CHECK (team_user_id <> user_id) · CHECK ((event = 'asked') = (team_user_id IS NULL))
  CHECK ((event = 'asked') = (consent_version IS NOT NULL))
  INDEX (user_id, occurred_at DESC, id DESC) · INDEX (team_user_id, occurred_at DESC, id DESC)
  INDEX (creci_state, ltrim(upper(regexp_replace(creci_number, '[^[:alnum:]]', '', 'g')), '0'))   -- the search, by an old number

auth.creci_case_views                         -- only grows: criterion 23
  id UUID PK · user_id NULL → auth.users (whose case; null: a search that found nobody)
  team_user_id UUID · what TEXT CHECK (case, photo, search) · session_id UUID · occurred_at
  CHECK (user_id IS NOT NULL OR what = 'search')
  INDEX (user_id) · INDEX (team_user_id, occurred_at)

auth.notices.kind  + 'creci_check_ended'
```

- **Grants** (`grants.sql`): `platform_members`, only `SELECT`. `platform_entries`, `creci_check_events` and `creci_case_views`, `SELECT, INSERT`. `creci_checks`, `SELECT, INSERT, UPDATE`. The record of who looked cannot be changed nor erased by the API.
- **The record is not `audit.records`** nor `person_events`. The first belongs to an account, and the profile does not; the second belongs to the caller, and here somebody looks at another. `data-conventions.md` gets this exception.
- **Who of the team decided or looked has no foreign key:** a restore may lose the sign-up of somebody of the team, and must not lose with it who is barred.
- **Locks,** always in this order: login, profile, check, number of the CRECI, account. Who accepts an invitation or the rule of an agency also locks the login before the account. The change, its event and its notice are one transaction. **One file writes `creci_checks` and `creci_check_events`,** `infra/database/creci_check_rows.rs`: `lock` begins the transaction, `save` stores the row with its event, and `insert_event` alone is for the two events of the look at the card. Nobody else has an `INSERT` or an `UPDATE` of them.
- **`barred_at`** is written by a suspension, by a refusal for any reason but `card_unreadable`, and by asking again after a change of the data ended an approval. The last one goes in the transaction of the request, before the copy takes the new data.
- **For the catalogue, also while it is off:** a suspension, and a refusal for any reason but `card_unreadable`, also raise `access_epoch` of the individual account of that person, in the same transaction: the released addresses end at once, and approving again does not bring them back (K 29). Changing the data by their own hand does not raise it: there the tolerance of K 29 is the one that counts.
- **`platform_entries` is never cleaned,** and the API may not delete from it: it is a record.
- **The comparison reads the columns of `auth.broker_profiles` as they are.** `Profile::restore` fills the name and the CPF with the ones of the sign-up while the step was never saved, and those were not said by the person.
- **CPF:** the copy is stored as in the profile, and leaves the API only masked.
- **The file is not copied.** The profile owns it. Replaced or removed, it is erased as today, and the request leaves the queue by criterion 8.

### Routes

| Route | Who | Does |
|---|---|---|
| `GET /api/profile` | `Actor` | gains `creci_check`: null with the review off or without any account of the person in the list; else `state`, `is_barred` (criterion 33, in any state), `since`, `reason`, `message`, `missing`, and `history`, the last 20 |
| `POST /api/profile/creci-check-requests` | `Actor`, web | asks. Body: `identification_version`, `creci_version`, the ones on the screen; another is 409 `conflict`. And `consent_version`, of the text that the person read: another is 409 `refused`, with a sentence that asks to load the page again. 422 with the first missing field; 409 `refused` when already waiting or checked |
| `GET /api/platform/entry` | team, not entered yet | `has_two_factor`, `entered_until` or null |
| `POST /api/platform/entries` | same | password and code; 403 `two_factor_required` without two steps |
| `GET /api/platform/creci-checks?list=waiting\|due&page=` | team, entered | rows and the two counts |
| `GET /api/platform/creci-checks/search?state=&number=` | same | criterion 18 |
| `GET /api/platform/creci-checks/{user_id}` | same | the case. 404 for who never asked |
| `GET …/{user_id}/photo` | same | the bytes of the profile photo, clean, `nosniff`. 404 without one |
| `POST …/{user_id}/card-views` | same | the bytes of the card, clean, `nosniff`. One transaction locks, checks that the request waits and that the key is still the one of the profile, and writes `card_opened`; only then that same key is read. `card_shown` is written before the answer |
| `POST …/{user_id}/approval`, `/refusal`, `/suspension` | same | criteria 26 to 31. The first two carry `version`, and a repeated one is 409. The approval carries `same_number` too, and wants a `card_shown` of the same person at or after `asked_at`. The suspension carries none |

- `state` is one of `not_asked`, `waiting`, `request_changed`, `checked`, `data_changed`, `refused`, `suspended`.
- The platform routes take an optional `SignedInUser`, so that its absence is the same 404, and never `Actor`: a person of the team may have no account. **The area is a router of its own,** nested at `/api/platform` beside `/api`, and not part of `closed_api`: the tools of the chat never receive it. From the outside in: `auth::platform::hide`, `auth::protect`, the gate `auth::platform::only_the_team`, `terms_routes::close`, the routes. `hide` answers the 404 of an unknown route to everything that did not pass the gate, whatever refused it. An unknown path and a wrong method answer the same, and the wrong method without the `Allow` header that axum would add outside every layer. **The entry is asked by a layer** around every route of `cases.rs` (`only_who_entered`), and not by each use case, where one could forget it: a test goes over the routes of the contract.
- **New errors** in `shared_kernel`: 403 `platform_entry_required` (in the team, and the entry ended) and 403 `two_factor_required`.
- **For who is of the team,** the routes start closed while there are new Terms to accept (`terms_routes.rs`), without a new line there. `channel_routes.rs` does not close them, because it only looks at `Actor`: the gate refuses by itself any `Actor` that is not of the web. Who is not of the team gets the 404 before that.
- **The database down** is a 404 here too, for who is of the team and for who is not. An unknown address never asks the database, so a 500 would say that the area is there. The page finds out by `GET /api/me`.
- **The photos are cleaned** by the port `PhotoCleaner`, which `app` gives to `auth` with `properties::prepare_portrait`: WebP, turned the right way up, never larger than the file.
- The photo goes through the memory of the API, up to 10 MB each. They are read and opened one at a time for the whole team, because a large one takes some 200 MB when it is opened. `OpenPhotosUseCase` holds the turn from before the file is read until it is clean, so that who waits has no file in the memory. `PhotosWithoutMetadata` has a turn of its own too: whoever gives up in the middle leaves the first one, and the photo that is being opened goes on until the end.

## 6. Personal data

36. **New purpose for the card.** The profile says today "Comprova o CRECI informado. Não aparece para o público." The new text, in `screens/creci-check.md`, says that our team opens it. It needs the owner's approval, as every text of that table, and the Privacy Policy has to say it **[confirmar]**.
37. **Only what is needed.** We ask for the front of the card, because the back may have CPF, RG and the names of the parents. The team sees the CPF masked. Nothing of the page of the council is copied or stored: no print, no text.
38. **How long:**

| Data | Stays |
|---|---|
| Photo of the card | while the broker wants. After the decision the screen offers "Remover a foto" |
| Copy of the six data, decision, history | while the login exists; erased with it. Whether a refusal or a suspension has to outlive it, against who comes back with another login **[confirmar]**. Here it does not |
| Who of the team looked | with the history. If that person's login is erased, the id stays, without a name, as in other records |
| Who of the team opened the case | as the line above: with the login of whose case it is, and erased with it. A search that found nobody says nothing of anybody, and is never cleaned. Whether a shorter time is enough **[confirmar]** |

39. **Erasing** (`erase-account.sql`): the five tables enter the list of the person. It refuses somebody who is still in the team: first `platform-team.sql`.
40. **"Baixar meus dados":** what was checked, decisions, reasons, days and looks at the card. Never who, nor the session. Nor that a case was opened (`creci_case_views`): it is the control of our team **[confirmar]**. Nor the version of the text that the person accepted when asking: whether it has to go too, as the version of the Terms does **[confirmar]**, for the lawyer.
41. **Restore.** The complete one keeps the five tables as they are now. The plain one goes back in time, and what was opened since the copy is lost: somebody removed may be in the team again, and a suspension may be an approval again. So `docs/ops/` keeps two lists **outside the database**, as for suspended accounts, with ids and days only: who is of the team, and who is barred. Both are applied before the site opens, and every approval gets today as the day to check again. The complete one stops when somebody is barred, also by a change of the data that no column says, and the version restored has no `creci_checks`, as it does for a suspended account. It also stops the other way around: the backup has checks, and the current database has no place for them.

## 7. Threats

| Threat | What holds it |
|---|---|
| Somebody sends the card and the number of another person | name, state, type and situation in the council; photo of the profile beside the card; sign of a repeated number. **Not solved,** criterion 5 |
| Approved, then changes the number or the name | criterion 2, also while a list of ids is in use (criterion 33) |
| Runs from a suspension by changing one letter, asking again or sending a bad photo | criteria 27, 31 and 33: it compares nothing, and only an approval ends it |
| A list opened to everybody without a check | `*` with the review off does not start the API |
| Changes the photo between the look and the decision | criterion 31: the key of the card is one of the things compared while it waits |
| Session of a team person stolen | password and code to enter, 4 hours, that session only, the limits of 25 |
| Mailbox and password of a team person taken | another enrolment of the two steps does not open the area (14) |
| Someone of the team looks out of curiosity | the card only of who asked, and only while waiting; the look is recorded, and its owner reads it. Every case, profile photo and search is recorded too, and we read it each month |
| Someone approves a friend, or without looking | not their own; card opened by them; source written; the record is not erasable by the API. Two people for each approval was left out [Q1] |
| A flaw in the API gives the role | the API has no permission to write that table |
| The area is found by an outsider | with the known limits of 17, 404 everywhere, in body, status and headers, also with a wrong method, a wrong body, a write from another site or new Terms to accept |
| Link or photo passed on | no link exists. A photo of the screen is possible |
| Text typed by the broker (name, number) attacks the team's screen | React escapes it; the CSP stays; the link to the council never has data of the broker, and goes with `noreferrer` |
| A file that is not a photo | the type is checked by content at the upload, as today; `nosniff`; shown only as an image |
| False address of a council | the addresses are a constant in the code, changed by a pull request, never typed in the area |
| Guessing who is in the product, by the search | exact number, only who was decided, 30 an hour |
| The e-mail tells too much | criterion 10 |
| Flood of requests | 5 a day for each person; `CRECI_REVIEW_WORKSPACES` |

## 8. Acceptance criteria

Beside the rules above, which are criteria too:

42. **Journey:** Ana Exemplo, with a complete profile, asks. Bruno Exemplo, of the team, enters with password and code, opens the card, looks at the council, approves. Ana gets one e-mail, reads "CRECI conferido" with the day, and sees when her card was opened. She changes one letter of the number: in the next request she is no longer checked.
43. Each of the six data, changed by its real route, ends the check, and put back brings it back. Changing any other field of the profile, or removing the card after the decision, does not.
44. While waiting, replacing or removing the card takes the request out of the queue, and a decision already on the screen of the team is 409.
45. Every route under `/api/platform` answers the same 404, byte by byte and with the same headers, to: nobody signed in, an owner, an administrator of an agency, somebody removed from the team, somebody with new Terms to accept, another channel, and with the switch off. The test finds the routes by itself and sends to each: the right method, every other method, a body that is not JSON, one without a field, one too big, and a write without the same origin. It compares with the same request to a path that does not exist, and also tries an invented path inside the area.
46. With the role and without the entry, with the entry of another session, after 4 hours, with two steps turned off meanwhile, or with another enrolment: 403, and nothing is read. The same code sent twice, also at once, opens one entry.
47. With the insert in `creci_check_events` refused, of `card_opened` or of `card_shown`, no byte of the card is answered.
48. Nobody approves without having opened that card after that request, and a look whose photo failed does not count: `CreciCheck::approve` asks for the proof (`Evidence`) and refuses without it. Nor their own request, by the API or by SQL: the database has a `CHECK` for the own one, and none for the card.
49. With every column of the person filled with a marked text, no answer of the area has a link to a file, the metadata of a photo, e-mail, phone, address, bank data, full CPF or the id of an account. The e-mail and the logs have none of the marks.
50. The role of the API in the database fails to insert, change or delete in `platform_members`, and to change or delete in `creci_check_events`, `creci_case_views` and `platform_entries`.
51. The four rows of the table of criterion 33 for the list of the site, with an account in the list and one out of it (part H). And a wrong value in each variable.
    - Barred by each of the four ways, with the review on and off: out. A refusal for `card_unreadable`: nobody leaves.
    - Suspended, then changes a letter and puts it back, asks again, is refused for a bad photo, or the review is turned off: still out. Approved again: back.
    - A suspension sent while the broker changes the data or asks again always counts. Database test, with the two at the same time.
    - Checked, changes a letter, asks again: out while waiting, also with the id in the list.
52. A check that is late to be repeated still counts.
53. axe without failures; keyboard only; 360 px, and 320 px with text at 200%.

## 9. Tests

| Level | What |
|---|---|
| Unit | state for each combination of decision, waiting and changed field; same number with dots, spaces, case and zeros on the left; day to check again in `America/Sao_Paulo`; reasons and message; no intern |
| Database | each `CHECK`; two decisions at the same time; a change of the profile during a decision; the two lists and their order |
| HTTP | criteria 43 to 49; limits; exact names of each JSON; `no-store` |
| `app` | grants, erasure, restore, copy of the data, switches, Terms, channels |
| Playwright | each state of the four screens, with a simulated API |
| e2e-stack | the journey of 42 with the real storage, and the site that closes and comes back with the check (part H) |

Only invented people and numbers. No test calls the page of a council.

## 10. How to split the work

Part 0 is the tables and then the contract. After it A, B1, B2, C and D run at the same time, and **no file is in two parts.** Who needs another type or column asks for a change of part 0, and does not make a copy.

| | Part | Files, only of this part | Waits for |
|---|---|---|---|
| **0** | Tables, contract, rule, gate, switches | done first; every shared file below stays with it | nothing |
| **A** | Broker, in the server | in `crates/auth/src`: `application/usecases/{creci_check,profile}/**`, `application/repositories/{traits/,fakes/in_memory_}creci_check_repository.rs`, `infra/database/postgres_{creci_check,profile}_repository.rs`, `infra/http/profile/**` | 0 |
| **B1** | Entry of the team, in the server | in `crates/auth/src`: `application/usecases/platform/entry/**`, `application/repositories/traits/platform_entry_repository.rs`, `infra/database/postgres_platform_{access,entry_repository}.rs`, `infra/http/platform/{entry,entry_tests}.rs` | 0 |
| **B2** | Queue, case, photos, decisions | in `crates/auth/src`: `application/usecases/platform/cases/**`, `application/repositories/{traits/,fakes/in_memory_}platform_case_repository.rs`, `infra/database/postgres_platform_case_repository.rs`, `infra/http/platform/{cases,cases_tests}.rs` | 0 |
| **C** | Block in the profile | `frontend/features/profile/**`, `frontend/e2e/profile.spec.ts` | 0 |
| **D** | Area | `frontend/app/(platform)/**`, `frontend/features/platform/**`, `frontend/e2e/platform.spec.ts` | 0 |
| **E** | Whole server | `backend/app/src/tests/{creci_checks,platform_team}.rs` | A, B1, B2, F |
| **F** | Operation | new: `docs/ops/{platform-team.md,platform-team.sql,creci-check.md}`. Existing, in the turn of who has the shared files: `docs/ops/{deploy,next-deploy,erase-account,restore-after-changes,backup}.md` | 0 |
| **G** | Journey | `frontend/e2e-stack/creci-check.spec.ts` | all above |
| **H** | The list of the site (criterion 33) | `crates/sites/src/application/door.rs`; `app/src/{site_ports,config}.rs`, `app/src/tests/{sites,site_ports}.rs`; in `crates/auth/src`: `infra/database/postgres_public_broker_repository.rs`, `enterprise/entities/public_broker.rs`, `infra/http/session/mod.rs`, `with_site_accounts` of `context.rs`; the text of the panel of the site | A, and the lot of the site merged |

- **What 0 left ready, and what is in:** every route is in the contract, and written; the rule is whole in `enterprise/entities/creci_check.rs`; the reading and the writing of the row and its events, for A and B2, in `infra/database/creci_check_rows.rs`; the e-mail is written; **A to E, the guides and script of F, and the journey of G are in.**
- **Each part has its modules declared and empty.** It uses them by their path (`repositories::traits::creci_check_repository::…`), so that no `mod.rs` changes. Each file with `allow(dead_code)` says who takes that line out.
- **H is in.** With the review off and nobody ever checked, the site is as it was before it. Who is barred is out also with the review off (criterion 35).
- **The switch:** `CRECI_REVIEW_ENABLED=true` stops the API out of `APP_ENV=development`. That line leaves `config.rs` only after `security-qa` reads the code of A, B1 and B2.
- Whoever builds a part adds its documents: `broker-profile.md` with C, `access-shared.md` with D.

## What holds turning it on

**For the legal and council reading [confirmar].** Each one holds turning it on for real brokers, and none holds writing it turned off. Until an answer: the switch stays off, companies and secondary registrations stay out of the first list of accounts, and that list has brokers of one state.

1. Legal basis and text for our team to open the card, and the term to keep the decision (36, 38).
2. Whether checking by a public search is enough, whether its terms allow this use, and what makes us answer for a wrong approval.
3. Which document serves for a company, and whether the responsible broker is checked too.
4. Registration in one state and properties in another, and the secondary one.
5. Words of the councils that mean "active", and what to do with a suspension asked for by the broker (Resolution 327/92, art. 43).

**For the owner and the operation:**

6. The approval of every text marked †, and the "sim" of the owner to the six questions below. The Maestro accepted the recommendations for writing.
7. Two people of the team, each with confirmed e-mail and phone and the two steps on, added by the script.
8. The addresses of the councils read again on the day, and the Privacy Policy with the new purpose of the card.
9. The security reading of the code of A, B1 and B2, and the journey of 42 on the site.

## Out of scope

Automatic lookup; "verificado" on a public page; list or search of users; suspending accounts, moderation, complaints and remarketing in the area; levels of permission inside the team; proof of life or selfie; CNPJ and CRECI of an agency (release 11); reading the QR code; an e-mail to the team when somebody asks: they open the queue each day, and it enters when a request waits too long.

## Questions for the owner

The text follows each recommendation, accepted by the Maestro on 2026-12-27 for writing it switched off. Q3, Q4 and Q6 are a constant or a sentence, changed later without a migration. Q1, Q2 and Q5 are in the tables.

| | Question | Recommendation |
|---|---|---|
| **Q1** | Who is in the team, and does one person decide alone? | Two people from the first day, because nobody checks their own CRECI. One of them decides alone; two for each approval doubles the work before we know the volume |
| **Q2** | Password and code each time, for 4 hours? | Yes. It opens documents of other people |
| **Q3** | How often do we check again? | Every 180 days. A shorter term finds a suspension earlier, and is more work by hand |
| **Q4** | If **we** are late to check again, does the site leave the air? | No: the delay is ours. The area shows it as late |
| **Q5** | Changing the professional name also ends the check? | Yes. It is the name in the ads, and could be the one of another broker. The screen warns before |
| **Q6** | Does the public page say that we checked? | No, not before the legal reading. Only the broker reads it, in the panel |
