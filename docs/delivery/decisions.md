# Decisions

Newest first. Each entry: date, decision, who decided, why. Overrides `docs/product/brief.md` where they differ.

## 2026-12-27 — The transfer of each landlord is proposed by percentage

**Decided by the product owner:** the percentage of each landlord and the proposed amount of each transfer may be built, switched off (`TRANSFER_SHARES_ENABLED`). The person still confirms each transfer. Rules 20.1 to 20.13 of `rentals-monthly.md`.

**Decided while building; reversible:**

- **A month with a transfer from before the last change of the percentages gets no proposal.** Why: the new ones over an amount divided by the old ones would propose a correction that nobody agreed on. The cost: the person works out the rest of that month.
- **Other landlords without new percentages drop the old ones.** Why: guessing who takes the part of who left would pay the wrong person.

## 2026-12-27 — Charges that enter the book by themselves

**Decided by the product owner:** a recurring charge that the broker marks may create its expense on the due day, as Aguardando and never as paid. It comes switched off (`AUTO_CHARGES_ENABLED`). Rules: `../product/auto-charges.md`.

**Decided while building; reversible:**

- **The charge stays unpaid until somebody records the payment, which settles the same expense.** Why: an expense in Aguardando is not a payment, and a charge taken as paid would leave the notices while the bill is still owed. On a credit card it moves on, as its payment already does.
- **The line of the statement does not settle it; it leads to "Registrar pagamento".** Why: settling it by the line has to move the charge too, and move it back when the import is undone. The cost: one more step for each bill.
- **Moving "Pago até" past a month, or ending the charge, takes the expense in Aguardando out of the book.** Why: nobody could pay it any more, and it would count for ever.
- **An equal expense already in the book keeps the month from entering.** Why: an expense too many is worse than one to record by hand.
- **The routine makes up for at most 7 days.** Why: turned on again after months, it would fill the book with old bills.

## 2026-12-27 — Reminders of the agenda

**Asked by Luan:** the agenda sends notifications with sound. **Assumed while writing `docs/product/reminders.md`; Luan may revisit:**

- **Off on each device until the person turns it on.** Why: the browser only lets a page sound after a touch, and so nothing new is read for who does not want it.
- **10 minutes before and at the hour, and up to 30 minutes late.** Nothing for a follow-up without an hour: "Para hoje" already is that notice.
- **The sound is made in the browser,** with two notes and no file, so there is no licence to keep.
- **Every tab shows the notice and one makes the sound.** Why: a notice only in a hidden tab would not be seen.
- **A tab left open reads the list every 5 minutes,** so its session counts as in use. It still ends 90 days after the sign-in.
- **With the site closed, one notice, 10 minutes before, only with the hour.** Why: it shows on a locked screen. Two follow-ups at the same hour are one notice.
- **A notice that may have arrived is never sent again.** The cost: when a push service does not answer in time, that one may be lost.
- **The device is of the session, and follows its active account.** Why: signing out has to end it without anybody remembering to. The cost: who takes part in two accounts only gets the ones of the account open last on that device.
- **On by itself in production, with nothing to fill in** (Luan: a screen may not arrive hidden). The key comes from `AUTH_ENCRYPTION_KEY`, the secret that changes least, with a label of its own, and the contact is the e-mail of the support or, without it, the address of the site. The cost: whoever changes that secret also changes the key of every device, which subscribes again when Imobflix is opened there. No new library: the cryptography is `aws-lc-rs`, already in the API, checked against the example of RFC 8291.
- **Imobflix added to a home screen opens as an app of its own,** because an iPhone only gives notices to those. The cost: there it has no button to go back, which nobody tested yet.

## 2026-12-27 — The fee of the rentals goes to Financeiro through a review

**Decided by the product owner:** P4c2 of `rentals-monthly.md` may be built, and comes switched off (`RENTAL_FEES_ENABLED`) until he approves it. P4c3 waits.

**Decided while building; reversible:**

- **What was recorded with the switch off never goes to a review.** Why: the screens told the person to type that fee by hand, so it would enter twice.
- **While a fee of a rental is in the book with a wrong amount, no other of that rental is confirmed.** Why: a receipt removed and recorded again is another record, and without this the same month would have two entries. The cost: one more step before the next fee.
- **After a complete return from a backup, every review of today is asked for again.** Why: the months stay as today and the finance goes back, so a fee would be lost in silence, or stay with an old amount.

## 2026-12-27 — "Melhorar com IA" in the texts of the profile

**Decided by the product owner:** a button with a glitter icon beside "Apresentação" and "Experiência", which sends the text to Claude with the key of EasyPanel and improves it.

**Decided while building; reversible:**

- **It works with the chat turned off by the owner, and without the acceptance of the chat.** Why: only the text that the person typed goes, when they ask, and nothing is read from the records. The notice stays beside the button. The cost: turning the chat off does not turn this off; only the server does, by the key or by the list of accounts.
- **No variable of its own.** The five of the chat turn on both, for the same accounts.
- **Each use counts as one of the 30 messages of the day, and in the same ceilings.** Why: one count needs no new table, and the spend is the same money.
- **A text with a valid CPF or CNPJ is refused, not masked.** Why: a mask would end in the public presentation.
- **What is typed while the AI writes wins, and the answer is dropped,** although it was charged.

## 2026-12-25 — Migrations over a database with data

**Decided by the Maestro; reversible:**

- **`customers.stages.simple_stage` is required and has no default.** Why: a default would hide a stage saved without its simple one, and the captor of a property would read the wrong one. The cost: an API from before the column cannot create, rename or move a stage on the new database. In the rehearsal with `docker compose` the old API stops before the migrations, so nobody meets it. How EasyPanel does it was not tested: if both ran together, saving a stage would answer 500 for some seconds, and nothing would be lost.
- **When to split a new constraint:** on a table with hundreds of thousands of rows, a migration adds the `CHECK` or the foreign key as `NOT VALID`, and a later one runs `VALIDATE CONSTRAINT`, because `lock_timeout` limits the wait for the table and not the time it stays locked while every row is read.

## 2026-12-25 — How fast the months of the rentals are read

**Decided by the Maestro, after measuring; reversible:**

- **The pages of the whole account stay as they are.** They read every recorded month, with its sums made in the database. Measured with the production build, 2 CPUs and 1.5 GB, on invented data, in p95:

| Account | "Aluguéis do mês", sums and one notice of Início | The two notices of Início at once |
|---|---|---|
| Common: 50 rentals, 24 months, the last two open | 6 to 9 ms | 10 ms |
| Large: 500 rentals, 60 months, the last two open | 140 to 143 ms | 209 ms |
| Not realistic: 500 rentals, 60 months, all open | 167 to 187 ms, and 308 ms the transfers of Início | 365 ms |

  In the last two, one rental in five also has 59 older months that were never recorded.
- **The goal is 150 ms, and the two notices at once in a large account pass it: accepted.**
- **When to change it:** once an account passes 500 rentals, the query stops returning the months that are already settled. Not before, because it puts the rule of what is settled in a second place.

## 2026-12-24 — The site does not wait for the API in a deploy

**Decided by the Maestro, after measuring; reversible:**

- **`imobflix-web` has no `depends_on` of `imobflix-api` in `compose.prod.yml`.** Compose stops both old containers before it starts the new ones, so the new site never met the old API in the measure. Updating from `c08d77e5`, with invented data and Caddy up, the site was down for about 1 second without the wait and 6 to 7 seconds with it; the API, 1.3 seconds in both. If the new API never becomes healthy, without the wait the site opens and says that the problem is ours; with it, everybody gets an empty 502. Measured with `docker compose`, not in EasyPanel.

## 2026-12-23 — Chat with Claude: how long the spend keeps the login

**Decided by Luan; the legal reading still confirms the period:**

- **The login of the person leaves the record of spend 12 months after the month closes; the amounts stay.** Why: the login is only there for the ceiling of each person across accounts.
- **It also leaves when the person deletes their account, never before the month turns.** Why: their ceiling would start again. Deleting an account does not exist yet, so this part is not built.

## 2026-12-23 — Chat with Claude: stored conversations while the server has no chat

**Decided by the Maestro; Luan may revisit:**

- **For now every route of the chat answers 404** without the key, or for an account out of the list, also the ones that list, read and erase conversations. Only one account, with invented data, uses it.
- **Turning the chat off also turns off the personal book.** Turned on again, it starts off and the owner chooses again. Why: who turns the chat off does not expect it to read their private finance later without being asked.
- **Listing, reading and erasing their own conversations never needs the acceptance of the text,** also of a new version. Only asking does.
- **Before the first real account, a person lists, reads and erases their own conversations in both cases.** Why: whoever stored texts must be able to read and erase them at any time, even after the server closes the chat. Every other route keeps the 404.

## 2026-12-23 — Chat with Claude inside Imobflix

Spec: `docs/product/assistant-chat.md`. D1 (help, reading, attachments) is closed; D2 (writing with confirmation) is read again by `security-qa` before its code.

**Answered by Luan, relayed to the Maestro:**

- **The chat sees what the person already sees in the active account,** with CPF, CNPJ, RG and bank data hidden. Attachments are in the first delivery.
- **One key for everybody, in EasyPanel.** Nothing else is built for now.
- **Ceilings of USD 50 a month in total and USD 5 per account,** in variables.
- **Only his account, with invented data, until the legal reading.**
- **No conversation or file of the chat is erased by date, and conversations stay when a customer is anonymized.** The person erases by hand.
- **The owner may erase by hand, without reading, the conversations linked to a customer,** also of whoever left the account (criterion 65). Never automatic. Built only before real accounts, and the legal reading still looks at it.

**Assumed by the Maestro; Luan may revisit:**

- **Claude Opus 5.6 in his account,** changed by a variable, until cost and quality are measured.
- **In the chat, only the owner turns on personal finance, for their own conversations.** For everybody else a personal book never enters it. Changes section 10 of the brief for this channel.
- **A new version of the text stops the chat for the whole account** until the owner accepts it.
- **WhatsApp, e-mail, address, birth date, marital status and profession go to Anthropic in the open.** [confirmar] before real accounts.

## 2026-12-23 — Departure of a broker (T6, plan)

No code yet. **Answered by Luan, relayed to the Maestro:**

- **The customers of a broker without an individual account wait for 90 days,** with notices by e-mail.
- **What goes with the broker** is only what they recorded; the contract stays; a value the agency changed in the 30 days before goes with the value of the broker.

**Assumed by the Maestro; Luan may revisit:**

- **The departure writes in `auth` and `customers` in one transaction,** the only exception to events between modules, and not a precedent (`docs/adr/0003-departure-transaction.md`).
- **One path for everyone:** each customer who leaves is copied to an encrypted package, and from there to the individual account. Who has no account only stops at the package. The files are copied twice for it.
- **"Entregue ao corretor" appears at the departure,** or when the hold ends, and not when the copy ends. The original is only erased with the copy checked.
- **The other deals of a held customer** leave the agency at the departure and arrive together with the customer. The preview tells the broker.
- **A customer the broker had already removed from the list stays** among the removed. The preview and the departure page say how many they are and that they stay. The broker cannot bring them back, but can record a request of the person concerned (criterion 73).
- **A name, WhatsApp or e-mail the agency changed in the last 30 days** goes with the value of the broker, with a warning, like the other data. The three get a data fact and a kept value, as in criterion 76, because a notice does not say who wrote the previous value.
  - These three always go. The fact only decides which value goes; without a fact, the current one goes.
  - Emptying the e-mail stays allowed, and keeps the value of the broker.
  - The three do not become an item of an erasure request.
  - The kept value is in the export for the person concerned, and goes with the anonymization, like the others.
- **The terms are in one place each,** easy to change.
- **After 90 days without an account** the documents, the other protected data and the files are erased from the package, in every form; the name, the contacts and the history go on waiting. It is built turned off, with a key of its own, until the legal review [confirmar].
  - The term does not run for who already owns an individual account.
  - It waits for the e-mail of 7 days before to be accepted by the provider, up to day 120. That limit does not run while the sending fails for everyone. The date is also shown on the departure page and on entering Imobflix.
  - The key only turns on together with the one that erases the original (criterion 74), or the documents would stay hidden in the agency.
  - Turning it on erases nothing at once. The backups keep the documents until they expire.
  - Assumed by the backend, to be confirmed by the security review: the e-mail counts as failing for this person alone only on a day when the alert to the operation went out, so a provider that is down never costs anybody the documents. For who already waited when it is turned on, the limit is 30 days after the date that the warning would have.
  - Nothing goes to the audit of the agency, which would tell it who has no account. The record is on the package.

From the security review:

- **Known limit, accepted by the security review** [to confirm with the lawyer]: In a deal that stays, what the team wrote stays as it was: notes, calls, visits and proposals, the text of a follow-up, the description, the checklist, and a file with no customer named. It may mention a customer who left. Nobody can tell which text does, so nothing is hidden. The agency can edit or remove it.
- **Known limit, accepted by the security review** [to confirm with the lawyer]: a note already copied may still name someone erased afterwards, as in the deal that stays in the agency. The files without a customer named are taken out of the package.
- **After the departure, a customer the broker had removed is exported only for a registered request of the person concerned,** with the reason, the current password and the written request attached, because nobody is left to contest it. It counts in the limits, is audited, and the broker is told at once. [confirmar] the document (art. 18, § 3). Anonymizing it is direct, within the 5 years of closed deals. With the broker active nothing changes.
- **Erasing the original depends only on the checked package,** never on the arrival: the date would show who has no account.
- **During a hold the protections of criterion 36 stay,** although the membership has ended. A new request to change who brought the customer is refused, because nobody in the account can answer it.

- **The customers the broker had removed get the clock of criterion 74,** built turned off, with a configuration key of its own. Nothing is erased by a term without Luan's OK, and he has not been asked about this case yet. Until then they stay in the agency.

**Open for Luan:** holding a deal for up to 90 days, with the commission; the term of the customers the broker had removed; and whether the name, the contacts and the history of who never creates an account are erased on day 180, as the security review recommends. These and the legal review block turning agencies on, not building.

## 2026-12-23 — Protection of the broker's customer (T5)

**Assumed by the Maestro; Luan may revisit:**

- **The list of `activities.kind` becomes wider** for the requests of T5b: the new list contains the whole old one, no row changes, and the migration gives up quickly if the table is busy.
- **T5 is merged only after Luan publishes `main` and after T4b.** Until he does, `main` stays at `9bbec37`.
- **The agency offers a customer only to who already attends them.** Offering to anyone else would show the customer to someone who does not see them.
- **When a broker passes the customer to the agency and was in charge of them, they stay in charge.**
- **Without another owner or admin to answer, a request is refused** with "Precisa de outro administrador para responder".
- **Erasing data at the request of the person is immediate when who asks is who brought the customer,** as today. For a broker's customer, owner and admin open a request with a term.
- **What a colleague does to the customer also tells the broker,** not only what owner and admin do.

Taken by the developer of the task (T5a); reversible:

- **Closing a deal does not end what holds it.** Reopening it into an open stage does, as taking it out of Documentação.
- **The proposal that completes a follow-up also holds the deal,** because the person recorded it.
- **A merge that would make a deal follow a customer of another owner is refused,** like the same change made by hand.
- **The 30 days are not applied yet.** The rows keep when and by whom each fact ended; T6 reads them on the day of the departure. It must also look at the deal itself: a proposal recorded in a deal already lost creates a live fact, and only a deal in progress is held.

Notices to who brought the customer (T5b, criterion 36), **taken by the developer; the Maestro and Luan may revisit:**

- **What tells:** editing, merging, exporting or changing the person in charge of the customer; editing, moving, closing, losing or reopening a deal of which they are the main customer; and each step of a request. Creating a deal with the customer, reordering inside a column, files, follow-ups, labels and comments do not tell. An export tells and is not in the history.
- **A deal the broker does not see** is told without its link, title or fields, only with what happened and who did it.
- **Known limit:** so who brought the customer learns that a deal of theirs exists, and whether it moved, closed or was lost, also when a colleague created it without them. Criterion 36 prevails over 22 and 24, only for their own customer. Accepted by the security review.
- **A request cancelled because it lost its sense names nobody** in the notice, as in the history: the name would tell the cause.
- **Known limit:** the line of an edited deal only exists when its main customer was brought by somebody else, so who is only in the deal may deduce that from the history.
- **The old name, WhatsApp and e-mail** stay in the notice, encrypted, until the customer goes to the agency or is anonymized. The routine that erases them by time is written and off: `OWNER_NOTICE_RETENTION_DAYS`, empty. **Condition to turn agencies on:** a limit, which depends on the legal review and on Luan, because nothing is erased by time without his yes. Suggested by the security review: 180 days for seen notices, and at most the same for the old value `[confirmar]`.
- **The history** of the customer says who edited and which fields, never the values nor who became the person in charge.
- **The e-mail** goes out from 8 a.m., at most one per day, person and account, and names no customer.
- **A colleague may take the broker out of a deal of the broker's customer,** and the broker is told (36). Found by the security review of the whole version (M5) and **accepted by the Maestro as it is; Luan may revisit.**
- **In an agency, the CPF or CNPJ of a customer that a broker brought** is only filled in or changed by that broker, the owner or an admin (27). Required before agencies are turned on.

Requests to erase a customer (T5c), **taken by the developer; the Maestro and Luan may revisit:**

- **5 days to contest and 10 to attach are provisional,** two constants in one file, until the legal review and Luan confirm **[confirmar]**.
- **Nothing is erased before the days to contest end,** even with the written request already attached or the request already contested. Otherwise contesting early would hurry the erasure.
- **The request keeps the broker of the moment it was made.** If the origin changes, the terms stay with that person.
- **A "Não" about a closed deal does not undo a closing that an owner or admin already confirmed,** because an erasure has no way back; only reopening the deal ends it (36).
- **The 5 years of a closed deal also hold one item or one file,** as they hold the whole customer. Decided by the Maestro, until the legal review answers **[confirmar]**.
- **A request that was contested and then cancelled counts as one that fell:** the next one about that customer needs the written request.
- **A cancelled request drops its document.** Only an open or applied one keeps it. For how long to keep the one of an applied request depends on the legal review **[confirmar]**.
- **Attaching after the days to contest takes the current password,** because it erases within the hour. Decided by the Maestro.
- **Contesting says whether the page showed the document,** and is refused when that changed. Decided by the Maestro.
- **An open request also stops the broker from removing the customer,** or the record would leave the list while someone waits for the answer. An owner or admin who brought the customer can still erase at once, and the open request ends with it.
- **The audit of an erasure applied by the routine names who asked,** through the channel `system`.
- **Who asked is warned 2 days before the term of the written request ends.** Applied or fallen, both sides are told.
- **Known limit:** the routine erases on the server and tells no open tab. A record that was already open keeps the data on the screen until it is reloaded, as when somebody anonymizes on another computer.
- **With an unreadable database, the open requests are cancelled** by the system, and have to be made again with a whole new term.
- **A removed customer is still named to who already saw them,** in the requests to erase and in the notices, while the data is stored: the broker could not contest without knowing for whom. It changes the rule approved before, which hid the name on removal; **accepted by the security review and by the Maestro, 2026-12-23.** Erasing, merging or losing the customer still hides it.

Requests to change who brought a customer (T5b), proposed by the developer and **assumed by the Maestro; Luan may revisit:**

- **The export of a customer brings the requests about them:** destination, state, reason and date, without who asked. The reason may name someone else, so it goes to the legal review **[confirmar]**.
- **When the main customer of a deal is being changed by someone else at that moment, the change answers 409** instead of waiting, which could deadlock with a merge.
- **A customer that goes to a broker by request is not marked for review again,** because both sides agreed.
- **Every owner and admin reads the reason of a request,** not only who asked.
- **Known limit:** a request made by the agency that is cancelled with nobody named, while the customer is still there, lets the broker deduce that the document is repeated in a customer they do not see. Any refusal without an author would say the same. Accepted by the security review: the broker cannot provoke it, and learns only that another record has a CPF they already have.
- **For T6:** the departure of a broker cancels the open requests in which they are one of the sides, and accepting checks again that the broker is still active. The screen needs a state for a member who is no longer in the list: today the question before accepting keeps loading forever. `owner_notices` enters the departure: decide whether the old value goes with the broker, and leave none readable in the account after the 30 days of its copy.

## 2026-12-23 — Referral and reviews

Assumed by Maestro, Luan may revisit. The spec is `docs/product/referral-and-reviews.md`.

- **Two small starts:** "Indicado por" on the customer and on the property, and a private review by the customer after a closed deal. No amount, no payment and nothing public.
- **Who referred is a customer record,** so that protecting, exporting and erasing work as they already do.
- **A review taken by link is never published,** because the link does not prove who answered.

## 2026-12-23 — A switch for new sign-ups

Asked by the Maestro; Luan may revisit:

- **`SIGN_UP_OPEN`** closes new sign-ups with `false`. Without it, they are open; from 2026-12-25 on, in production the Deploy stops without it, because a misspelled name would open them in silence. Closed, a sign-up needs an invitation opened in the same browser.

Taken by the developer of the task; reversible:

- **The sign-up uses the e-mail that received the invitation,** or one link would open the sign-up to anyone. Another e-mail is 422 on `email`.
- **The refusal comes before any look at the logins,** so it is the same for an e-mail with a login and one without.
- **Only the creation of a login is closed.** Whoever signs up by invitation may still create an account of their own instead of accepting it.

## 2026-12-23 — Review of every screen

Assumed by Maestro, Luan may revisit. The texts are in the files of `docs/product/screens`.

- **The first use leads somewhere.** After creating the account the person goes to Início, which leads to the first customer (#148), and not to the profile. The profile stays in Configurações. #114 still has the old way and follows this one when it is merged. With no customer, Início shows only the first step, with book and profile as smaller invitations. "Cadastrar novo cliente" is always there in the search of a new deal.
- **What cannot be undone says so,** before the confirmation, and so does what would be refused. The verbs stay: "Excluir" in Financeiro, "Remover" in customers.
- **On the phone, a page that is not ready never takes a direct place.** Financeiro is the fourth button until Imóveis is turned on.
- **Agenda is in the menu:** after Negócios in the side bar, inside "Mais" on the phone. It is used every day and had no marked item.
- **"Avisos" of Financeiro becomes "Cobranças"** in the menu, the title and the links. The address stays `/financeiro/avisos`, because e-mails already sent point to it.
- **A failure of the server is not blamed on the connection.** The text about the connection is only for a request without an answer.
- **One text for trying again: "Tentar novamente"** on every button. Sentences may still say "tente de novo".
- **Removing people from an agency** waits for T6, and agencies stay off until then.

## 2026-12-23 — New acceptance of the terms, on the server (L2)

Spec: `docs/product/legal-and-own-account.md`. Asked by the Maestro; Luan may revisit:

- **A new version holds only when configured** (`TERMS_VERSIONS`). Without it, nothing changes for anybody.
- **Every signed-in route is closed to whoever did not accept, except an exact list,** checked by a test over every route.
- **With a new version pending, each person still lists, reads and erases their own conversations with the chat.** Asking and accepting the text of the chat wait for the terms. It is the rule of criterion 6 of `assistant-chat.md`. Maestro, 2026-12-24.
- **A request from a customer is read and answered before accepting,** only by the person it waits for: `OPEN_TO_ANSWER`, in `terms_routes.rs`, and `GET /api/me/requests-to-answer`, which is a reading of its own so that no list of customers opens. The active account may be changed, and the answer has only its id. Maestro, 2026-12-25.
- **Who does not accept can leave an agency by themselves [to confirm: legal review]:** `OPEN_TO_LEAVE`, only with departures on. The preview opens whole, with the names of the customers and of what goes, because nobody should confirm what cannot be undone without seeing it. Removing somebody waits for the acceptance. 2026-12-27.
- **Accepting carries the version shown;** another is 409. The API only reads and inserts in the table.

Taken by the developer of the task; reversible:

- **A version starts at midnight in São Paulo.** It can be accepted from the announcement, and accepting the last one covers the earlier ones.
- **Withdrawing the marketing consent stays open; granting it does not.**
- **A version that only tells is marked in the configuration** (`1.1@2027-06-01:notice`). Its notice shows from its date until the person dismisses it, on any device, and only while there is nothing to accept. Dismissing accepts nothing and is kept apart from the acceptances. It has no e-mail.
- **The e-mail goes only for a version that asks for acceptance and has not started,** once to each person with a confirmed e-mail and phone who did not accept it or a later one. One a second, and a refused one is tried again every hour until the date. A version configured on or after its date sends none.
- **Going back to a backup keeps the acceptances.** `restore-keep.sql` copies `auth.terms_acceptances`, `auth.terms_notices` and `auth.terms_emails` when the restored version has the tables. `backup.md`, which does not run it, saves the acceptances in a file.
- **Going back to a backup keeps the chat and the removed properties.** `restore-keep.sql` takes every table of `assistant` from the current database, never from the backup, except the conversations of a membership that was lost, which nobody could erase. A property removed since stays removed, with its history; one that was only edited goes back to the backup, as a deal does. Without the current database, and in the plain restore of `backup.md`, the conversations are emptied and the chat is turned off in every account and every open request to erase a person is cancelled, before the site opens.

## 2026-12-23 — Notice in the site form (L1)

Spec: `docs/product/legal-and-own-account.md`, L1. Found in the review:

- **The API and the screen of L1 are published together.** The older screen writes the code of the site without the notice. With only the new API published, each new or reworded form would record that the visitor read a notice that was not on the page, and that proof is never changed.
- **An unknown text gives the legal basis Procedimentos para contrato,** not Consentimento, because we do not know what the person read. `security-qa` decided. [confirmar] A person who was already a customer keeps the basis they had.
- **An agency has no public name yet,** so its link says only "Política de privacidade".

## 2026-12-23 — Properties and the captor

Spec: `docs/product/properties.md`. **Assumed by the Maestro; Luan may revisit:**

- **Properties of an agency (P3) are a condition to turn agencies on,** besides T6, the legal review and his GO.
- **The owner of a property is a customer record,** not a second registry, so CPF, RG, export and anonymization follow the rules that exist.
- **P1 is only for individual accounts,** and is built in three parts. P1a, without owner and deal, starts now, off by configuration until P1b.
- **The registry number is protected like a CPF:** with it anyone can get the owner's data at the registry office.
- **Anonymizing the only owner erases almost everything about the property;** with another owner, the property stays as it is without that person. [confirmar]
- **Photos have limits of space:** 10 GB per account and a total for the server, because they share the disk with the database. The numbers are configuration.
- **An authorization has an end date or "Prazo indeterminado",** with the end of the exclusivity apart, and there is one in force per purpose. Only one with an end date gives a notice.
- **The captor's percentage is of the total fee of the deal,** and the screen says so. How much is with Luan.

## 2026-12-23 — Limits and invitations of who left

Asked by the Maestro; the values were chosen by the developer of the task, and are reversible:

- **Invitations.** Whoever is removed, or gets a role that cannot invite, has the pending invitations they sent in that account cancelled at once. Who stays may invite the person again.
- **Files a day:** 200 per person and 1.000 per account. Customer files, profile photo and CRECI card count together. The limit of the account must be the larger, so that one colleague does not stop the other.
- **Every route that takes a file has these limits,** and a test compares `FILE_ROUTES` with the OpenAPI document. The statement import is out, because it has a limit of its own. When T5 is merged, its two routes, `POST /contacts/{id}/erasure-requests` and `POST /erasure-requests/{id}/attachment`, both with `customer:manage`, enter `FILE_ROUTES`.
- **Files at the same time:** 10 in the whole API, 3 per account and 2 per person, chosen by the Maestro for a small server. Each may take 20 MB of memory, so 200 MB of files at most. The count lives in the process: with two copies of the API, each has its own.
- **Time to send one file:** 2 minutes, enough for 20 MB at about 1.4 Mbps, a slow mobile connection. After that the place goes to the next one.
- **Known limit:** the daily limits count files, not space: 200 files of 20 MB are 4 GB a day per person. A limit by space is left for later.
- **Wrong codes of the second step:** 20 a day, besides 5 in 15 minutes. After that the second step waits until midnight, and the notice by e-mail tells the person to change the password.
- **Sign-up in progress:** a new password ends it, and signing in opens it again. Cookies from before the deploy end too.
- **Account name:** only what is a site address is refused: `://`, `www.`, a known ending like `.com` or `.com.br`, or a dot in a word followed by a slash. "S/A", "J.Silva" and "Dr.Ana" are valid.

## 2026-12-23 — Properties, first part (P1a)

Taken by the developer of the task; reversible:

- **`PROPERTIES_ENABLED` is off when missing, empty or `false`.** Since 2026-12-25 (Maestro) any other value but `true` stops the API at startup, with the name of the variable in the log, as the other switches do: a `True` typed by mistake was off without a word. The same for `DEVELOPMENTS_ENABLED` and `RENTAL_MONTHS_ENABLED`. Off, or in an agency, every route answers 404.
- **`POST /properties` takes an `action_id`:** a double click answers the first property and takes no code. If that property was removed meanwhile, the answer is 404.
- **A price sent when registering is also a line of the price history,** so who set each price is always known.
- **A text equal to the automatic title is not a manual title.** It keeps following the fields.
- **Restoring checks neither the version nor a possible duplicate.** The property comes back with the status it had.
- **A property without block or unit matches every other at the same postal code, number and complement.** The warning never blocks.

## 2026-12-24 — A registered property in a deal (P1c)

Taken by the developer of the task; reversible:

- **The link goes in the routes the deal already has** (`property_id` in creating and changing it), and the deals of a property are a filter of the list of deals. No route is new.
- **Linking replaces title, use and type, also when they were typed.** A lot or a rural property leaves the use empty. Development and floor plan stay as they are, because a registered property does not have them yet.
- **Taking the link away keeps the copied text.** Linking the same property again needs the link to be taken away first.
- **A property for sale and for rent copies the sale price.**
- **A property of any status may be linked:** the broker may be recording a deal that already happened. One emptied with an anonymized owner may not.
- **Who owned a property when a deal linked to it closed is recorded in `customers.closing_owners`,** and never leaves by reopening the deal or by leaving the property. After reopening, the 5 years count from the day the closing was recorded, as for a party of the deal.
- **Closing takes the customers in one query:** the ones of a held deal, the ones in the deal and the owners of its property, by id, before the deal (`hold_customers` in `departure_hold.rs`). A second query, or holding the owners after the deal, may end in a deadlock.
- **Mandatory before properties open to agencies (P3)** [Maestro and security-qa]:
  - The question of a closing recorded while there is a request to erase is only about the parties of the deal. It has to reach the owners of the property too.
  - The list of owners leaves out who the broker does not see, and the `PUT` with the whole list would take that owner out. The answer has to say that there is another one, without a name, and the server has to refuse to take out who the actor does not see. With a test. The screens need the same answer: with an owner the broker does not see, "O imóvel não tem proprietário informado." would be false.

## 2026-12-24 — Photos of properties (P2a), server side

Taken by the developer of the task; reversible:

- **Limits of a photo:** 20 MB, 50 megapixels, 16,383 pixels on a side and 200 MB of memory. Above that it is refused when it is sent, by the size that its header says, and never stops the others. A JPG that says its size after the first megabyte, or a file whose header lies, fails when it is prepared. One photo is prepared at a time in the whole API: one of 48 megapixels takes about 2 seconds. The limits are set before the file is opened.
- **Memory of the API, everything at the same time:** a peak of 1,207 MB, measured on 2026-12-25 with 3 GB and 2 cores and with the drawings of floor plans in it, and 1,338 MB with the small requests that the limits allow. 2,457 MB is the most that leaves 25% to spare. Alone, the peak of the process was 657 MB for the photo that takes the most (48 megapixels, very tall, progressive and in CMYK), 509 MB for files, 327 MB for copies of the own data, 171 MB for passwords, 162 MB for statements and 98 MB for reading: they do not add up, because their worst moments do not meet. Not measured: the chat and the package of a broker who left. `docs/ops/deploy.md` says when to measure again.
- **A photo narrower than a size gets one version at its own width** and no larger one.
- **`PROPERTY_PHOTOS_PER_PERSON_PER_HOUR` is 120 and apart from the daily limits of files,** so that photos do not use up the ones of customer files.
- **`PROPERTY_PHOTOS_TOTAL_GB` is 20 until the disk of the server is measured.** Each photo holds 6 MB for its versions until they are ready, and a failed one keeps them, so that trying again always has room.
- **No photo gives more than 6 MB of versions,** so the space counted is never passed. A version has at most the pixels of 2 by 3 at its width (1920 by 2880 in the largest): one much taller than wide is reduced whole, and gets narrower. What is transparent becomes white; known limit: a drawing made of white lines on a transparent background disappears, and has to be sent with a background. A floor plan that passes 6 MB in quality 95 is made again in 80. What still passes fails, as a photo that cannot be prepared.
- **The disk is read from `/` of the container,** which is on the same disk as the volumes of Docker. When it cannot be read, sending is refused.
- **The same check of the disk is made for every file** (2026-12-25), before it is read and before it counts in the limit of the day: 409 `server_full` when it would leave less than 20% free. The file of a request to erase a customer, sent with it or attached later, still enters until 10% are free, because the request has a deadline in the law. Below that it is refused, and the request is registered without the file. The confirmation of a statement goes on too. What the server itself writes, such as the versions of a photo, the package of a departure and the arrival, is not checked. The check leaves a margin, for what it does not count.
- **The alerts go to `ALERT_EMAIL`,** checked every hour: one about the photos, at 80% of their total, and one about the disk, with less than 25% free, before the 20% that stop the files. Each one at most once a day.
- **A failure of the storage does not count as one of the 3 attempts:** the photo waits as long as it already waited, from 1 minute to 1 hour, so the backup never turns a good photo into a failed one. Without its original in the storage, it fails at once.
- **Known limit: the photos of a removed property still take space of the account.** To free it, the property is restored and the photos are removed. The message of the space says that they count.
- **The cleanup runs also with `PROPERTIES_ENABLED` off,** so that a file that did not leave when its photo was erased never stays. Only the preparation depends on it.
- **The cleanup runs every hour and spares files less than an hour old,** because the file arrives before its row.
- **After a restore that keeps the current data, the photos stay as they are now,** not as in the backup: the files are the current ones.
- **New dependencies:** `webp` (the encoder of ADR 0002), `moxcms` (converts to sRGB; `image` already used it) and `rustix` (reads the free disk, because the standard library does not and `unsafe` is forbidden here).

## 2026-12-23 — Rule of the agency (T4)

**Assumed by the Maestro; Luan may revisit:**

- **T4 goes out in two deliveries.** T4a (the rule, the deadline, the acceptances and the new index) keeps `members_user_key`. T4b drops it, and is merged only after Luan says that `main` was published and which commit is in production.
- **Both conditions of Luan are met** (2026-12-23, relayed by the Maestro): he published `9bbec372`, whose backend is the one of `158c66e7`, the version of the live switch tests; and he said yes to a person taking part in more than one account, already with agencies turned off.
- **The new index is `(user_id, workspace_id)`,** not the reverse: the rule is the same, and every request looks up the memberships of a person.
- **Each acceptance is a row of `auth.rule_acceptances`,** never changed or erased. Accepting a new deadline keeps the proof of the one before.
- **A new deadline also holds for invitations already sent** and not yet accepted. If it changed after the person opened the page, the acceptance is refused and the page shows the new number.
- **A person sends at most 40 invitation e-mails a day, across all their accounts,** besides the 20 of each account. With several accounts, the limit per account alone would let one person send hundreds from our domain.

**For whoever writes the legal texts, before agencies are turned on:** the whole text of version 1, whether ticking the box is enough, and what to keep as proof. [confirmar]

Taken by the developer of the task; reversible:

- **The 10 accounts of criterion 78 count agencies only,** closed ones included. The individual account is limited to one by itself.
- **One 500 without a known cause, accepted by the Maestro.** On 2026-12-23, running the suites of the previous version (`90dc4de`) on the database without `members_user_key`, the test `what_the_broker_brought_is_not_merged_emptied_or_left_by_others` got a 500 once, when registering a customer. The reason was not recorded.
  - Discarded: a defect that repeats (10 runs alone and 4 whole runs of `auth` and `app` without it); a dependence on the index (no query names it or uses it in `ON CONFLICT`); a pause of the tests under load (a run frozen for 70 seconds passed).
  - Not proved: a connection cut by the test environment, seen once in another test.
  - What decides is the live swap with the real image: any 500 in the log of the API stops T4b. Since then a failing test prints the reason of its internal errors.
- **An agency without a deadline takes nobody in** until the owner sets one. The API never assumes 90.
- **Any member of an agency reads its rule;** only the owner changes the deadline.

## 2026-12-23 — Agencies, team and new look

Spec: `docs/product/accounts-and-team.md`.

**Said directly by Luan:** the request for agencies and for the new palette may be published, merged into `main` when the tests and the reviews pass, and change the recorded rules of the project. This replaces "Target user is the individual broker, not agencies" (Phase 1 GO). The deploy stays with him.

**Answered by Luan, relayed to the Maestro:**

- **The colors are approved:** black, white and gold, in place of the teal.
- **The customer follows the origin,** marked at registration: whoever the broker brought leaves with the broker; whoever the agency delivered stays. Changing the origin needs both sides to accept.
- **The broker takes the CPF, RG, address and files** of their own customers when leaving, besides contact and history. Without them the procedure is delayed, which can harm the customer.
- **The agency's copy is erased after 30 days,** keeping only what a closed deal requires. The erasure starts turned off and is only turned on after T6 passes its review.
- **A person may take part in more than one account** already with agencies turned off, from T4 on.
- **The colleague who starts attending a customer sees the whole record,** with CPF and files.
- **What holds a deal at a departure** is a proposal recorded or the stage Documentação.
- **5 days to contest an erasure and 10 to attach the written request: provisional.** He does not know and lets them stand; to confirm with the legal review and with him (question 11, still open).
- **The customers of a broker without an individual account wait 90 days,** with notices by e-mail (question 8, closed). The erasure at the end starts turned off, until the legal review.
- **Only what the broker recorded goes with them;** birth date, marital status and profession follow the CPF; the contract stays in the agency; if the agency changed one of these data in the 30 days before the departure, the broker's value goes, with a warning (question 9, closed).
- **Still open with him:** the hold of up to 90 days with a commission that the broker accepts or contests (2 and 7); erasing, 30 days after the departure, the customers the broker had already removed (13); and what happens to name, contact and history after the 90 days of waiting (14).

**Assumed by the Maestro; Luan may revisit** (numbers of the questions at the end of the spec):

- **Deals held at a departure** (2): for 90 days, a number the owner can set from 1 to 180. What the broker undoes in the 30 days before leaving still counts.
- **Taking the card out of Documentação ends only the fact of Documentação;** a proposal in the same deal goes on holding it. Perdido, removal and release end all of them (criterion 42).
- **After the departure, a held deal only stops being held** when it closes, is marked Perdido, is released or reaches the deadline. Moving it between stages ends nothing, and removing it is refused (42, 45, 46).
- **The preview of anonymizing counts the 5 years of the owners of a property.** `list_arrived_from` uses the same check as anonymizing, so that no request goes to the agency about a customer who cannot be erased here. Done when the two met in one branch, with a test.
- **A request made after the term of the copy of the agency also empties the properties and authorizations** that the term left there, after the 5 years of a property that was sold (`customers-ownership.md`).
- **A request to erase that the broker passed on and nobody answered outlives that term** while the person is in a property or an authorization, and only a yes takes them out. The reason of a no goes after 90 days [confirmar com o jurídico].
- **Closing, losing or releasing a held deal asks for an explicit confirmation** when the customer leaves the agency because of it (45).
- **The broker's commission is recorded after the departure,** and never delays the cut of access (43).
- **A deal closed after a request for erasure** only holds it with the confirmation of an owner or admin who is not the broker of the request; closed by one of them, it is born confirmed. Without an answer the request waits, with reminders, and nothing is erased. A "Não" holds for the whole request, and reopening ends the hold (36). [confirmar] The silence of the broker, before or after leaving, does not stop an erasure.
- **Whoever answers "Não" reads when another deal holds the data anyway,** and until what day: one already confirmed, or one closed before the request, also if it was reopened, from its last closing (36).
- **A request for erasure still open when the broker leaves** goes on, and the broker answers it on the departure page (72).


- **Requests for erasure that involve the broker** (11): 10 days for a broker who already left, and the same 5 and 10 for a single item. [confirmar]
- **The sign-ins of an assistant leave the audit of the broker** they work for (12) and go to a record that only the assistant sees.
- **A broker of an agency sees only their own customers and deals;** owner and admin see all.
- **"Cadastro repetido" compares only the CPF or CNPJ.** The same WhatsApp counts only in the review of who brought each customer, because families share it.
- The other recommendations (3 to 7) and the order of the tasks.
- **Segurança opens without an active account,** with everything below it and nothing else: who sees a sign-in they do not recognise must be able to change the password. Profile and the rest stay closed.
- **A stopped page is also dropped by a merge in another tab,** not only by an anonymization, and the text not yet copied is lost: rare, and it fails to the safe side. The same happens when either was announced less than one second before the page stopped, because the screen may not have forgotten the customer yet.

**Criteria that change,** corrected in the phase files:

| Criterion | Becomes |
|---|---|
| Phase 1, 45 | A person may belong to several workspaces, from T4 on |
| Phase 1, 59 | The events of the person go to a record of their own, from T3.1 on |
| Phase 2, 4 | In an agency, the same CPF or CNPJ may exist once per side |
| Phase 2, 75 | In an agency, a broker sees only their own deals |

The table "What changes in approved criteria" of the spec has the others, which apply when the task of each one is delivered.

**Agencies stay off** (`AGENCY_CREATION_ENABLED`) until T6 is delivered, the legal review is read and Luan gives the GO. This is an exception to "Legal confirmations do not block the deploy" (2026-12-22): the code can be deployed, turned off.

## 2026-12-23 — Record of the person (T3.1)

**Assumed by the Maestro; Luan may revisit:**

- **The entries already in the audit stay visible to the owner and admins,** neither copied nor erased. From this version on, the events of the person stay only with them, and the screen says so.
- **The marketing consent enters the record too.** Its proof stays where it was, in `auth.users`.

**For whoever writes the legal texts; the answer is a condition of the deploy of T4, not of T3.1:**

- **For how long the record is kept.** The period is a setting, `PERSON_EVENT_RETENTION_DAYS`, empty for now: nothing is erased. A value under 180 days is refused, so that a typing mistake erases nothing: 180 is our reading of article 15 of the Marco Civil. [confirmar]
- **Whether the record is enough without the IP address,** which is not stored now. An IP not stored cannot be recovered later. [confirmar]

Taken by the developer of the task; all reversible.

- **The record holds no values and no names of fields:** "Perfil alterado", not which part of it. The bank data and the Pix key have an event of their own, because that is the change a person most needs to notice. The audit used to keep the names and masked values.
- **Turning off the two-step verification through support** (`docs/ops/two-factor-reset.md`) writes in the record of the person, not in the audit.

## 2026-12-23 — Phase 3, commissions screen (3W9)

All reversible. frontend-dev.

- **"Ver lançamentos" opens Lançamentos with `comissao` in the address,** in every date and without the period, because the installments may cover years. "Ver todos os lançamentos" goes back to the period.
- **An amount or date the person edited stays** when the total or the date of the first installment changes. Another number of installments, or "Dividir igualmente", starts over. The date of "Parcela 1" and "Data da 1ª parcela" are always the same.
- **The amount of an installment gets more width than its date,** instead of 164 px each, so that R$ 999.999.999,99 fits at 360 px.
- **The fee percentage shows up to 4 decimals,** as in Negócios: it is what was agreed, not a calculated share.
- **The sheet starts on the book of the address when it is a company one,** otherwise on the first.
- **A confirmation answered as reopened or with a pending matter gets a warning,** not "Comissão confirmada." The same when the answer has another amount or book than the ones sent: the API keeps the first confirmation.

## 2026-12-23 — Phase 3, commissions (3B10)

- **A reopened deal with an installment linked to a transfer changes nothing and opens a pending matter,** even with nothing received. Cancelling one side would leave the other book counting it alone, and cancelling both would change a book the commission does not control. It is all or nothing: with one installment linked, none is cancelled. The pending matter has its own reason and does not reveal the other book. Assumed by the Maestro; Luan may review it.

Taken by the developer of the task; all reversible.

- **Parts that do not add up to the commission are refused by the API** until the request says that the person agreed.
- **The entries are described as "Comissão: {imóvel}",** or by the closing date, and never by the buyer: people of the book may have no access to customers. Their payment method is "Outro", because the sheet does not ask for it.
- **An installment the person cancelled or removed does not hold the reopening.** Only a received or a linked one does.
- **A commission with a pending matter keeps its book from being removed,** or the matter would disappear with it.
- **Confirming is safe to repeat for the same person.** Another person gets "Esta comissão já foi revisada."

## 2026-12-23 — Phase 2, privacy (C8)

**Assumed by the Maestro; Luan may revisit:**

1. **The discarded record of a merge stays, removed, with `merged_into_id`,** and is anonymized together with the one that stayed, in the same transaction, however long the chain of merges. An export brings what was left of those records in a section of its own. The old link answers 404.
2. **A deal is erased (description, contract link, reference, checklist, comments, files) only when nobody else is in it,** or when everybody else was already anonymized. **Known limit:** with another person in the deal, its description, comments, checklist, contract link and the files sent only to the deal stay, and may still mention or belong to who asked for the erasure. The API lists those deals (`GET /contacts/{id}/anonymize`) and the W7 screen shows them before confirming. If the other person leaves the deal later, the texts still stay. [confirmar] whether the notice is enough.
3. **The 5 years of a closed deal (criterion 72) come before everything,** also when the deal came from a merged record, was removed later or was **reopened**: then they count from the last closing in the history. The history has the day the closing was registered, which can be later than the close date but never earlier, so the data may be kept a little longer, never less. Taking the person out of the reopened deal does not free the data either. [confirmar]
4. **What stays after anonymizing has no personal value:** type of customer, first contact, source, legal basis, property and amounts of the deals, dates, and the proof of the consent (date, form, version of the text).
5. **A removed deal is always erased, texts and files, even with another person in it,** after the 5 years. This may delete text that speaks of the other person; the list before confirming includes these deals.
6. **The export includes what was removed and is still in the database,** marked `is_removed`: it is a copy of what exists.
7. **Activities have a version,** sent back on every edit, so a form opened before the erasure cannot write the text back.
8. **Audit records written before keep their masked values.** The record of the erasure has only ids, never the old name. The contact keeps its id, so the masked values can still be linked to the record. [confirmar]
9. **A contact removed with "Remover" (criterion 11) keeps its data in the database** until an owner or admin anonymizes it, and the text of "Remover" says so. They find it in a list of removed customers, and export or anonymize it with the same rules. Nothing is erased by itself or by date. Since 2026-12-26 they can also restore it, by the decision of that day. Approved by the Maestro on 2026-12-23; until then, whoever was removed could not be anonymized.

Taken by the developer of the task; all reversible, except for what was already merged or erased:

- **Only owner and admin, only on the web:** an MCP token never merges, exports or anonymizes. Exporting also needs `customer:document`, since CPF, CNPJ and RG go unmasked.
- **At most 10 exports per person and hour.** Each one is audited as `revealed`.
- **A merge fills the address and the RG with its issuer as a block:** when a line that both have differs, the one that stays is not touched, so two addresses are never mixed.
- **A deal where everybody was anonymized takes no new comment, checklist item or file** until another person enters it.
- **Two different CPF or CNPJ refuse the merge** (422 on `document`).
- **The export leaves out the fee, the names of other people, the people in charge and authors.** With another person in the deal, it also leaves out the loss reason, the description, the contract link, the reference, the checklist and the comments, and says so in `has_other_people`.
- **Open follow-ups of the anonymized person are removed;** the done ones stay without text.
- **"Pode ser repetido" stays on the card after a merge,** until someone dismisses it.

## 2026-12-23 — Phase 2, privacy screens (W7)

All reversible. frontend-dev.

- **Merging or anonymizing opens the next page as a new document,** and the other tabs of the same browser are told. On another device, the old data leaves the screen when the page asks the server again (on focus, for example).
- **An anonymization reloads every tab of the browser that has shown the person,** also on an earlier page, because the browser keeps earlier pages hidden in the document with the name. A tab that has shown commissions, or a history with who joined or left a deal, reloads too: they carry a name, but not the id. So does a tab told of a merge and not reloaded since. Text not saved in that tab is lost: an anonymization is rare. A tab remembers only ids, in memory.
- **The confirmation of a merge says "cadastro atual" and "outro cadastro",** with name, WhatsApp, e-mail and number of deals, because two records of one person often have the same name and WhatsApp.
- **The comparison shows "Primeiro contato em",** not the registration date, which the API does not return.
- **The API says which documents differ in the comparison** (`merge-comparison`), because the screen only has the masked numbers and two RGs with the same ending looked the same. It answers only the names of the fields, asks for `customer:document` too, and is not audited: it shows no value. In an agency, the origins are checked before any document is compared, there and in the merge, or a guessed CPF in a new record would be confirmed by the answer.
- **Anonymizing reloads every tab of the browser that shows the person,** and what was being typed there is lost. A merge reloads only a tab on the page of the discarded record; the others refresh and keep the text. If that refresh fails, they show the old data until the next one.
- **Different CPF or CNPJ already show in the comparison** that the merge will be refused; the API decides.
- **While a merge or an erasure is being sent, the sheet does not close:** it can no longer be cancelled.
- **The address of the exported file is dropped 40 seconds after the download starts,** because Safari may read it only after asking the person.
- **Who leaves the page while a merge or an erasure is sent is told what happened,** without the name of the customer: done, refused with the reason, or, when the answer is lost, that it could not be confirmed and where to check. In that last case the other tabs are not told: if it was done and nobody tries again, they keep the old data until they read it again.
- **A cancelled export may still count in the limit of the hour and in the audit,** if the request had already arrived.
- **The highlight "Pode ser repetido" on the board card is still missing** (`screens/phase-2-board.md`); the open card has the notice.

## 2026-12-23 — Phase 2, closing screens (W4)

All reversible. frontend-dev.

- **Fechado and Perdido now take cards,** and "Fechar negócio" and "Reabrir" appear in the open card. This replaces what W2 and W3 decided while the sheets did not exist.
- **"Faltam N itens para fechar" counts each empty or invalid field of the closing and each item of a person** (CPF or CNPJ, RG, address), as in the open card. The address is one item, whatever is missing in it.
- **Only the empty parts of an address are asked for.** The complement, optional, comes along when the number is missing.
- **The issuer of the RG is asked for but not required,** because the API does not require it.
- **The field is called "Valor de venda em reais",** as the shared rule for money fields asks, since the "R$" is hidden from screen readers.
- **The note about what gets locked is above the buttons,** not under them: the buttons stay fixed at the bottom of the sheet.
- **When "Recarregar" shows a deal that was already closed or lost, the sheet closes** and says that someone else changed it.
- **"Adicionar comprador" only finds registered customers.** A new one is registered in the open card, in "Adicionar participante".

## 2026-12-22 — Luan's answers to the Maestro's questions

- **Redemption of an investment:** a sixth group, Resgate, in this phase. It adds to the balance, stays outside Resultado and lowers the accumulated investments of its risk (Phase 3, criterion 95). Replaces F26. Decided by Luan.
- **Legal confirmations do not block the deploy.** A16, A17 and the Resend transfer stay as recorded and are reviewed later, without waiting for a lawyer. Decided by Luan.
- **A3 confirmed:** "Unir cadastros" stays, owner and admin only, cannot be undone, with a confirmation that lists what moves. Decided by Luan.
- External setup (Resend, Evolution, EasyPanel proxy, off-server backup) and the machine load hook are with Luan.

## 2026-12-23 — Phase 2, settings screens (W6)

Taken by the developer of the task; all reversible.

- **After a conflict the message is "Estes dados foram alterados em outro lugar. A lista já mostra a versão atual.",** because the lists reload by themselves and there is nothing left for the person to reload.
- **The confirmation to remove a label also says how many customers and deals use it** (criterion 81).
- **The ready HTML sends `consent_version` as a number,** as the published contract asks. The spec sent text, which the API refuses.
- **Line breaks of the consent text become `<br>` in the ready HTML,** without blank lines, which some WordPress editors change.
- **After creating, changing the key, or changing the text or the intent, the same sheet shows the code,** with a notice that takes the focus.
- **The ready HTML only sends through its script:** the button starts disabled, or a site without the script would put personal data in the address. Raised by security-qa.
- **The suggested consent asks for who uses the data and a contact,** and does not save with the words in brackets. The text still depends on whoever writes the legal texts.
- **Site forms are cards at every width,** because four buttons and up to 10 addresses do not fit a table row.

## 2026-12-22 — Phase 2, closing (C6)

Taken by the developer of the task; all reversible.

- **Anyone who works on customers can mark a deal as lost;** only who has `deal:close` closes and reopens.
- **Full address is CEP, street, number, district, city and state.** The complement is optional. The issuer of the RG is not required.
- **Only the typed fee is stored;** the other is always calculated from the sale value.
- **Someone without `deal:close` can lower the value below the fee.** Refusing would reveal the fee. The closing checks it again.
- **The contract link, the due date, the description and the people in charge can change in a closed deal.** The rest of what was agreed is locked.
- **The reason text belongs only to "Outro",** and stays only in the history.
- **A repeated closing answers 409,** without a second event: the page reloads and shows the closed deal.
- **Days to close count from the first contact of the main customer.**

## 2026-12-22 — Phase 2, site forms (C7)

Taken by the developer of the task; all reversible.

- **A submission does not count as movement of the deal.** There is no notice of a new lead (A12); counting it would take a stopped card out of "parados" with nobody having answered.
- **Every submission leaves an entry in the timeline,** also the one that made the card, with the name the form had on the day.
- **"Same intent" is the role in the deal:** buyer or co-buyer, or seller. Among several open deals, the last changed.
- **Who already is a contact is never changed by the site,** not even an empty e-mail: anyone can type someone else's WhatsApp.
- **The same answer for new, known, repeated, trapped and over the WhatsApp limit,** so that nobody uses the form to find out who is a customer.
- **Accepted risk: response time.** A known person with an open deal takes fewer writes than a new one, so a patient script could guess who is a customer. The limits make it slow; storing after the answer would close it, at the cost of losing a lead on a failure nobody sees. Raised by security-qa, not blocking.
- **Campaign and UTM are cut at 120 characters** instead of refused: the visitor cannot fix them.
- **The page keeps only its address,** without what comes after `?` or `#`, which may carry personal data.
- **Sites need https,** and `www` and no `www` are registered separately.
- **A form is turned off, never removed:** its consent texts are the proof of what each person accepted. Old versions of the text stay valid, because the broker may take time to update the site.
- **Only owner and admin see and manage forms** (`workspace:write`). Dismissing "Pode ser repetido" needs only `customer:write`, and is audited.
- **The proxy needed no change:** the 16 KB limit and CORS are in the API, where the sites of each form are known.

## 2026-12-22 — Phase 2, board (C2)

Taken by the developer of the task; all reversible.

- **A new card made for someone who wants to sell enters with the role `seller`,** as in the public form. Quick creation keeps `buyer` (A23).
- **A new contact made by a card gets the source chosen for the card.**
- **Moving never closes, loses or reopens.** Those need data or a reason and have their own routes (C6); the move answers 409 with what to do.
- **What makes a deal "stopped" (A6):** calls, messages, visits, proposals, notes, stage changes and completed follow-ups count as movement. Changing value, people in charge or parties does not.
- **A new participant who is not registered yet is saved first as a contact,** in a separate request, and stays registered if adding to the deal fails.
- **Interests (leads) carry their own version,** so that editing one does not conflict with editing the deal. One from the site can be edited, except for its source.
- **Saving the list of people in charge drops who already left the workspace;** until then they are only hidden. The history keeps both.
- **Two administrators changing the stages at the same moment:** the second gets 409, whatever the change.

## 2026-12-22 — Phase 2, labels and checklist (C5)

Taken by the developer of the task; all reversible.

- **A checklist item has up to 200 characters,** in one line. The spec does not say.
- **Each checklist item has its own version,** so that two people ticking different items never conflict, and two editing the same one get 409. Changing only its place moves no version.
- **Labels of a contact or a deal are saved as what enters and what leaves,** not as the whole list, so that two people never undo each other. It moves no version of the contact or the deal.
- **Labels have no version:** the last save wins, and an omitted field stays. Two saves at the same instant give 409 to the second.
- **The audit says that a label name or an item text changed, without the text,** because people write names there and audit records cannot be erased.
- **"Desfazer" adds the item again,** as a new item with the same text, tick and place, as the screen spec says.
- **The checklist does not count as movement** and is not in the deal history (A6 and criterion 40 do not list it).

## 2026-12-22 — Phase 2, contacts (C1)

Taken by the developer of the task, except the first; all reversible.

- **A number that is both a mobile and a valid CPF** is searched as document or WhatsApp. Without `customer:document` only the WhatsApp is searched, and nothing tells that a document exists. Decided by the Maestro.
- **The issuer of the RG follows the RG:** writing it needs `customer:document`.
- **Matches never mention the document,** only WhatsApp, e-mail and name.
- **Birthdays go from today to 30 days ahead,** without companies. Who was born on February 29 also turns a year older on the 28th in common years, so that the record and the agenda agree.
- **Saving without changing anything** writes no version and no audit record.

## 2026-12-22 — Phase 2, files (C4)

Taken by the developer of the task; all reversible.

- **The keys of the file kinds are the ones of the frontend** (`proof_of_address`, `proof_of_income`). The table changed, because nothing had written to it yet.
- **The file name goes in a header, not in the address,** so that it does not reach a log.
- **Opening a file is only for the web channel and limited to 60 per person per hour,** like the reveal of CPF and RG (30), and counted apart.
- **Removing a file also erases its name,** because the screen promises that it is erased for good.
- **The cleanup deletes unused files after 12 hours, every 6 hours,** so that even one failed attempt fits in the day of criterion 58.
- **The proxy accepts bodies up to 21 MB** (it was 11 MB). Each route keeps its own limit in the API.
- **Open:** a file sent only to a deal stays in the bucket after the deal is removed, out of reach.

## 2026-12-22 — Phase 2, customers base (C0)

Taken by the developer of the task; all reversible.

- **The base also creates the tables of follow-ups, labels, checklist and files,** only as schema. The board and the contact list read them while their owners are still being built.
- **A stage list is not paginated:** the board needs all of them and a workspace has at most 20.
- **The seven first stages have no audit record.** Nobody chose them, and the public form creates them without an `Actor`.
- **The audit of a contact says that the name changed, without the name,** because audit records cannot be erased and an anonymized person must not remain there.
- **WhatsApp accepts the same numbers as the client:** Brazilian mobiles and landlines, and any E.164 number with a known country code.

## 2026-12-22 — Phase 2, activities and follow-ups (C3)

Taken by the developer of the task; all reversible. Contract in `docs/conventions/customers-activities.md`.

- **The action of a follow-up has up to 200 characters,** in one line.
- **A follow-up with a time is late once that minute passes,** on the board, in the agenda and on the screen alike. No longer so: see "Late is only of the days before".
- **A removed deal takes its follow-ups and its timeline off the screens.** The rows stay in the database.
- **The contact of a follow-up must take part in its deal,** so that the next action on a card is always about someone in it.
- **Everyone with `customer:read` sees the follow-ups left by who is gone, without a person in charge,** in the list of all and in the record. Only owner and admin have the "Sem responsável" filter.
- **Activities and follow-ups have no version:** the last save wins. No longer so: an activity has a `version`, and for the follow-up see "A follow-up edited in two places". Completing or removing happens only once, and the second attempt gets 409 or 404.

## 2026-12-22 — Phase 2, agenda and Início (W5)

Taken by the developer of the task; all reversible.

- **When the filter "De quem" hides everything,** the agenda says "Nada encontrado com estes filtros" with "Limpar filtros", and keeps "Nenhum follow-up" for the person's own list.
- **An address with someone who is no longer a member,** or with "Sem responsável" for who cannot manage, shows the person's own follow-ups.
- **After the last item of a group is completed,** the group disappears and the focus goes to the list as a whole, not to a heading that is gone.
- **"Comece pelo primeiro cliente" appears while there is no customer at all.**

## 2026-12-22 — Phase 2, open card (W3)

All reversible. frontend-dev.

- **"← Negócios" goes back in the browser history** when the page before was the board or the list, so filters and scroll return. Otherwise, and in browsers without the Navigation API, it is a plain link to `/negocios`.
- **"Fechar negócio" and "Reabrir" appear only when W4 brings its sheet.** Until then a closed deal shows its notice with no button, and "Mover para" lists only the stages a card can simply move to.
- **"Pode ser repetido" waits for C7**, which adds the mark and the route.
- **A missing document is "CPF" when the RG is also missing, and "CPF ou CNPJ" otherwise:** the API does not say whether the buyer is a company.
- **Clearing the fee is allowed in the card.** It is only required to close (criterion 41).
- **A change to the due date never sends the people in charge**, because the page does not show who left the workspace and would remove them.
- **A comment is dated at the start of the current minute**, so that a clock a few seconds ahead is not refused as the future.
- **A new customer stays registered when adding them to the deal fails**, and trying again uses the same record.
- **The filter of the history is in the address** (`historico`), like the other filters.

## 2026-12-22 — Phase 2, contacts screens (W1)

Taken by the developer of the task; all reversible.

- **Any text that looks like a whole or partly typed CPF or CNPJ stays out of the address,** not only a complete one: nine digits already give the rest away. A mobile number that is also a valid CPF stays out too. The API is not asked about unfinished numbers either, since the text goes in its address; the page asks for the whole number, or for the area code in parentheses when it is a phone.
- **Known limits of that rule:** eleven digits with a 9 in the third place count as a mobile number even when they are a mistyped CPF, and a name stuck to a number ("Construtora7") counts as an unfinished CNPJ and is not searched. After a name, a CPF is held from the digit after its first point on ("Bia 529.9"): the first three digits, and one typed without points up to eight digits, look like any other number. So does the start of a CNPJ ("Bia 12.345"). "Lote 250.000" is held too, because it is the same as the start of a CPF; "Casa 1.500.000" is not.
- **The same rule holds in the shared customer search** used by the follow-up form. Asked by the Maestro after a finding of the review.
- **If the labels of a new customer fail to save,** the customer stays registered and the record opens with a warning. Nothing is sent twice.
- **A search by document ignores the filters,** because the API takes none there, and the page says so.
- **The role of the customer in each deal is read from the deal itself,** one request per deal shown (10 at a time): `GET /deals?contact_id=` does not return it.
- **A document already in use shows who has it,** with a link that opens in a new tab, so that what was typed is not lost. Only for who can see documents.
- **"Remover cliente" is in "Dados e privacidade",** the last section, where the actions of W7 will be.
- **A revealed number is hidden again after any change to the documents.**

## 2026-12-23 — Daily check of advisories, and limits on the logs

- **`cargo deny check advisories` and `pnpm audit --prod` run every day on `main`,** because an advisory can come out in a week without pull requests. Maestro, from the security review. GitHub e-mails the failure to who last changed the schedule. It checks `main`, not the version on the air, and GitHub turns the schedule off after 60 days without activity in the repository.
- **Each production container keeps at most 100 MB of log.** What has to last is in the audit, not in the logs.
- **No memory limit yet:** a wrong one takes the database down. It waits for numbers measured on the server.

## 2026-12-23 — E2E on the real stack in CI

- **`make e2e-stack` runs on GitHub on push to `main`, nightly and on demand, never on PRs.** Maestro. It adds to "CI on GitHub Actions, pull requests only" (2026-12-21). It is not a required check. It uses no secret, only the public development values of `.env.example`.

## 2026-12-23 — Backend job in parallel parts in CI

- **`backend` is now the result of `backend-checks` (format, clippy, cargo-deny) and three `backend-tests` parts:** `app`, `customers` with `finance`, and every other crate. Maestro. The single job took 7 to 10 minutes. A new crate falls into the last part by itself.
- **2026-12-25: the tests of `app` run in two halves,** `app-departures` (`tests::customer_ownership::departures`) and `app` (all the others). Maestro. Compiling took about 1 minute and running about 10, with no test over 60 s, so no few tests explain it. The same text is the filter of one half and the `--skip` of the other, and `app` checks on each run that the two lists together are the whole list.
- **The CI also runs on push to `main` when the backend changes,** which replaces "pull requests only" (2026-12-21): the repository is public, so the minutes are free. Only `main` saves the Rust cache. Before, each pull request saved its own 520 MB, which no other could read, and its first run compiled everything.
- **The Postgres of the CI does not wait for the disk** (`fsync=off`), because its data is thrown away. Never copy this to another environment.

## 2026-12-23 — Simulated E2E in three parts in CI

- **The simulated E2E runs in three parallel parts on PRs, each with its own build.** Maestro. One job reached its 20-minute limit with every test green. The build takes about 30 s, less trouble than handing it over between jobs. Lint, types, unit tests and audit are in `frontend-checks`.
- **The job `frontend` only sums up:** it is green when `frontend-checks` and every part are green. It is the name to look at before a merge.

## 2026-12-22 — Phase 2, board (W2)

Taken by the developer of the task; all reversible.

- **Fechado and Perdido do not take a card yet.** The screens to close, lose and reopen are of W4; until then these stages refuse the drop and are absent from "Mover para".
- **By keyboard the card stays where it is until dropped,** with an outline, and a gap with the customer's name shows where it goes. The focus never leaves the handle.
- **Entering another column by keyboard starts at its first position,** and coming back returns to the original one.
- **Dragging uses pointer events, with no new dependency.** The native drag of the browser does not work on touch screens and gives no control over the gap.
- **"Buscar por cliente" refuses a CPF or CNPJ, also half typed:** the search is only by name, and the number would go to the address.
- **A name of a person, label or stage that no longer exists in the address is ignored,** as if there were no filter.
- **The column that refuses the card loses its 60% opacity while it is the destination,** so that "Não aceita este cartão." is readable; the other refusing columns stay faded.
- **"Mover para" waits for the answer before closing,** and says "Negócio de {cliente} movido para {etapa}." in a toast, because at 360 px the card leaves the screen.

## 2026-12-22 — Phase 2 spec

### Assumed by Maestro (Luan may revisit)

Recommendations of the PO for what the brief leaves open. All reversible. Details in `docs/product/phase-2.md`.

- **A1. Every card is a deal and starts from a lead.** Leads have no list of their own: they are the cards in Novo, also for "Quero vender".
- **A2. WhatsApp and e-mail can repeat between contacts**, because couples share them. CPF and CNPJ cannot. The system shows likely matches and the user decides.
- **A3. "Unir cadastros" exists from this phase**, for owner and admin. Without it, a duplicate found late would have no way out. It cannot be undone.
- **A4. Sources:** the five of the brief plus Site and Outro.
- **A5. Funnel:** at most 20 stages; a stage is removed only when empty.
- **A6. A deal is "stopped" after 7 days** without activity, stage change or completed follow-up. In configuration.
- **A7. A deal accepts several people in charge.** The brief says "responsável" on the card and "responsáveis" inside it.
- **A8. Sellers' documents and the contract file are not required to close.** Property title, sale value, fee and close date are.
- **A9. The fee accepts amount or percentage; the amount in cents rules.** Zero is accepted when typed and creates no commission.
- **A10. A closed deal can be reopened, with a reason,** by whoever can close it. Closed data is locked until then, so that finance never disagrees with the deal.
- **A11. Loss reasons are a fixed list:** Preço, Crédito não aprovado, Comprou com outra pessoa, Desistiu, Sem resposta, Outro.
- **A12. No e-mail notices from customers yet,** neither for follow-ups nor for a new lead. They appear on Início, agenda and board.
- **A13. Files:** PDF, JPG, PNG or WebP, 20 MB, 50 per contact or deal.
- **A14. A site lead with a known WhatsApp joins the existing contact** without changing its data, and joins the open deal of the same intent. With several matches it creates a new contact marked "Pode ser repetido".
- **A15. Site form limits:** 5 per IP per hour, 3 per WhatsApp per form per day, 200 per form per day. In configuration. No CAPTCHA.
- **A16. Legal basis (LGPD):** consent for form leads, pre-contract procedures by default for contacts registered by the user, legitimate interest as an option. **[confirmar]** with whoever writes the legal texts.
- **A17. A contact in a closed deal cannot be anonymized for 5 years.** **[confirmar]** against Lei 9.613/98 and the COFECI rules before the deploy.
- **A18. Permissions:** the assistant works on customers and deals but sees neither documents nor the fee; the finance role sees no customers; only owner and admin merge, export, anonymize and change the funnel and the forms.
- **A19. Everyone with access to customers sees every deal of the workspace.**
- **A20. `deal.closed` and `deal.reopened` are the only contract between customers and finance,** keyed by `closing_id`. The outbox dispatcher takes only event types that have a consumer, so closings made before Phase 3 wait for it.
- **A21. Site forms come as ready HTML to paste into the site.** Imobflix hosts no form page.
- **A22. Início starts in this phase** with follow-ups, stopped deals and birthdays; each later module adds its own block.
- **A23. Quick creation assumes the person wants to buy;** the role changes in the card. A deal always keeps at least one participant.
- **A24. Labels:** 8 fixed colors, names up to 40 characters, 50 per workspace, managed by whoever works on customers.
- **A25. Closed and lost deals are never "late" or "stopped",** and a lost deal goes back to an open stage before closing.
- **A26. Customer names stay out of page titles and exported file names,** and a CPF or CNPJ typed in the search stays out of addresses and logs, because both remain in browser history. Site addresses of a form are https only.

## 2026-12-22 — Phase 3 spec

**Assumed by Maestro (Luan may revisit).** Recommendations of the PO for points the brief leaves open, taken because Luan asked not to be waited for. All reversible before the real data comes in (Phase 5). Criteria in `docs/product/phase-3.md`.

- **F1. Only Cancelado stays out of the totals.** Efetivado and Aguardando both count, because rule 2 excludes only Cancelado and rule 9 says "efetivados" when it means them. Screens always show the settled part too.
- **F2. The month is that of the entry's date.** A card purchase counts in the month of the purchase, and paying the invoice moves nothing.
- **F3. Access per book.** `finance:access` opens the area; the owner opens each book to each person, with reading and writing together. A new book starts with the owner alone. Only the owner (`finance:manage`) creates books. Someone who loses and regains `finance:access` finds the books they had.
- **F4. Audit records of finance are visible only to the owner.** An admin has `audit:read` but may not have finance access, and would read personal amounts there.
- **F5. The two sides of a transfer.** Withdrawal: Retiradas dos sócios in PJ, Outras receitas in PF. Contribution: Empresa (Gasto) in PF, Aportes dos sócios in PJ. Both can be changed. Pró-labore is a transfer from Pessoas to Trabalho.
- **F6. Company expense paid with personal money** creates the expense and the contribution, as in rule 6; choosing the personal book also creates the expense there, so it is not typed twice.
- **F7. Who sees only one side of a transfer** sees neither the other book's name nor its category, and cannot change it.
- **F8. Splitting in installments** is offered for any entry, not only the commission: leftover cents go to the first, and day 31 becomes the last day of shorter months. Removing one part can also remove the next ones still pending.
- **F9. Invoices.** The closing day belongs to the invoice that closes; the invoice has the name of the month it is due; an entry can be moved to a neighbouring invoice. Only full payment and only after the closing; what was left unpaid becomes a card debt by hand. Paying that debt later, only the interest is an expense, because the purchases already counted.
- **F10. Ended charge.** Ending freezes the late amount, takes it out of the totals and keeps it visible under Encerradas. There is no reopening.
- **F11. Paying a charge** creates the expense and moves one cycle, the oldest first. The last payment can be undone.
- **F12. Notices** go by e-mail and on screen (brief, assumption 4): one e-mail per person per day from 8:00, without amounts, to the person in charge or, if they lost access to the book, to the owner.
- **F13. Budgets** exist only for categories of Gasto and hold until changed. Exactly 100% is "Atenção"; the excess starts above it. Percentages are cut to one decimal place, never rounded up.
- **F14. Reserve goal** = months × average of the last 12 complete months, or of the months since the book's first expense. Expenses only.
- **F15. Risk is a field of the investment category**, so renaming "Baixo risco" does not break the reserve.
- **F16. Loan.** The next installment is one month away in the present value. Paying one creates the expense and counts the installment.
- **F17. Payoff plan.** Ties go to the lowest balance. Payments of settled debts pass to the next one, with and without the extra, so the saving measures only the extra. Limit of 600 months.
- **F18. Net worth** uses settled investments, loans and card debts. Open invoices stay out and the screen says so. One book at a time.
- **F19. Reconciliation** suggests equal amounts up to 5 days apart and never pairs alone.
- **F20. Import** covers bank accounts only, up to 5 MB and 5,000 lines. Everything enters as Efetivado and needs a category. The same amount and direction up to 3 days apart "looks repeated" and starts unselected. The file is not stored; the preview lasts 24 hours.
- **F21. Commission to review** counts nowhere until confirmed. Confirming chooses the book, category and installments, so a closing works even without a company book.
- **F22. Deal reopened.** Not confirmed: closed. Confirmed with nothing received: its entries are cancelled. With something received: a pending matter for the person, with no automatic reversal, like the affiliate commission in the brief. What the system does alone on an event has no `Actor`, so it is dated in the commission itself; the audit record of who reopened is that of the deal.
- **F23. The buyer's name** on a commission needs `customer:read`, which the Financeiro role does not have. Contract of `deal.closed` and `deal.reopened` agreed with the Phase 2 PO.
- **F24. No account or card numbers.** Only the last 4 digits, optional, so there is no bank data to encrypt.
- **F25. Opening balance** of a year is typed or, if not, the accumulated of the previous December. Investments made before using Imobflix enter as entries of an earlier year, with the opening balance of the first year typed so that they do not lower it.
- **F26. (Replaced on 2026-12-22 by Luan: Resgate group, Phase 3 criterion 95.) No redemption of investments in this phase.** The brief has no rule for it; it is question 1 of the spec, to be decided before the import of Phase 5.
- **F27. Starting categories of Resgate,** one per risk, in PJ and PF: "Resgate de alto risco", "Resgate de médio risco" and "Resgate de baixo risco". Without them a new book has no category for its first redemption. The names differ from those of Investimento because active names are unique in a book. Accepted by the Maestro on 2026-12-22.
- **F28. A redemption carries only the amount invested; the yield is a Receita,** so the gain enters Resultado. In this phase a statement line that joins the two stays out of the import and is entered by hand, with a warning on the screen. Accepted by the Maestro on 2026-12-22.
- **Books and lists (3B1), all reversible.** backend-dev.
  - Giving `finance:access` back returns the books the person had, as F3 says. The owner can see which ones before giving it. Saving who sees a book clears whoever is not on the list, also who has no finance access at that moment, so "Só você" stays true later.
  - Name and access of a book are saved together, with one version, as in the screen's single button.
  - A subcategory never changes category (422): the person removes it and creates another. A change made while an entry is being saved would leave the entry with a subcategory of another category.
  - Removing a category takes its subcategories out of the choices too.
  - The old days of a card are kept only if it already has an entry: with none there is no closed invoice to protect, and a typing mistake in a new card would stay forever in past invoices.
  - Book names may repeat; a repeated request to create a book gives the same one, by the id of the action.
  - The audit says that the bank and the last 4 digits of an account or card changed, not what they are.

- **Invoices (3B4), all reversible.** backend-dev.
  - An invoice is identified by its closing date. The month of the due date is only its name, because two invoices can be due in the same month (closing 30 and due 31, in February and March).
  - When the days of a card change, the open invoice runs until the next closing by the new days. It never closes on a date already past.
  - An entry moves at most one invoice away from the one of its date, and can go back. Changing its date or card later forgets the move for good. Changing the days of the card may forget it too, but only while that invoice is still open; the person can move the entry again.
  - The payment date cannot be in the future. A payment already made before the closing can be recorded with its real date, after the closing.
  - A purchase in installments takes one invoice per part, without skipping any, counted from that of the first part. The dates stay as F8 says. Before, a purchase after the closing day could put two parts in the February invoice and none in the next.
  - Purchases saved before this are not touched, by migration or by code. Who has two parts in the same invoice moves the later ones, one by one, to the next invoice in the entry. In a paid invoice, the payment has to be undone first.
  - Known limit: changing the closing day of the card, or the date or card of one part, does not place the parts again, so two may meet in one invoice. They are moved by hand.
  - Known limit: when the closing day changed after the purchase, a part may fall in an invoice that closes before its date. Closing on the 1st until 14/02 and on the 16th after it, bought on 01/01: the part of 01/03 is in the invoice of 16/02, because the change makes a short invoice and none is skipped.
  - An invoice that closed with nothing in it has no state.
  - Two payments of the same invoice are undone one at a time.
  - The payment settles an entry paired with another book even for who does not open that book: only the side of the card changes.
  - The entries of an invoice come all at once, without pages, because it is paid as a whole.
- **Transfers and reconciliation (3B3), all reversible.** backend-dev.
  - An expense paid with personal money without the personal book waits in Conciliação as a contribution without a pair, as the screen says. Pairing it later adds the personal side to the same transfer.
  - "Desfazer par" on it separates only the personal side: the expense and the contribution of the company stay together.
  - Undoing a pair gives each entry back the normal visibility of its book, description included: who opens the book may see what is in it. Assumed by the Maestro on 2026-12-22.
  - Pairing keeps the date and also the status of each side until someone edits the transfer. It accepts an entry of a card, a charge or a loan, as criterion 67 lists only the groups; then changing or removing the transfer waits for the pair to be undone.
  - A new transfer never uses a card: its method is Transferência, and Outro in an expense paid with personal money, because the form does not ask. A purchase on the personal card is entered in the PF and paired.
  - When a transfer with an entry of a card becomes Efetivado, that entry stays Aguardando: only its invoice settles it.
  - A withdrawal paired with any other book counts as paired, not only with the one chosen on the screen. If the person cannot open that book, nothing of it appears.
  - Up to 20 suggestions per entry, nearest date first.
  - Known limit: no test creates more than 20 candidates to check that cut.
  - Known limit: a double tap on "Criar o lado que falta" may answer the second request with 409 "Este lançamento já tem par." instead of the transfer just created; nothing is duplicated.
  - Known limit: an error in `description` or `note` of `PUT /finance/transfers/{id}` does not say which side it belongs to; 3W2 takes it into account.

### Finance base (3B), all reversible. backend-dev.

- Access to a book belongs to the membership, not to the user, so an invitation after a removal starts from zero without finance listening to `auth`.
- The group is stored in the entry too, tied to the category by a foreign key. The database itself then refuses to change the group of a category in use; an entry already removed counts as use.
- A new entry on something removed a moment before gets 409, instead of entering a removed card or book.
- A payment of an invoice cannot be undone after its card was removed: the entries would wait on a card that is no longer there (criterion 14).
- The id of an action belongs to who sent it and to the kind of action, and is kept without an expiry date: one small row per creation.
- An entry has a date from 1900 to 2199, a description of up to 200 characters, "(1/N)" included, and a note of up to 2,000. Names have up to 60. A monthly rate goes from 0 to 100% with 4 places.
- The audit of finance has the values, but of a text that a person types (description, name, reference, note) it only says that it changed, because it may hold the name of a person and audit records cannot be erased. Luan, 2026-12-26.

### Entries (3B2), all reversible. backend-dev.

- Saving an entry sends the whole form (`PUT`), and a field left out is refused instead of erased. The external reference is not in the form, so a change keeps it.
- An entry controlled by another action also keeps its description, form of payment, account and frequency: only category of the same group, subcategory and note change in it (criterion 24).
- "This one and the next ones" skips whatever is not pending, the chosen part included, and is refused when nothing is left to remove.
- Removing also takes the version on the screen, so nobody deletes a change they have not seen.
- Marking as Efetivado is only for an entry Aguardando. One Cancelado comes back through the form.
- Who opens only one side of a transfer does not see its description, note or external reference, because they may name the other book, and the search does not find it by them. Not even category or note can be changed (criterion 34).
- The search ignores accents and case, in description and note.

### Finance results (3B5), all reversible. backend-dev.

- A carried opening balance has one value per column: the counted accumulated of December and the settled one. With a single value, pending entries of last year would enter "Efetivado" of this year. A typed one is the same in both.
- Whoever opens a book may type its opening balance: access to a book is reading and writing (F3).
- Totals are calculated from the entries on each reading, not stored: nothing to keep in step when an entry changes.
- The opening balances screen lists the current year and those with an entry or a typed balance, not every year in between.

### Finance settings (3W1), all reversible. frontend-dev.

- Without `?secao=`, the list of sections takes the full width also on the desktop. With a section open, from lg on, the list goes to the left and the link "← Ajustes" disappears, because the list does the same.
- Accounts, cards, categories and balances are one list at every width, not a table from md on: few rows, two or three facts each.
- "Nova conta bancária" and "Novo cartão" stay above the list and are not repeated in the empty state, so the focus always has where to return.
- "Voltar ao calculado" is inside "Alterar" and asks for confirmation, because it discards a typed amount.
- A carried opening balance shows Total and Efetivado, as the rest of the area. A typed one is the same in both and shows one amount.
- Groups of categories are `h3`, under the `h2` of the section.

### Cards and invoices (3W4), all reversible. frontend-dev.

- The address of an invoice carries its closing date (`?cartao={id}&fatura=2027-01-05`), not the month of the screen spec, because two invoices can be due in the same month (3B4). Without it, or with something that is not a date, the invoice to pay first opens.
- "Lançar no cartão" waits for the entry sheet of 3W2: today it would lead to a page that does not exist.
- Until then, opening an entry of an invoice shows its data, read only, with the two buttons that move it to another invoice. 3W2 replaces this sheet by its own.
- An invoice pending again also shows its earlier payments, each with its own "Desfazer pagamento": the API undoes them one at a time.
- The payment keeps the total the person saw when opening the sheet. It only changes after a refusal, together with the message that says the new total.
- With a single bank account in the book, it comes chosen.
- "O usado soma tudo…" appears once above the cards, not in each one.

### Recurring charges (3B6), all reversible. backend-dev.

- **The daily e-mail has its own table in finance, not the `auth.notices` queue** (approved by the Maestro on 2026-12-22). It keeps the durable pattern: atomic claim per person and day, growing retries and a stable id as idempotency key. The list is built again on each attempt, so a book lost or a charge paid in between never goes out. It uses the same `EmailGateway`, through a port implemented in `app`; `auth` is not touched.
- A person in two workspaces gets one e-mail from each, because an e-mail never mixes accounts.
- Without "pago até", the first cycle is the next due date from the day of registration on. Emptying it later starts again from the day it is emptied.
- The next due date is always the first one after "pago até", also when the due day changes.
- "Pago até" does not go behind a recorded payment, and a payment is not undone after the due day or "pago até" changed: the cycle it paid is no longer the same.
- A charge can be paid in advance, one cycle at a time, and also while deactivated. An ended one cannot, but its last payment can still be undone.
- Paying is refused while the category, subcategory or card of the charge is removed: the person edits the charge first.
- A payment on a credit card whose invoice is paid is undone only after the invoice, and one whose expense is paired with another book only after the pair.
- The people of an e-mail round are read once, at its start, just before sending. Who loses access while a slow round is sending may still get the names and dates of those charges, never amounts. Accepted in the security review.
- A charge is ended and never removed. Its book then cannot be removed either.

### Charges screen (3W5), all reversible. frontend-dev.

- The block of Início uses the shared `HomeBlock`, with its texts for error and its number in the title, and comes after "Para hoje". Empty, it is not there.
- Who has `finance:access` but no book does not see the block. If that person has no other block either, Início says "Nada para mostrar no Início agora."
- While the form of a charge has unsaved changes, the actions on it (pay, undo, deactivate, end) give way to a sentence asking to save or cancel first: each of them closes the sheet and would drop what was typed.
- When this due date was already paid by someone else, the payment sheet keeps the due date it was opened with and shows the last payments. A second click asks for the same due date and is refused again.
- A category, subcategory or card that was removed, and a person who lost the book, come empty in the form with the reason, because the API does not take them back.
- There is no address for one entry, so a payment links to Lançamentos of its month, searching for the name of the charge.
- "Ver as faturas" appears on a refused undo when the charge has a card and the expense is settled: the API has one code for every refusal.
- The table of charges starts at 1280 px. Below that the list is used, because the table would scroll and hide "Registrar pagamento".
- When editing, emptying "Pago até" says that the count starts again from today, and a charge that never had it says that the count starts on the day of registration. Both are what the API does.

### Debts, assets and net worth (3B8), all reversible. backend-dev.

- The expense of a loan installment has the form of payment "Outro", because the sheet does not ask for it, and the description "Carro (13/48)".
- A loan goes up to 600 installments, the same limit as the payoff plan.
- A loan with installments recorded here is removed only after undoing them: its expenses are changed only at their origin (criterion 24).
- The number of paid installments may be corrected by hand, but not below the last one recorded here.
- The day of the first due date stays through shorter months: 31/01, 28/02, 31/03.
  - A loan registered on the last day of a short month says its day in `due_day`; it is never guessed, because day 28 is as valid as 31. Loans already saved stay as they are: who sees the wrong day edits the loan and chooses it, or types the date again in a long month.
- In a plan, a debt whose balance passes the largest amount accepted counts as one that never ends, but the others still get their term. The totals are then empty. While it is within that amount it still takes the extra when it comes first.
- A removed card stays, with its name, in the debt that already used it.
- Each list has at most 500 active records per book and is not paginated: the plan needs every debt.

### Writing many entries at once (finance base and kernel). backend-dev.

- Approved by the Maestro on 2026-12-23. `shared_kernel::outbox::publish_all` and `write_entries` insert many rows in one statement, instead of one per row: 5.000 lines of a statement kept the bank account locked during 10.000 statements. Same transaction, events, order and errors. Only when two rows break different rules at once may the other error be the one shown.

### Statement import (3B9), all reversible. backend-dev.

- No new dependency: OFX and CSV are read by two small readers in `finance`. The OFX one knows only a few tags and refuses every `<!` declaration, so there is no DTD or entity to expand.
- The 5.000 lines are transactions (OFX) or rows (CSV, without the header), not lines of text of the file.
- A CSV file is sent twice: without columns, only to read its first lines, and then with them. Keeping it in between would store the file (criterion 77).
- A card invoice, more than one bank account in the same file and a file cut in the middle are refused whole.
- "Já importada" looks at what the bank sent, so it holds after the person edits the entry. After the entry is removed, the line comes back as Nova. When the bank repeats identifier, date and amount, each imported entry explains one line.
- "Parece repetida" takes the nearest entry first. An entry Aguardando counts, a cancelled one does not.
- Known limit: taking the nearest first may leave without a pair a line that another arrangement would explain. Lines of the same amount on the 10th and 13th, with entries on the 8th and 11th: the 10th takes the 11th and the 13th comes as Nova. Explaining the most lines and still preferring the nearest needs a matching algorithm; the screen already warns that repeated amounts may be marked wrong.
- A confirmed commission waits as Aguardando on the planned day, and the money comes on another: a line up to 60 days apart, with the same amount, looks repeated and starts unticked. Before, it entered as a second income. What it does not recognize is in `finance-import.md`.
- A line that is an awaited commission settles it in the import itself, instead of being left out and settled by hand (2026-12-25). The installment takes the date and the account of the statement and keeps the rest. Only the commission suggested for the line at that moment is accepted.
- The same for an entry typed as Aguardando, in or out, with the same amount and up to 3 days apart (2026-12-25). It keeps its category. What has a record of its own is out: a transfer, a purchase on a card, a charge and a loan. An imported entry keeps its line for good (2026-12-25): back in Aguardando, that line or another one may settle it, and cancelled, the line stays Já importada. Before, going back to Aguardando deleted the line, and an entry cancelled after that came back as Nova.
- A line may also settle a commission with another amount, only when the person chooses the installment and sees the difference; the system never suggests it (2026-12-25). The installment takes the amount of the line, and the difference creates no entry, because the system does not know if it was a tax, the part of a colleague or a mistake. The expected amount is not stored apart, so that no migration is needed: it is in the answer of the import and in the audit.
- The same for what goes out: the payment of a charge or of a loan looks repeated up to 10 days apart, and the payment of a card invoice up to 3 days, by the sum of its purchases. The import used to compare the line of the invoice with nothing, and a purchase on the card with any line of the account. All start unticked and none is refused. One field of the contract, `similar.kind`, says what the line looks like. What still counts twice is in `finance-import.md`.
- The other way around, the money entered before the commission was confirmed: the confirmation asks about an income of the same amount in the chosen book, up to 60 days from an installment. It asks and does not refuse, because two equal incomes may both be real. The answer carries the id of the income the person saw, so a nearer one that appears meanwhile is asked about too. Nothing links the income to the commission: the person removes one of the two.
- The day of an OFX line is the one written in the file, whatever its time zone. Converting would change the day of files that write midnight GMT only to say the day.
- `TRNTYPE` of an OFX file is ignored: the sign of `TRNAMT` gives the direction, and the preview shows it. Known limit: a `DEBIT` with a positive amount enters as money received.
- The entries have the form of payment "Outro", because the statement does not say it in a safe way, and no external reference. Without a description, the line says "Sem descrição"; a long one is cut at 200 characters.
- Confirming deletes the preview at once. The lines left out need the file again.
- Each person has at most 30 previews open in a workspace (429 after that), so that they do not fill the database.
- The preview comes whole, without pages: the screen adds up and changes lines of every page.

### Import screen (3W8), all reversible. frontend-dev.

- The bar with the import button says how many ticked lines look repeated, with "Conferir", and the preview asks to check also the new ones, because the mark can be wrong when amounts repeat on near dates.
- "Sem categoria" and "Mudaram" become options of "Mostrar" when the person needs them. The list is that of the moment it was opened, so a line does not vanish while it is being filled in.
- When a line changes situation, its tick goes back to the default of the new one. Its category stays.
- The example of the columns is the first of the 5 lines that can be read, because many banks start the file with a balance line. An unreadable example does not stop the person: the preview shows the reasons.
- Changing the file while it is sent drops the first one. "Voltar" and "Continuar" without changes open the same preview, so they do not use up the limit of 30.
- The file picker does not filter by type: phones do not know `.ofx` and would hide it. The API recognizes the content.
- A confirmation that ends after the person left becomes a toast. When its answer was lost, the toast says to check Lançamentos before sending the file again.
- Known limit: the back button of the browser does not ask before leaving, as in the other screens. "Conciliar com o livro pessoal" leads to a page of 3W10.

### Finance results screens (3W3), all reversible. frontend-dev.

- In the statement of the year, "Saldo do mês" reads "Saldo do ano" and "Saldo acumulado" is the last line, "Saldo no fim do ano": in a whole year the two are the same number.
- "Outras ({N})" opens in place and shows the remaining categories, each with its link. Without that, its number would lead to no list (criterion 28).
- Each category also shows its Efetivado, as every total of the area does.
- On the phone, the cash flow also has "Saldo inicial" above the months and "Total do ano" after them, and the link to the Resumo of a month is inside the open row, because the row itself is a button.
- The table of the cash flow starts with "Saldo do mês" and "Acumulado", as the list on the phone does; the other columns come after them. Asked by the designer: they were out of sight at 1280 px.
- The statements stand side by side from xl (1280 px), not lg: at 1024 px the column Efetivado was cut.
- The chart of Resumo fails with its own text, "Não foi possível carregar o gráfico.", because it is another request.
- A year with entries but no Receitas or Gastos shows "Sem receitas nem gastos em {ano}." in that chart.
- "Novo lançamento" on Resumo leads to `/financeiro/lancamentos?novo=1` until the entry form exists (3W2). "Mais ações" comes with it.

### Entries screen (3W2), all reversible. frontend-dev.

- `origem` in the address is `conta-{id}` or `cartao-{id}`, because the API has one filter for each and the address must work before the catalog arrives.
- On the phone, "Marcar como efetivado" is a third line of the row, as text: an icon alone would take the width of the description.
- The totals show the sign of each group, as Resumo does.
- Below `xl`, the table shows the account or card under the description instead of in its own column, because the largest amount would not fit.
- In the entry sheet, an entry of a paid invoice links to that invoice, and one paired by hand reads "Faz parte de uma transferência entre livros", because the transfer did not create it.
- An entry of a card cannot be moved to another invoice with unsaved changes in the form: moving would make them out of date.
- Editing a transfer changes both sides with one form. While the descriptions are equal there is one field; after a pairing that joined different ones there is one per side. An error of the API in `description` that does not say the side names the books it may be in, and one in `note` says to correct it in the entry.
- When the sides of a pair have different dates or statuses, the form says that saving makes them equal.
- Without "Aportes dos sócios" or "Empresa", the form of personal money asks for that category; otherwise it is not shown when creating.
- Pending: "Mais ações" and the fixed button on Resumo, "Lançar no cartão" on Cartões, and opening an entry of an invoice in this sheet. They belong to other areas.

### Reconciliation screen (3W10), all reversible. frontend-dev.

- The menu carries the open book. When it is a personal one, it becomes "Livro pessoal" and the first company book opens beside it.
- When the access to one of the two books ends, the page says only "Livro não encontrado", never which one, and forgets the answers of both.
- On wide screens the second column of "Pareados" is "Outro lado", not "Pessoal": a withdrawal may be paired with any book. The name of the book shows when it is not the chosen one.
- A pair with a book the person cannot open shows only the side of the company, without "Desfazer par".
- With 20 suggestions, the most the API sends, the entry says that only the nearest are there.
- The lists have pages of 20. A page that empties after a pairing gives way to the last one.
- After an action, the focus moves to the next entry only if the person has not gone elsewhere. A refusal is a toast, and the list reloads.
- The fields and rules of a transfer moved from Lançamentos to `shared`, so that "Criar o lado que falta" uses the same.

### Finance goals and reserve (3B7), all reversible. backend-dev.

- Changing a goal in one month leaves a later change already made as it was: it holds until changed, and that change exists. Ending it drops the later ones too, because "from the chosen month on" has no end.
- Removing a category does not end its goal: the past months keep it, and the person ends it when they want. A removed category does not accept a new goal.
- A category that ever had a goal does not change group (409), as with entries: the goals of past months are of Gasto.
- The month of the first counted Gasto is a complete month as soon as it is over, even if the expense was on its last day.
- With no Gasto in the last 12 complete months the reserve goal is not calculated, instead of a goal of zero already reached.
- The reserve sends how many months it covers, in halves, rounded down.
- The reserve goal is rounded up to the cent, not half up: otherwise the screen could say "Meta atingida" and "Hoje cobre 2 meses e meio" for a goal of 3 months. The fictional year does not change.
- For 3W6, assumed by the Maestro: the list says the next month in which a goal has an amount of its own, even an equal one, or ends, so that the screen does not promise "até você mudar" when a change already exists; and a reserve without a goal says why, no complete month yet or no Gasto in the last 12.

### Goals and reserve screen (3W6), all reversible. frontend-dev.

- With no goal in the month, "Definir meta" is only in the empty state, not also beside the title.
- When a later month already has its own amount or the end of the goal, the sheet says "Já existe uma mudança em {mês}, e ela continua valendo." instead of "até você mudar".
- For a category without a goal in the month, the API does not say whether one starts later. So the sheet of a new goal always adds "Uma meta já definida para um mês seguinte continua valendo." Asked by QA.
- A removed category says "Categoria excluída" and, without a goal, does not offer "Definir meta".
- Without a reserve goal in reais, the card shows "Meta escolhida: {N} meses de gastos.", so that "Alterar meta" has a visible result. With nothing saved, it does not say how many months are covered.
- With no Gasto in the last 12 complete months: "Não dá para calcular a meta agora, porque não há gastos nos últimos 12 meses completos."

## 2026-12-21 — Phase 1 GO

- **Password change notice by e-mail.** Luan. After a change or a reset, the person gets the date and time and what to do if it was not them.
- **Sessions have an absolute cap of 90 days from sign-in.** Luan. Implemented in I1; the 30 days without use still apply.
- **Unfinished sign-ups are never deleted.** Luan. A future platform admin screen (Luan and his team) will use them for remarketing.
- **Sign-up gets an optional, unchecked marketing consent checkbox** ("Quero receber novidades e ofertas do Imobflix"), storing date and text version, revocable later. Luan. Only people who opted in may be used for remarketing (LGPD).

Luan gave the Phase 1 GO and accepted every recommendation in the Phase 1 question list (PO Q1–Q13, design a–i, research), except:

- **Password requires at least one special character**, on top of 10–128 chars and refusing common passwords.
- **Target user is the individual broker**, not agencies. (Replaced on 2026-12-23.) Roles stay, for the team that works behind a broker (assistant, finance); copy and priorities focus on the owner.
- **WhatsApp through Evolution API**, supporting both of its modes, chosen by configuration: the official Cloud API (template message) and Baileys (plain text, unofficial; the number can be banned by Meta). Behind the WhatsApp gateway, with a fake for dev and tests.
- **No SMS for now.** The SMS gateway trait stays with a fake only; the user retries WhatsApp.
- **E-mail through Resend**, behind the e-mail gateway, with Mailpit/fake in dev.
- **Support e-mail is a config value**, filled by Luan before deploy.

- **Only an "Ativo" CRECI unlocks publishing**; Suspenso, Cancelado and Estagiário do not. Maestro (reversible). Decree 81.871/78 requires a regular registration to advertise, and the brief already takes listings down when the CRECI lapses.

- **Phase 1 config defaults set by the PO** (reversible, in config): 5 refused documents per person/day; 20 invitation e-mails per workspace/day; second sign-in step valid 10 min; a wrong current password counts as a failed sign-in; the R$ 20/day ceiling uses a configured unit price in Baileys mode too; auditing starts at workspace creation. Maestro accepted.
- **Parallel worktrees use one Postgres per worktree** (`#[sqlx::test]` database names collide across worktrees on one server); only one `make dev` at a time (fixed container names).

- **Auth base (A0), all reversible.** backend-dev.
  - An unfinished sign-up is a row in `auth.users` without verified channels; only verified channels are unique.
  - Limits live in one struct (`AuthLimits`), injected by `app`, not in environment variables. Those written "per day" follow the calendar day in `America/Sao_Paulo`; the others are rolling windows. When several refuse, the longest wait is reported.
  - IPv6 clients are limited by their /64 network. An unreadable `X-Forwarded-For` behind the proxy has its own shared bucket, never the proxy's.
  - Authentication cookies use the `__Host-` prefix.
  - `AUTH_HMAC_KEY` and `AUTH_ENCRYPTION_KEY` (64 hexadecimal digits) are required in every environment and must differ. Outside development the API refuses to start with the keys of `.env.example` or with in-memory gateways.
  - The common-password list keeps only entries that pass the other rules, plus about 40 Brazilian ones added by hand.
  - `shortcut:` the Sao Paulo business date (`shared_kernel::clock`) uses a fixed UTC-3 offset, since Brazil has had no daylight saving since 2019. If it comes back, use a time zone database.
  - The API believes `X-Forwarded-For` only from `TRUSTED_PROXIES`. In Compose that is Caddy alone, at a fixed address; production must also list only its proxy.

- **Gateways (G1), all reversible.** backend-dev.
  - `EMAIL_GATEWAY` and `WHATSAPP_GATEWAY` choose the implementation. Outside development only `resend`, `cloud_api` and `baileys` start.
  - Development sends through Mailpit's HTTP API, not SMTP, so no SMTP library is needed.
  - Resend is retried up to 3 times with the same idempotency key. `invalid_idempotent_request` counts as sent: Resend keeps a key for 24 hours, and it already knows this one with another text. Known limit: its docs do not say whether a failed request keeps its key. If it does, an e-mail that failed and then changed its text, such as the reminder of charges, counts as sent without having left. So one id never carries news that the first text did not have, and in the queues that try for longer (Terms, requests to erase, who left) the id also has the address: who changes it meanwhile is told at the new one. The reminder of charges keeps one id a day, because the next day has another. WhatsApp is retried once, only when Meta answers with a temporary error; with an unknown outcome the user asks for a new code.
  - Delivery statuses are logged, not stored: no screen shows them and they never verify a phone. The log has a hash of the Meta message id, because the id itself contains the phone number.
  - `cargo deny` checks only the Linux and macOS targets we build. It keeps the CDLA-licensed certificate bundle, used by `reqwest` on other systems, out of the policy.
- **Sessions (A2), all reversible.** backend-dev.
  - CSRF: a write is accepted only with `Sec-Fetch-Site: same-origin` or, when the browser does not send it, with an `Origin` whose host equals `Host`. With neither, 403. No token to fetch or send, so the frontend does nothing.
  - Access tokens are signed with Ed25519. `AUTH_JWT_KEY` is a 32-byte seed in hexadecimal and the `kid` comes from the public key. `AUTH_JWT_PREVIOUS_KEY` is set only during a rotation (`docs/ops/access-token-keys.md`).
  - A refresh token replaced less than 10 seconds ago gets a new access cookie, but no refresh cookie: that is how two tabs refresh at once. After that, reusing it ends the whole session. The cost: a token stolen and used inside those 10 seconds yields one access token of at most 15 minutes, still tied to a session the user can end. If the answer to a refresh is lost on the network, the browser keeps the old token and the next refresh signs that session out, audited as reuse.
  - `POST /api/webhooks/evolution` is the only write outside the CSRF check: a server calls it, with its own JWT.
  - Sign-out accepts the access or the refresh cookie and always clears both, so it works after the access token expires.
  - "Last use" is the last refresh, so it lags real use by up to 15 minutes.
  - Session changes are audited when the person has a workspace (`session`, `created`/`deleted`); refreshes are not.
  - Only the device name ("Chrome no Windows") is stored, never the raw user agent or the IP.
  - New dependency `jsonwebtoken` (with the `aws-lc-rs` backend already in use), instead of writing JWT parsing by hand.
- **Sign-up (A1), all reversible.** backend-dev.
  - Every sign-up creates its own `auth.users` row, also when the e-mail already has a login: that row's e-mail code is never sent (the owner gets a notice) and cannot confirm it even if guessed.
  - A phone is held only by a finished sign-up. A sign-up whose e-mail was never confirmed loses its confirmed phone to whoever proves the same number later, so an abandoned attempt never locks a number.
  - A code's hash covers the code id, the address and the digits. The fifth wrong attempt already answers `code_blocked`.
  - A send refused by the provider gives back the address limits, the 60 s interval and the spending, but still counts for the 30 codes per IP per day, so the provider cannot be hammered. A WhatsApp send with an unknown outcome (timeout) counts as sent: the code works, the 60 s hold and it enters the ceiling.
  - The spending ceiling is `PHONE_CODE_DAILY_CEILING_CENTS` over `PHONE_CODE_PRICE_MILLS` (thousandths of a real, because one message costs R$ 0.035). The alert goes to `ALERT_EMAIL` on the first refused send of the day; outside development the API refuses to start without a valid one.
  - The confirmation that completes the sign-up opens the session, exactly once: the database decides which one completed it. The sign-up cookie is removed and is worth nothing afterwards, so it can never replace the password or the second step.
  - The accepted terms and marketing versions are constants in `auth` (`0.1`); a test compares the terms version with `frontend/lib/legal.ts`.
- **Workspace, members and invitations (A3), all reversible.** backend-dev.
  - Only the owner hands out finance access: an admin can neither change the grant nor give, invite to or resend the `finance` role. Otherwise an admin could reach the finances through a second person.
  - Nobody changes or removes their own membership; the owner's cannot be changed at all. A role that does not accept the finance grant drops it.
  - The daily limit of refused documents counts documents already in use. A document with wrong check digits reveals nothing and does not count. A request in progress holds one of the 5 places until it ends, so a sixth simultaneous one from the same person may get 429.
  - A refused invitation e-mail keeps no invitation and does not count in the limit. On a resend the invitation stays, but the old link is already dead.
  - An expired invitation stays in the list until resent or cancelled.
  - A workspace name goes into invitation e-mails, so it accepts no links, e-mail addresses or line separators (security-qa A3 #1).
  - Known limit: the role of whoever acts is read just before the write, so two admins who remove each other at the same instant both leave. The owner is never affected (security-qa A3 #2).
  - `WEB_URL` (required) is the origin used in e-mail links; https only outside development. Maestro approved.
- **Session on the web (F2), all reversible.** frontend-dev.
  - One refresh across tabs: the refresh runs inside a Web Lock, and a tab skips it when `localStorage` shows another tab has just done it. Only the time of the last refresh is stored there, never a token.
  - Sign-in, sign-out and an ended session load a full page instead of using the router, so no data or typed password of the previous person stays in memory.
  - One page belongs to one person and workspace. A sign-in or sign-out in another tab makes every open page drop its content and start over at `/`; so does a `GET /api/me` that answers with somebody else. Every write asks `GET /api/me` first, under the lock that sign-in and sign-out also take, and is not sent if the person changed. The cost is one more request per write.
  - A refresh gives up after 10 s and sign-in or sign-out after 15 s, so a stuck request in one tab does not hold the others.
  - The route guard runs in the browser and is only for navigation; the API is what protects the data.
  - "Sua sessão terminou" shows only when the page was already open. Someone who opens the site with an old session sees the plain sign-in form.
  - The Configurações rows follow the permissions of `GET /api/me`, not the role name.
- **Workspace, members and invitation screens (F5), all reversible.** frontend-dev.
  - The token leaves the address of `/convite` before it is sent. It stays only in the page's memory, for a retry; a reload after a failed attempt needs the e-mail link again.
  - An administrator who manages a member with the Financeiro role sees that role selected, because it is the current one. It is offered nowhere else to an administrator.
  - Results that outlive a page change (workspace created, invitation accepted) travel as one text in `sessionStorage`, removed when the next page shows it.
  - A page number beyond the end of a list goes to the last page.
  - A resend refused by the e-mail provider says that the old link is already dead.
- **Sign-up screens (F1), all reversible.** frontend-dev.
  - "Corrigir meus dados" gets the name from memory only, never from browser storage. After a reload the e-mail and phone come back from the API and the name is empty. The password never comes back and leaves memory when the page is left.
  - A sign-up refused by the daily limit says "tente de novo amanhã" instead of a wait in minutes. It is the same text for IP, e-mail and phone.
  - The links to the legal pages sit under the terms checkbox, with the version, so tapping one never ticks the box. The marketing checkbox comes after them and carries "(opcional)".
  - An incomplete code is refused on the screen ("Digite os 6 números do código."), so it does not spend an attempt.
  - "Código enviado para…" shows only while a code is out; after a failed send only the address shows.
  - When the last confirmation gets no answer, the screen reads the sign-up again and then `GET /api/me`: signed in goes on, signed out goes to `/entrar`. If the sign-up is still open, it stays on the page with the error.

- **Password recovery and second step screens (F3), all reversible.** frontend-dev.
  - The reset token stays only in the memory of the open page. A reload, or leaving and coming back, shows "Este link não vale mais" although the link still works: the person opens it again from the e-mail or asks for another.
  - "Enviar de novo" has no countdown, because the API sends no waiting time for recovery; the 3 per hour limit answers with the shared 429 text.
  - `/entrar/verificacao` checks on the server only that the second-step cookie exists. Whether it is still valid is known when the code is sent; then the person goes back to `/entrar`, keeping the page they wanted.
  - An incomplete app code is refused on the screen, so it does not spend an attempt. With one recovery code left the notice says "Resta 1.".
  - The tab title stays that of the route when a form gives way to a message ("Confira seu e-mail", "Este link não vale mais"), as on `/convite`: Next writes the route title after the page loads. The new `h1` gets the focus and is announced.

- **Password change and recovery (A6), all reversible.** backend-dev.
  - A recovery request is answered before the account is looked up and the e-mail sent, so neither the answer nor its time tells whether the e-mail has a login. `shortcut:` the send lives only in memory: if it fails or the API restarts, the person asks again. If that happens often, move it to a queue that never stores the plain token.
  - A failed send still counts in the limit of 3 per hour; otherwise known and unknown e-mails would be limited differently.
  - Besides the 3 per e-mail of criterion 14, recovery requests stop at 10 per IP in 1 h (security-qa A6 #1), counted the same for any e-mail.
  - The password change notice is sent after the commit and after the answer. A failed send is logged and does not undo the change. The three password routes run in their own task, so a client that disconnects in the middle cannot cancel the notice or the link.
  - Each user has one link: a new request replaces it, and a password change or an e-mail change kills it.
  - Someone with the e-mail confirmed and the phone still pending can recover the password too, since they can already sign in to continue.
  - An expired, used, replaced or invalid link returns the same 404.
- **Broker profile (A4), all reversible.** backend-dev.
  - A step is "Completa" when it has what a broker is expected to have, not every field. Identificação: names, document and photo. CRECI: one that counts to publish, plus the card photo. Contato: the address. Atuação: cities and specialties. Apresentação: text, languages and experience. Dados bancários: the full account or a Pix key.
  - Each step has its own version; the photo and the CRECI card save on their own and do not cause a 409.
  - Opening the CRECI card photo also writes an audit record, like revealing the document or bank data. Its link lasts 2 minutes; the profile photo link, 15.
  - Values are revealed only through the web channel, never MCP or the extension.
  - Limits: 120 characters in short fields, 2,000 in long texts, 20 in the CRECI, branch and account numbers and in the name of a social network, 50 tags of 60 characters, 5 extra phones, 10 social links.
  - Signed URLs use `S3_PUBLIC_ENDPOINT`; without it, `S3_ENDPOINT`.
- **Broker profile screens (F6), all reversible.** frontend-dev.
  - "Alterar" on a saved sensitive value and saving it empty deletes it. The field says so, and "Cancelar" keeps the saved value. It is the only way for the person to erase it.
  - A tag typed but not added is saved with the step.
  - The browser's Back between steps asks before losing changes. Back to another page does not ask (Next has no way to hold it): the draft stays in the tab's memory and is there on return. Reloading or closing the tab shows the browser's own question.
  - A revealed value hides on leaving the step or the page and is never kept in the query cache.
  - The CRECI card photo is not requested again by itself when it fails to load, unlike the profile photo: each request is audited, so one click is one record. This replaces the silent retry of the screen spec for the card.

- **E-mail and phone change (A7), all reversible.** backend-dev.
  - A change waits 30 minutes for its code and only the session that gave the password can confirm it or ask for another code. A password change ends the other sessions, so it also kills what they had started.
  - An e-mail that has another login gets the same answers; its owner receives a notice instead of a code. A phone in use is told only after the right code, and that ends the attempt.
  - The disposable-domain rule of sign-up applies to the new e-mail too.
  - Writing the current e-mail in another way (capitals, or dots and `+` in Gmail) is refused as "Este já é o seu e-mail."
  - The notice has the date and time, as in the password one, and never shows the new address. It is sent after the commit; a failed send is logged and does not undo the change.
  - Other sessions stay open after an e-mail or phone change: no criterion asks to end them.
- **Two-step verification (A5), all reversible.** backend-dev.
  - TOTP is the common profile (SHA-1, 6 digits, 30 s), the only one every authenticator app reads, written over `aws-lc-rs` and tested with the RFC 6238 vectors: no new dependency. One step early or late is accepted.
  - The API returns the secret and the `otpauth://` URI, and the frontend draws the QR code with a local library.
  - A recovery code is 12 hexadecimal characters (48 bits), shown as `a1b2-c3d4-e5f6`. One `code` field takes app and recovery codes.
  - Codes older than the last one used are refused too, and the code that turned the feature on does not sign in.
  - Turning it off deletes the secret and the recovery codes instead of a soft delete: a secret nobody uses should not stay stored. The audit record remains.
  - Audited, when the person has a workspace: on, off and each recovery code used. An unfinished setup is not.
- **Backend integration (I1a), all reversible.** backend-dev.
  - Notices of changes wait in `auth.notices`, not in `kernel.outbox`: they exist for people without a workspace, hold the address the change replaced, and a slow e-mail provider must not hold a transaction or delay the audit. A row is deleted when sent, or after 12 attempts (about 6 hours) with an error in the log.
  - The notice of too many wrong second-step codes goes out at most once per hour and account. Wrong codes while setting it up do not count.
  - No notice for "recovery codes regenerated": no route does that. Turning the verification off and on sends both notices.
  - Outside development the API refuses to start without `TRUSTED_PROXIES` (or with a network wider than /24 in IPv4 or /64 in IPv6), `NEXT_PUBLIC_SUPPORT_EMAIL`, or an https `S3_PUBLIC_ENDPOINT` on another host than `WEB_URL`.
  - Cleanups run at startup and every 6 hours inside the API process. Several processes may run them together.
  - At most 30 revealed profile values per person and hour.
  - Withdrawing the marketing consent needs no version: nothing may stand in the way of a withdrawal.
- **Security screen (F4), all reversible.** frontend-dev.
  - The QR code is drawn by `qrcode.react`, as an SVG inside the page. It has no dependencies of its own and makes no request; a QR encoder is too much code to write and maintain by hand.
  - Opening another form closes the open one and drops what was typed. While a form is being sent, or while the recovery codes are on screen, the other buttons of the page are disabled so the codes cannot be lost.
  - While the recovery codes are on screen, a link of the site loads a full page, so the browser asks before leaving. The browser's Back does not ask: the codes stay in the tab's memory and are there on return.
  - Leaving the page closes every form and forgets the password and the key.
  - If the answer that turns two-step verification on is lost, the page checks the status and says that the codes did not arrive, and how to get new ones.
  - After an e-mail or phone change, the card offers "Encerrar todas as sessões", since the other sessions stay open.
  - An error on the last step of a phone change (number in use) or a change no longer open goes back to the first step, with the password empty.
  - The marketing consent (criterion 78) is a checkbox saved on click, in its own card before the sessions. Sign-up and Segurança show the same consent text, kept next to its version in `lib/legal.ts`; "(opcional)" is a hint of the sign-up field, outside the text. It sends that version and shows the date it was given.
  - A notice for the next page can be a warning (`replaceDocument(path, { warning })`): it stays until the person closes it. Used for the last recovery code.

- **Web and ops integration (I1b), all reversible.** devops.
  - Every page renders on request, with nothing prebuilt: a static page cannot carry a nonce. The cost: a click made before the page's prefetch ends can wait for one more round trip to the server. `style-src` keeps `'unsafe-inline'`, which components need for inline styles.
  - Production is one Compose file for EasyPanel, with Caddy behind it, as in development. Evolution runs in the same file, on a network shared only with the API, so its webhook stays private and the public site answers 404 for `/api/webhooks/*`. Files are public only through Caddy, and only to read the bucket.
  - Only pages are compressed. `/api/*` answers are small and now carry secrets (two-step setup, recovery codes), so they are not (BREACH).
  - Only sign-in, sign-out and the confirmation of a sign-up code take the exclusive session lock, for up to 15 s.
- **Deploy hardening (I1c), all reversible.** backend-dev.
  - Migrations left the API's startup: a `migrate` service runs them once, as `imobflix_owner`, before the API starts. The API container never holds a password that can change the schema.
  - The permissions of `imobflix_app` are one file, applied again on every deploy, table by table. A new table without a permission fails a test instead of being open by default.
  - The API's bucket key is created again on every deploy, and every other key with the same permission is removed. To change it: change `S3_ACCESS_KEY` and `S3_SECRET_KEY` and deploy.
  - Audit actions are a closed list in the code: `created`, `updated`, `deleted`, `revealed`. Records written before keep the old words (development only).
  - Postgres logs errors without the detail line, which carried the refused CPF, e-mail or phone.

Accepted recommendations worth naming: no birth date in the broker profile; specialties and languages are public; enabling 2FA asks for the password too; "end all sessions" includes the current one; an intern CRECI does not unlock publishing; HEIC decoding off at launch (Phase 4); `serde_json::Value` allowed in `enterprise`; R$ 20/day messaging ceiling with e-mail alert to Luan.

## 2026-12-21

- **The Maestro merges PRs without asking** once CI is green and the required reviews approved. Luan. Luan deploys manually; agents never deploy and keep `docs/ops/` ready for him.
- **Compose puts Caddy in front of web and api** (`/api/*` → api, everything else → web, web runs the production build). Maestro. Mirrors the same-origin production layout; the Next dev rewrite stays only for `pnpm dev` on the host.
- **API image gets an `app healthcheck` subcommand** instead of mounting busybox into the distroless image (an experimental Compose feature). Maestro.
- **RustFS console must be disabled explicitly** (`RUSTFS_CONSOLE_ENABLE=false`). Verified by Andaime on 1.0.7: the console is on by default, contrary to the CLI help. Production uses the same setting.
- **`time` instead of `chrono`, `aws-sdk-s3` instead of `object_store`.** backend-dev. `cargo deny` flags chrono as unmaintained (RUSTSEC-2026-0543) and `object_store` depends on it; now no crate in the tree uses chrono.
- **Each module keeps its own sqlx migrations table** (`<schema>._sqlx_migrations`). backend-dev. Keeps migration ownership per module.
- **Dev actor is a middleware** (`inject_dev_actor`, only when `APP_ENV=development`); handlers extract `Actor` or return 401. backend-dev. Phase 1 replaces only that layer.
- **Outbox retry policy:** a failed event retries after 2^attempts seconds, capped at 1 h; after 15 attempts (about 4 h) it gets `failed_at` and leaves the queue, with one error log. Forja, verified by Ferrugem. Since 2026-12-25 `ALERT_EMAIL` hears every day of the ones that gave up, and `docs/ops/gateways.md` says how to put one back. `shortcut:` that count reads the whole table every 10 minutes. Before the table has 1 million events, when the query takes more than 1 second, or together with the next migration of the kernel: create an index on `(failed_at) WHERE failed_at IS NOT NULL AND processed_at IS NULL`, and split the query into two counts, one for each partial index.
- **`serde_path_to_error` as a direct backend dependency:** reads the failing field from axum's query rejection so 422 points at it; it was already in the lockfile through axum. Forja.
- **Host ports are configurable in `.env`** (`POSTGRES_PORT`, `RUSTFS_PORT`, `MAILPIT_SMTP_PORT`, `MAILPIT_UI_PORT`) because the host is shared with other projects.
- **No `party` crate for now.** Luan. `customers` and `referrals` own their own person entities; create it only when a concrete need appears.
- **Phase 0 example module is `audit`** (record and list audit entries). Luan. It is real, every phase uses it, and nothing gets thrown away.
- **Same-origin deployment: the web app serves the API under `/api`** through one reverse proxy. Luan. Auth cookies stay `SameSite=Lax` with no CORS. The real domain is chosen at deploy time.
- **Transactional email starts as a fake gateway plus Mailpit in Compose.** Maestro. No paid provider until Luan's GO, before the first deploy.
- **CI on GitHub Actions, pull requests only**, running lint and tests. Maestro. Keeps private-repo minutes low.
- **Repository made private** before the first push. Luan.

### Debts and net worth screens (3W7), all reversible. frontend-dev.

- The list of card debts always shows the current plan. With an extra in the simulator, a sentence says so, because the numbers of each debt are not those of the simulation.
- An extra of zero, or an address with an invalid `extra`, is the same as no extra. When only one of the two plans ends, or the extra changes nothing, the result has its own sentence.
- Without one of the two lists, the total of debts is not shown: a partial sum would read as the whole.
- The button that records an installment says its number, "Registrar parcela 13". When someone else has just recorded it, the sheet moves to the next one, and the label is what tells a retry from a new payment. It never moves without that refusal.
- "Desfazer última parcela" is in the sheet of the loan, also for a paid-off one, and gives way to a sentence while there are changes to save, as in Avisos.
- The next due date of a new loan starts empty, not today: today would almost always be wrong.
- A removed card stays selectable in the debt that already uses it, because the API accepts it.
- The table of card debts starts at 1280 px, and the two columns of Patrimônio too: with the menu open, neither fits at 1024 px.
- The balance of a debt cannot be zero, so its help says "Quitou? Exclua a dívida."

### Several accounts screens (T4b). Assumed by Maestro; Luan may revisit

- After creating an account or accepting an invitation, the buttons are "Abrir a conta" and "Ficar na conta atual", not "Ir para {conta}": a name may have 80 characters. The names of both accounts are right above, and describe the buttons to screen readers.
- "Criar imobiliária" and "Criar conta individual" are only in the list of accounts, not in "Escolha uma conta".

## 2026-12-24 — Owners and registry number of a property

Chosen by the developer of P1b; the Maestro may revisit:

- **The customer and the properties they own are written in one transaction** (`docs/adr/0004-owned-properties-transaction.md`, accepted by the Maestro and `security-qa`).
- **An anonymized property also keeps the state (UF),** which is part of the city. Its title is category and city.
- **An anonymized property that is removed does not come back:** it is not in "Imóveis removidos" and cannot be restored.
- **Revealing a registry number counts with revealing CPF and RG:** 30 an hour per person.
- **The search hash of the registry number has a key of its own, made from the encryption key.** There is no new variable to configure.
- **Two registry numbers are the same without looking at punctuation, spaces or case.** The registry office is not recorded, so two offices may use the same number: the screen only warns.

## 2026-12-24 — Files and authorization of a property (P2b), server side

Decided by the Maestro:

- **An authorization given with others stays, with its signed file, also when the property is left without an owner** and the other person who gave it no longer owned it (criterion 20). Erasing cannot be undone, and keeping can be corrected later. The one-year keeping of the contract against a request of the owner is another question, and is still open. **[confirmar]**
- **An authorization that was given only by someone else stays in a property that is left without an owner:** it goes with the person who gave it. **[confirmar]**
- **A signed file that stays is renamed "Autorização assinada",** with its extension, when who gave it is anonymized, and so are all the ones of a property left without an owner: the name may have the one of who left.
- **The export of an owner never has the name of a file of a property,** which may have the one of another owner: only the kind and the date.
- **The signed file can be sent or replaced also when another authorization took the place,** while the property is open, so that the data of somebody can leave it.
- **An authorization registered by mistake is not removed, for now:** it is corrected, and its file replaced.
- **An authorization that has not started is corrected, not ended.**
- **The confirmation of anonymizing lists every file that stays,** of the properties that the person owns or gave an authorization for, in `kept_property_files`. The ones about to be erased are not listed. The photos that stay are only counted, by property, in `kept_property_photos`. So are the authorizations that are erased with the person, in `erased_property_authorizations`, and the ones that stay without them, in `kept_property_authorizations`. **Limit:** a former owner who gave no authorization is not found.
- **Anonymizing erases only the properties and authorizations that were shown.** The preview has their ids: the properties with `has_other_owners` false, and each line of `erased_property_authorizations`. The screen sends them in `erased_property_ids` and `erased_authorization_ids`. One that is not in the list answers 409 `conflict`, and nothing changes. They are compared by id, never by how many. The request to erase has no 409: the routine applies what is true on its day.
- **P3, required before properties are turned on in agencies:** `POST /properties` with an `action_id` already used by another person of the account answers 404, as the follow-up does.
- **The notice of an authorization that ended stays until it is ended by hand, replaced, or the status of the property changes.** It has no date to go away.
- **When the last person who gave it is anonymized, data and file are erased,** even if the property has today other owners, who did not give it.
- **"To whom it was given" is required,** up to 120 characters, and never filled in by the system.
- **A new authorization takes the place of the current one from its start, and the old one never comes back,** also when the new one ends first. The history shows both.
- **Filter "Autorização":** "em vigor" includes the one about to expire, which is also in "vencendo ou vencida"; one ended by hand is "sem autorização". A property for sale and rent is shown if any of its purposes fits; with the filter of purpose, only that one counts.
- **Limits:** 50 files per property, 20 MB each, and the signed file does not count as one of the 50. Opening them counts with opening the files of customers, 60 an hour per person. The space limit of the photos does not count files.

Taken by the developer of the task; reversible:

- **At most 100 authorizations per property.**

## 2026-12-25 — Search of properties by neighborhood and city

- **No index and no new column.** The neighborhood and the city are compared inside the query of the list. `search_text`, which has an index, stays as it was, so there is no migration.
- **Measured** with invented rows, one query in Postgres 18: 500 properties of an account take 2 ms, the same as before; 5,000 take 16 ms (2 ms before); 20,000 take 62 ms (5 ms before). The list makes two of them, the page and the count.
- **Look at it again** when one account passes 20,000 properties: then the two fields need an index of their own.

## 2026-12-25 — Início starts with what is of today

Decided by the Maestro; the product owner may review it:

- **"Para hoje" shows the follow-ups of today first, up to 5, and then up to 3 late ones.** Before, the five oldest came first, and five late ones hid a visit of the same day. The number in the title is still of all of them, and "Ver agenda (mais 4)" says how many are not in the block.
- **The blocks go by what cannot wait:** today, late rents, transfers, charges, birthdays, stopped deals, and last the authorizations, rentals and price lists of the next weeks. The notices of properties were above "Para hoje" before.

## 2026-12-25 — A follow-up edited in two places

- **Editing says what the person saw.** `seen` in `PUT /follow-ups/{id}` has the six fields as they were on the screen. When the follow-up is no longer so, nothing is saved: 409 `refused`, "Este follow-up mudou em outro lugar. Feche, confira e edite de novo.". No version and no migration.
- **All six, and not only the action and the date:** a page left behind also gave the follow-up back to who had it before.
- **The same save sent again is not a change:** it answers 200 and writes nothing.
- **Without `seen` the last save wins, as before,** so that a page opened before the update keeps saving.

## 2026-12-25 — Many people at the same time

- **The API keeps its 10 connections to the database.** They fill only when the processor is already all in use, and then more of them would not help.
- **Measured** with the release build and the limits of production, on a GitHub runner with 4 cores: 60 accounts, 1.2 million entries, and in each stage pages, saves, photos and one statement of 500 lines. Nothing failed.

  | | 10 people | 30 | 60 | 60 without a pause |
  |---|---|---|---|---|
  | Requests a second | 12 | 42 | 82 | 300 |
  | Início, median / 95% within | 35 / 51 ms | 33 / 46 ms | 38 / 66 ms | 1,340 / 1,607 ms |
  | The slowest page or save | 87 ms | 109 ms | 152 ms | 2,268 ms |
  | Connections in use, on average | 0.1 | 0.3 | 0.8 | 7.5 |
  | Cores in use, API / Postgres | 0.06 / 0.10 | 0.22 / 0.28 | 0.40 / 0.56 | 1.14 / 2.30 |
  | Memory of the API, at most | 148 MB | 149 MB | 151 MB | 170 MB |

  The first three pause 2 to 6 seconds between pages, as people do. The last one is an effort on purpose: there the processor ends first, most of it in Postgres, and a page takes 1 to 2 seconds.
- **What it does not prove:** the server is shared and has another processor and another disk. Who asked was on the same machine, without the internet, HTTPS, a browser or the site. Several people in the same account were not measured, and each stage took about a minute.
- **Look at it again** when Postgres uses more than half of the processor of the server for long, or when a page of the day passes 1 second.
- **Left as an option:** a request waits up to 30 seconds for a connection. Waiting 5 would answer sooner if the database stopped, but nobody waited even 2 here, so it stays.

## 2026-12-25 — The backup as a service of the Compose

- **A service, and not a script of the server:** `imobflix-backup` is turned on by variables in the panel, because installing the script asks for root on the server. The script stays until the service passes its rehearsal.
- **No access to Docker.** It reads the database with a role that only reads, and the files through the API of the storage, with a key that only reads. It shares a network with those two and nothing else.
- **One stream, no disk:** the database first, then the files, straight into restic. When any part fails, no copy exists. Before, the open copy stayed on the disk for some minutes and the storage was paused.
- **A file sent during the copy may be left out of it, or be left over; one that the copied database mentions is there,** unless somebody erased it in between, and the log counts those.
- **A copy without a file is kept, and never called complete.** The list of files comes from the database (`deploy/backup/cited.sql`), read before the copy and at its end: missing is what is on both and was not copied. One lost file must not leave the database without copies. It sends an e-mail a day, with how many; the ids of who mentions each file are only in the log of the server.
- **The list follows every column that holds a file** (2026-12-28, for the tables created after it was written):
  1. The files of a development, and each size of the photo of the broker on the site, are in it.
  2. A column that only repeats the path of a file of another column is not: the photo that a CRECI check compares, and the signed authorization that an offer of the catalogue was confirmed with. The file may be replaced with good reason, and it is already in the list by the column that owns it.
  3. A new column that ends in `key`, `path` or `file_id` fails a test until it is in the list, or declared as one that owns no file.
- **A file that the storage answers with 503 is asked again at the end, a minute later,** and only then counts as not delivered. Measured on 2026-12-26: this is what RustFS answers for a file that it lists and whose content it lost, and also when it has too much to do. Any other failure undoes the copy: a wrong key is not a lost file.
- **A file whose reading is cut in the middle is asked again too,** because one damaged file must not undo the copies of every day. It counts as not delivered only when it is cut again at the end and, right after, the largest file that already came is delivered whole once more. If that one fails too, what fell is the network or the storage, and the copy is undone and tried again. The same when ten files stop answering for a minute each, so that a storage that stalls does not hold the copy for hours without an e-mail. Two limits: a storage that sends a few bytes a minute is not noticed, and one that says nothing before the answer begins undoes the copy at once.
- **When no file comes whole and the storage still answers its list,** the copy is kept with the database and every file as missing. A failure that passes, if it cut every one of them, leaves that day with the database and without files until the next 03:30, unless `BACKUP_NOW` asks for one with a new word.
- **While files are missing, only the last complete copy waits,** 14 days more than `BACKUP_KEEP_DAYS`, counted from its own date. The others expire as always, because they also have what people asked to erase. Approved by the Maestro and by security on 2026-12-25; the number is still to be confirmed with the lawyer.
- **It never stops the site:** it is in a profile of the Compose, so that a Deploy with it off downloads and builds nothing of it. No variable of it is required, and one that is missing goes to the log and to the e-mail.
- **`BACKUP_NOW` asks for a copy** before a change of version. The word goes in the copy itself, so that a restart does not repeat it.

## 2026-12-26 — Today before the late ones in Agenda

- **Agenda lists "Hoje" first, as Início does,** with a line at the top that says how many are late and takes there.
- **What counts as late did not change** here: see "Late is only of the days before".

## 2026-12-26 — Late is only of the days before

- **A follow-up is late from the next day on, with or without a time.** Luan. One of today whose time has passed stays in "Hoje" with "Passou da hora", in the agenda, on Início, in the records and on the board. The day turns at midnight in São Paulo for everyone.
- **A deal is not late on the day of its next action:** it loses the red border and "Atrasado" on that day, and its card says "Passou da hora" after the time.
- **The assistant follows it,** in `list_follow_ups` and in `is_late` of the deals. No field, value or route changed.

## 2026-12-26 — A new deal asks whether the customer buys or sells

- **"O cliente quer" starts with nothing chosen in "Novo negócio",** and the person has to choose. Luan. It is the same form from a customer, a property or a development, so it is so there too. Taken by the developer of the task.
- **Quick creation in a column still assumes "Comprar",** because it has only name and WhatsApp.

## 2026-12-26 — A removed customer can be restored

- **The owner and the admins restore, in Clientes removidos.** Whoever sees that list, and only on the screen: never the assistant nor another channel. It changes item 9 of "Phase 2, privacy (C8)", where nothing brought the record back.
- **The question asks whether the person asked to leave** ("Só faça isto se a pessoa não pediu para sair."). The data stays until somebody erases it, and nothing in the record says why it was removed. [to confirm with the lawyer]
- **No limit in days, for now.** Nothing is erased by date today. If removed customers are one day erased by term, the same term applies here.
- **It comes back as it was,** because removing only marks it: data, labels, source, who attends, consent, history and follow-ups. What the removal cancelled, a request about whose customer it is, stays cancelled.
- **Refused with the reason:** while a request to erase is open, also one that waits for the 5 years of a closed deal, and when another record has the CPF or CNPJ, with the same reach as on registering. The sentence does not say whose the other record is. The same WhatsApp only warns.
- **A request to erase the whole customer that ended without the document also refuses,** even when another one was cancelled later. The screen says that there was a request, which who restores already sees in the list of requests. After one that was cancelled, the customer can be restored. Decided by the Maestro. [to confirm with the lawyer]
- **The same two rules follow the customer who left with their broker.** In the individual account, the record is not restored while a request that the agency passed on has no answer, nor when a request about the whole customer ended there without the document. After the broker contests it, or the agency cancels it, it can be restored. The sentence says that there was a request, and not how it ended, because the page of the departure does not say it either. It has to be in place before `DEPARTURES_ENABLED` is turned on. Decided by the Maestro. [to confirm with the lawyer]
- **What a request for one item already erased stays erased.** Restoring brings back only what is still stored, and such a request does not refuse it after it ends.
- **In an agency it goes back to the same broker,** who is told with the notice "Cadastro alterado". A notice of its own takes a migration, and was left for later. When that broker left the agency, it is not restored.

## 2026-12-26 — A member changed in two places

- **"Gerenciar" sends the role and the finance access it showed,** and the API refuses with 409 when they are no longer the saved ones, as the forms with a version do. The two values are enough: a member has nothing else to edit, so no version was added.
- **Repeating a change already saved is still a success,** so who lost the answer and taps again sees no error.
- **A page loaded before this change** gets "Atualize a página para continuar." when it saves a new role, and saves after a reload.

## 2026-12-26 — Who invites with the sign-ups closed, and how wrong passwords are counted

Decided by the Maestro; the product owner may review it:

- **`OWN_ACCOUNT_INVITERS` empty changes nothing:** every individual account may invite somebody to create an account of their own. With ids, only those accounts may, while the sign-ups are closed. The log says at each start which of the two counts.
- **The numbers of the limits stay.** A browser where the current password was already used has its own count by e-mail, and so do the forms of who is signed in. All the other browsers share one count for each e-mail.
- **A new password starts over:** only the browser where it was set stays known.
- **Accepted for now:** a person in a browser that was never used with that e-mail may have to wait for the shared count, or set a new password by the link of the e-mail.
- **A recovery link is valid for 90 minutes and works once, and a new one leaves the others working.** Using one, or changing the password or the e-mail, ends them all. There is no ceiling besides the 3 e-mails an hour, so at most 6 work at the same time.
- **Known limit of the links:** an e-mail that takes more than 29 minutes to arrive may leave some minutes without a link that works.
- **In the Deploy of this change, the links already sent stop working:** they were valid for 30 minutes, and the page offers another one. The previous version refuses the new database, so going back needs the copy from before the Deploy, and the links sent since then do not work there.
- **Look at it again** when somebody writes to the support because of that wait, when signing in without a password exists, or when the numbers of the limits change.

## 2026-12-26 — A customer and the merged records are locked together

- **Every write that also changes the records merged into a customer holds them all at once, by id,** as `customers-privacy.md` says. It has to be in place before `DEPARTURES_ENABLED` is turned on, because the departure of a broker holds many customers in that order. Decided by the Maestro.

## 2026-12-27 — A small preview of the files already saved

- **The preview shows by itself,** also of an RG or a CNH, to who may open the file, and each one is in the audit apart from an opening. Decided by Luan, as told by the Maestro.
- **It has its own limit, 300 per person per hour,** so that looking at a list does not use up the 60 openings.
- **Memory limits for every PDF that is drawn,** also one just chosen: past them the icon stays. A plan with more than some 100 thousand strokes is one of these. They were measured in Chromium on a computer, and not on an iPhone.

## 2026-12-27 — A visit is a follow-up with a mark

**Assumed while writing `docs/product/visits.md`; Luan may revisit:**

- **Three columns in `customers.follow_ups`, and not a table of visits.** Why: access, hand-over, merge, erasure, departure, restore and the agenda already work for follow-ups, and a visit needs the same in all of them. A page or a version from before it still shows "Visita: {lugar}". The cost: a visit has one property and no list of its own.
- **The hour is required, cancelling keeps a trace, and only a visit that happened is of the kind "Visita" in the timeline.** "Aconteceu" waits for the day of the visit.
- **The switch stops only new visits.** Why: shown as plain follow-ups, the ones already scheduled would lose the property and the note in an edit or in "Remover" and "Desfazer".
- **No external calendar or route.** The brief does not ask for them. The reminder came later: "Reminders of the agenda", above.

## 2026-12-27 — A proposal with a state is the record "Proposta" with three more facts

**Assumed while writing `docs/product/proposals.md`; Luan may revisit:**

- **Who made it, the deadline and the state are in `details` of `customers.activities`, and not in a table of proposals.** Why: the hold of a departure, the package of who leaves, the erasure, the merge and the access already work for the record, and two sources for the same offer would drift apart. The cost: the state is read from a JSON column, and "one accepted at a time" is a unique index over it.
- **The lines "Proposta" from before are not converted.** Nobody knows whether they are open.
- **The state does not change what holds a deal.** Changing it would take a commission away from somebody, or give one, because of a click.
- **Accepting changes neither the stage nor the amount of the deal.** The screen offers the amount.

## 2026-12-27 — The partner's share of a commission

Decided by who wrote it, from the rules that already existed; the product owner may review it:

- **The whole commission stays income, and the share is an expense,** so the finance matches the statement of the bank and no total has a rule of its own. The example in figures is in `docs/product/partner-share.md`.
- **Only a broker with a CRECI.** Paying anybody else waits for the answer of the council.
- **The category starts on "Pessoas"** and can be changed. The system says nothing about taxes: whether the broker owes them on the whole amount or on their own part is a question for an accountant.
- **Look at it again** when the council answers, when somebody shares a sale among three, or when the share has to be passed on in installments.

## 2026-12-27 — Who looks for a property like this one

**Assumed while writing `docs/product/property-match.md`; Luan may revisit:**

- **A match is every filled field satisfied, with no note and no almost.** Why: the reason is then the field itself, and nobody has to explain a number to a customer. The cost: one field too strict hides a property that would do.
- **What the property does not say does not fit, and only an available one is shown.** The other way would bring properties whose price nobody knows, or that cannot be offered.
- **Comprar or alugar alone matches nothing.** It would bring the whole account.
- **One table with one row for each customer, apart from the interests that came with a lead.** Those are what was said on one day, and stay as they were.
- **It goes with a broker who leaves only when nobody else wrote in it,** as a referral does.

## 2026-12-27 — The check of a broker's CRECI, written switched off

Decided by the Maestro, over `creci-review.md`; the product owner may review it. Nothing here turns it on for real brokers: "What holds turning it on" of that file says what does.

- **One person of the team decides alone, and the team has at least two,** because nobody checks their own CRECI. Entering the area asks for password and code, and lasts 4 hours in that session.
- **The professional name is one of the six checked data.** It is the name in the ads.
- **The row of the team keeps which enrolment of the two steps the person had.** Another one closes the area until our script runs again. The cost: somebody of the team who changes phones waits for us.
- **The area is a router apart, and answers 404 to everybody else,** also to a write from another site and with the database down.
- **The team receives both photos as bytes and without their metadata,** never by a link.
- **The catalogue between brokers is out of this build.**

## 2026-12-27 — The morning e-mail starts off for each person

**Assumed while writing `docs/product/morning-email.md`; Luan may revisit:**

- **Two switches: `MORNING_EMAIL_ENABLED` for everybody, and the choice of each person, which starts off.** Why: nobody is surprised by an e-mail about their day. The cost: fewer people find it.
- **Once a day is worth more than always.** The day is claimed before it is read, and looked at once. An e-mail lost in between is tried again with the same id until noon, and then given up.
- **The port that brings the day carries only hours,** so no name can reach the text, the subject or the log.
- **Turning it off asks to sign in.** A link that does it alone would work for whoever got the e-mail forwarded.

## 2026-12-27 — The calendar of the Agenda

**Asked by the product owner:** an agenda that works like Google Calendar. **Assumed while writing it (`docs/product/screens/phase-2-agenda.md`, "Calendar"); Luan may revisit:**

- **The calendar is the first thing in Agenda, and the lists stay beside it.** The links that promise a list open the list.
- **An event has no duration.** Follow-ups and visits have no end in the database, and drawing one hour would say something that nobody typed. The cost: two visits that overlap in real life only show it when their hours are close.
- **Completed ones show in the calendar, crossed out,** so that a past week is not empty. The outcome of a visit stays in the timeline.
- **The colour says only the state,** as in the design system. The kind is told by icon and text.
- **Changing the date by dragging, repetition and other calendars are left for later.**
- **No index.** A period reads every follow-up of the account by the index of the customers, completed ones included. Look at it again when an account has tens of thousands.

## 2026-12-27 — What is finished comes on by itself

Decided by the product owner: he does not want a finished screen to arrive hidden and wait for a variable in the panel.

- **The default in `deploy/compose.prod.yml` is `true` for what is finished** and passed the tests. The variable stays only to turn one off in a hurry, with `false`.
- **Still off, because this version does not let them work or they need an answer first:** agencies and the departure of a broker, the public sites, the check of the CRECI, new terms, what erases by a term, and what needs a key of another company.
- **A new switch is born with this default** when its function is finished in the same pull request.

## 2026-12-28 — The public site opens for accounts chosen by hand

Decided by the product owner, for his own account only and with invented data, before the lawyer answers. It takes the place of "the public sites" in the section above.

- **Real customers still wait for the lawyer.** Until then no other account enters the list.
- **The switch comes on by itself, and the list is of the version:** by id, in `deploy/compose.prod.yml`. An empty list lets nobody in, and a wrong id fails in the CI, not in production.
- **Emptying the list in the panel stops nothing,** because the one of the version comes back. The emergency stop is `BROKER_SITES_ENABLED=false`.
- **Search engines stay out,** and `*` still needs the check of the CRECI.

**Assumed while preparing it; Luan may revisit:** the measure of the 40 visitors passes with the API under 80% of its memory limit, the room that `docs/ops/deploy.md` already asks for, and the panel in up to 150 ms in p95, or twice its time alone when that is more. The machine of the measure is not the server.

## 2026-12-27 — The file with the customers and deals of an account

**Assumed while writing `docs/product/account-export.md`, which comes on by itself; Luan may revisit:**

- **Customers and deals first.** Properties and finance enter by the same port. Until then no text says "conta inteira".
- **The file never has a link.** It comes in the answer to who gave the password again, so there is nothing to leak or to forward. The cost: it cannot be opened from the e-mail.
- **CPF, CNPJ and RG go masked, and files and photos stay out.** One stolen file is then worth less. The cost: who leaves takes less.
- **A customer with an open request to erase stays out,** and one who asks after the file was made ends it.
- **CSV inside a zip, made in memory up to 32 MB.** No new dependency, and no half file on the disk. Look at it again when an account passes that.

## 2026-12-28 — The logo of the account on the photos

**Asked by the product owner:** the photos carry the logo of the broker or of the agency, and a new logo changes the old photos too. **Assumed while writing `docs/product/photo-logo.md`; Luan may revisit:**

- **The logo is drawn into the versions, not put over them by the page.** It is then also on the site, in the catalogue and in a photo that somebody saves. The cost: every change makes all the photos again, one at a time.
- **Nothing is marked in the photos when the logo changes.** Each photo keeps the version of the logo it shows, and one that is behind the account is due. So no change is lost, whatever happens in between, and nothing is written in thousands of rows at once.
- **The address of a photo on the site does not change with the logo.** A visitor who already saw it may see the old logo for up to 1 hour, the same limit accepted for a photo that was removed. A new key for each photo would break the ones that the own templates keep, and a parameter in the address would change the contract of the site for one hour of difference.
- **A photo with the logo of an agency leaves it as its original,** and is prepared in the account of the broker. Until then it shows "Preparando…" there.
- **A photo given up stops counting as waiting, and the page says how many stayed as they were.** Otherwise one would be missing for ever. The log has the id of each.
- **The old versions stay for 1 to 2 hours after the new ones,** for the pages that are open. The disk holds both meanwhile, so below 25% free the old photos wait: at 20% nobody could send a file.
