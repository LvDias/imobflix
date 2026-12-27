# Accounts and team

**Status: approved to build.** Luan gave the direct OK on 2026-12-23 to publish and merge this request and to change the recorded rules. `security-qa` approved the text of every task; the code of each one has its own review. The open questions at the end follow our recommendation until he answers, and the **[confirmar]** points wait for the legal review. Track: Full (auth, isolation, migrations, personal data).

Agencies stay off (`AGENCY_CREATION_ENABLED`) until T6 is delivered, the legal review is read and Luan gives the GO. The deploy is his.

**`SIGN_UP_OPEN`** closes the sign-up with `false` and opens it with `true` [Maestro, Luan may revisit]. In production it is mandatory: without it, empty or with the name misspelled, the Deploy stops, and with another value the API does not start, so that a typing mistake never leaves it open. In development, without it, the sign-up is open. Closed, nobody starts a new sign-up, and the server refuses it, not only the screen. The refusal is the same for an e-mail free or already used. What goes on: a sign-up already started, one started from an invitation, also from one only to create an account of their own (`auth-base.md`), accepting an invitation to a team, signing in, recovering the password and creating another account from inside one (criterion 78).

Goal: a person opens an account as an individual broker or as an agency; the agency invites brokers; each broker works only on their own customers and deals; and when a broker leaves, each customer goes to whoever brought them, by a rule the broker accepted before joining.

Sources: Luan's request of 2026-12-22 and his answers of that day and of 2026-12-23, relayed; brief sections 4, 5, 6 and 13; `decisions.md` (2026-12-23, "Agencies, team and new look"); `phase-1.md`, `phase-2.md`, `phase-3.md`.

Marks used in the criteria: **[L]** Luan said it. **[R]** our recommendation, not seen or not confirmed by him. **[Qn]** follows the recommendation of question n at the end: assumed by Maestro, Luan may revisit. **[M]** decided by the Maestro, reversible: assumed by Maestro, Luan may revisit.

## What Luan said

1. Besides the individual broker, a person can create the account as an agency.
2. An agency has a team, for now only of brokers. They enter by invitation from the owner or from someone with permission.
3. Both kinds of account have the same features: customers with editable stages, referrals and properties.
4. **Ownership follows the origin of the customer**, marked at registration.
   - *Of the broker:* someone they brought, by their own contact or a referral to them. Leaves with the broker, with the history, to the individual account.
   - *Of the agency:* someone it delivered, by ad, site, duty shift or distributed lead. Stays.
5. Changing the origin needs both sides to accept.
6. A deal in progress when the broker leaves stays in the agency until it closes or until a deadline, with the broker's commission recorded. If it does not close, a customer who was the broker's goes back to the broker. The deadline is configurable. **90 days is provisional: he has not confirmed the number.**
7. Properties stay with the agency when the sales authorization is the agency's. What the broker captured as a captor follows the captor rule.
8. The agency never sees what is in the individual account, only what the broker brings in.
9. The invitation shows this rule, and the broker accepts it before joining.

Luan's answers of 2026-12-23, relayed:

10. CPF, RG, address and files of the customer **go with the broker**: whoever already had this information and loses it delays the procedure, which can harm the customer.
11. The agency erases its copy in 30 days, keeping only what a closed deal requires.
12. A person **may take part in more than one account already with agencies turned off** (criterion 8, from T4 on).
13. The colleague who starts attending a customer **sees the whole record, with CPF and files** (criteria 21 and 23).
14. **What holds a deal at the departure** is a proposal recorded or the stage Documentação (criterion 42).
15. The terms of 5 days to contest and 10 to attach: he does not know, and lets them stand for now. **Provisional,** to confirm with the legal review and with him (question 11).
16. The customers of a broker without an individual account **wait 90 days**, with notices by e-mail (criterion 52).
17. Only what **the broker recorded** goes; birth date, marital status and profession follow the same rule as the CPF (criterion 76).
18. The contract always stays in the agency.
19. When the agency changed one of these data in the 30 days before the departure, **the broker's value goes**, with a warning (criterion 76).

He left two points for this spec and `security-qa`: what the broker may take under the LGPD, and what to do when both sides already have the same customer.

This replaces "Target user is the individual broker, not agencies" (`decisions.md`, Phase 1 GO).

## What is only our recommendation

- The broker sees only their own customers and deals; owner and admin see all. He received this recommendation and did not comment on it.
- The agency needs a CNPJ; one person owns at most one individual account.
- What the broker undoes, marks Perdido or removes in the 30 days before leaving still holds the deal (criterion 42). He confirmed what holds a deal, not this.
- A closed deal stays in the agency as its record; the customer still leaves with the broker.
- When both sides have the same customer, each keeps its own record and never learns about the other.
- Everything marked [R] below.

## Words used below

| Word | Meaning |
|---|---|
| Individual account, agency | `Workspace` of kind `individual` or `agency` |
| Ownership | who keeps the customer: the agency or one broker of it, by the **membership** and not the login. Exists only in an agency. In code `ownership`, on screen "Quem trouxe", because "Origem" is already the marketing `source` of Phase 2 (Anúncio, Site...) |
| Broker's customer, agency's customer | a contact with that ownership |
| Full access, access through the deal | the two levels of what a broker sees of a customer: criterion 21 |
| Agency side | the owner or any admin, except the broker concerned |
| Departure | the end of a membership in an agency, by the broker or by the agency |
| Hold fact | the record that a broker proposed or reached Documentação in a deal (criterion 42) |
| Data fact | the record that a broker filled in a protected block of a customer, or sent a file (criterion 76) |
| Held deal | a deal in progress at the departure (criterion 42), which stays until it closes, the agency releases it or the deadline passes |
| Departure page | what the person sees about a departure. Belongs to the login, not to any account: works without an individual account |
| Transferred original | the agency's record of a customer who left, hidden from every screen |

## User stories

1. As a person, I choose between an individual account and an agency when I create the account.
2. As a broker who already has an account, I accept an agency's invitation without losing or showing mine.
3. As someone with several accounts, I always know which one I am in, and I switch.
4. As an agency owner, I invite brokers and choose who else can invite.
5. As an invited broker, I read what happens to my customers if I leave, and accept it before joining.
6. As a broker in an agency, I say whether I brought the customer or received them from the agency.
7. As a broker or an agency, I ask to correct who brought a customer, and the other side answers.
8. As a broker in an agency, I see my customers and deals, and nobody else's.
9. As an owner or admin, I see all the customers and deals of the agency.
10. As a broker who leaves, I find my customers in my individual account, and I know which deals stayed, why and until when.
11. As an agency, I keep my customers, the closed deals and the held deals after a departure.

## Scope

- **`auth`:** kind of account, several memberships per person, active account of the session, rule text and its acceptance, departure.
- **`customers`:** ownership, person in charge of a contact, change requests, visibility, transfer at the departure, held deals.
- **`shared_kernel`:** permission `customer:read_all`.
- **Frontend:** `/criar-conta` (choice of kind), account switcher in the app shell, with "Criar imobiliária" and "Criar conta individual" (criterion 78), `/convite` (rule), `/configuracoes/membros` (departure), customer form and record ("Quem trouxe", requests), board and agenda (visibility), the departure page.

## What changes in approved criteria

| Where | Today | Becomes |
|---|---|---|
| Phase 1, criterion 59 | Sign-in, password, 2FA, profile and contact changes are audited in the workspace of the person's membership | From T3.1 on, in a record of the person, seen only by them (criterion 14). The sign-ins of an assistant leave the audit of the broker they work for |
| Phase 1, criterion 45 | "Each person belongs to one workspace; someone who already has one is told so only when accepting." | A person may belong to several workspaces, once in each. The first half stays: the inviter never learns whether the e-mail has an account, **nor whether the person has other workspaces** (criterion 8). |
| Phase 1, criterion 41 | Repeating the creation returns the workspace the person owns | Returns the one of the same kind and document; a second individual account is 409; an agency is another workspace (criterion 4) |
| Phase 1, criteria 27, 29, 39 | The workspace comes from the only membership | It comes from the active account of the session (criteria 9 to 13) |
| Phase 1, out of scope | "one person in several workspaces" | In scope |
| Phase 2, criterion 75 | Everyone with `customer:read` sees all the deals | True in an individual account. In an agency, only with `customer:read_all` (criteria 21 to 28) |
| Phase 2, criterion 4 | A CPF or CNPJ belongs to one contact per workspace | In an agency, one contact per broker who brought them and, among the agency's, per person in charge (criterion 29) |
| Phase 2, criteria 5, 11, 63 | Matches, merge and site form look at the whole workspace | They respect ownership and visibility (criteria 27, 30, 31) |
| Phase 2, criterion 50 | Any active member can be in charge of a follow-up | In an agency, only who can see that customer (criterion 69) |
| Phase 2, criteria 70 and 71 | Export and anonymize act on one contact | Same, with limits, notices to the broker and requests that reach the other side (criteria 71 to 73) |
| Phase 2, criterion 35 | A member who leaves stays only in the history | Also triggers the departure of an agency (criteria 37 to 52) |

### The index `members_user_key`

`auth.members` has `UNIQUE (user_id) WHERE deleted_at IS NULL`, which is what enforces one workspace per person. It becomes `UNIQUE (user_id, workspace_id) WHERE deleted_at IS NULL`: the person comes first, because every request looks up the memberships of a person.

**The index cannot go first.** With it, the only membership of a person says which workspace a request is about. Without it, that has to come from the active account. Every use, all in `backend/crates/auth/src`:

| Use | What it must do instead |
|---|---|
| `infra/http/protection.rs` | read session, active account and membership in one query |
| `application/session_audit.rs`, `usecases/password/mod.rs`, `usecases/two_factor/mod.rs` | T1: the only membership, as today; before T4: the record of the person (criterion 14) |
| `usecases/mod.rs` (`require_manager`) | use the membership of the active account; otherwise managers get 403 now and then |
| `usecases/workspace/register.rs` | look for an owned account of the same kind (criterion 4) |
| `usecases/invitation/accept.rs` | check membership in the inviting workspace only |
| `usecases/session/get_current_user.rs` | return the active account and the list of accounts |
| `infra/database/postgres_profile_repository.rs`, the join with the owner membership | use only the individual account, so that an agency's CNPJ is never shown as the person's own document |

## Acceptance criteria

### Kinds of account

1. `/criar-conta` asks "Corretor individual" or "Imobiliária", with nothing preselected. [L; no preselection R]
2. An agency requires a CNPJ; an individual account accepts CPF or CNPJ, as today. The rules and test cases of Phase 1, criterion 40, apply. [Q3]
3. The kind does not change after creation. [Q4]
4. A person owns at most one individual account, **guaranteed by the database**, also under two simultaneous creations, one with CPF and one with CNPJ. `auth.members` gets the kind of its workspace, with the constant default `individual`; a foreign key on `(workspace_id, kind)`, which needs `UNIQUE (id, kind)` in `auth.workspaces`; and `UNIQUE (user_id) WHERE role = 'owner' AND kind = 'individual' AND deleted_at IS NULL`, created before `members_user_key` goes. Repeating a creation with the same kind and document returns the existing workspace. Asking for a second individual account with another document is 409, creates nothing and does not say whether that document is in use. Whoever is already a member of an account gets the same answer, whether the CPF or CNPJ is free or already used, within the limit of criterion 78 (assumed by Maestro, Luan may revisit). The holder's document stays unique across all workspaces, with the same message as today. Tests: each violated index gives its own answer; the losing creation leaves no workspace without an owner. [R]
5. Both kinds have the same modules and funnel. No feature is hidden because of the kind, except the team rules of this spec. [L]
6. In an agency, owner and admin invite, only as Corretor or Administrador; a broker cannot invite (403). Individual accounts keep inviting as today; there, an invitation says that everyone with access to customers sees all of them and that no departure rule exists. [L: only brokers for now, and who invites; Administrador is how "someone with permission" exists, R]
7. Merged into 6.

### Several accounts for one person

8. A person may belong to any number of agencies and to their own individual account, once in each, also under two simultaneous acceptances. Neither the agency's screens nor its API ever tell that a member has another account: not in members, invitations, audit, errors, e-mails or the departure. [L: the agency never sees the individual account; several accounts, also with agencies turned off; the rest R]
9. The active account is kept on the server, only in `auth.sessions`. It never goes into the refresh token or the access token, and token rotation does not change. Every request checks that the person is still a member of it. [R]
10. With one membership and nothing recorded, that account becomes the active one and is **recorded in the session on that first use**, so today's sessions keep working. With several and nothing recorded, as after a new sign-in, business routes return 403 with code `workspace_choice_required`, and the screen asks. [R]
11. The recorded account is not cleared when its membership ends: the next request returns that same 403, even when only one other account is left. The system never moves a person to another account by itself. Accepting an invitation or creating an account keeps the current one active and offers "Abrir a conta" or "Ficar na conta atual", under the names of both; it becomes active alone only when the person had none. [R; the words of the buttons assumed by Maestro, Luan may revisit]
12. Switching is an explicit action and holds for every tab of that session; other devices keep theirs. It runs under the same exclusive lock as sign-in and sign-out and warns the other tabs, which do what is described in "Stopped page". Every business request carries the account the page was opened with, in the header `X-Workspace-Id`, used **only to compare**; it never chooses the account. The value is set once, when the request is created, and a repetition after a 401 sends the same one. [R]

| Header | Answer |
|---|---|
| Equal to the active account | goes on |
| Different, empty or invalid | 409 `workspace_changed`: nothing is read or written |
| Missing, in a write from the browser with an active account | 422 `page_outdated`: nothing is written. The page shows "Atualize a página para continuar." and keeps what was typed, so that it can be copied |
| Missing, in a read | goes on |

   With no account chosen, the 403 of criterion 10 comes first.

   Neither refusal is repeated by itself, nor with the new account. Backend and screens go out in the same delivery (T1 and T1.1), before T4 and before any change to `members_user_key`.

   **Stopped page.** When a tab gets the warning, or missed it and gets the 409, it reads `/api/me` first. If the person is no longer a member of the account on the page, or the read fails, it drops everything. If they still are, the page stops behind a fixed banner with a button to reload: it reads and sends nothing more, and serves only to copy what was typed (accepted by `security-qa`; assumed by Maestro, Luan may revisit).

   - It cancels requests, retries and automatic refresh, clears the query cache, hides revealed CPF and RG, closes previews and revokes their addresses.
   - Fields become read-only, so that the text can still be selected. What was typed is neither stored in the browser nor sent later.
   - When the person comes back to the tab, it checks `/api/me` again and drops everything on the same two conditions.
   - It always drops everything when the person signs out, when another person signs in, or when the answer is 403 because the account was lost.
   - The banner names the account of the page and says to check there before typing again, because a request already sent may have been saved.

   Tests: header equal, different, missing in a write and missing in a read; a switch between the check and the write; a switch between a 401 and its repetition; a half-filled form in a tab opened before the deploy; the 409 with the person still a member, no longer a member, and with `/api/me` failing; a stopped page whose person leaves the account and comes back to the tab.
13. The app shell always shows the name and kind of the active account, and offers the switcher only to who has more than one, except as in criterion 78. [R]
14. Permissions, finance access, limits per workspace and business audit come from the active account. The broker profile, password, 2FA, contact data and sessions belong to the person. **Events of the person never enter the audit of an agency**, because even their absence would show who has an individual account: sign-in, second step, sign-out, sessions, password change and recovery, 2FA, e-mail and phone, profile, bank and Pix. In two steps: [R]

   - **T1 changes no destination.** Each person still has one membership and no agency exists, so events stay where they are recorded today, including the sign-ins of an assistant.
   - **Before T4,** they go to a record of the person: who, event, session, channel and date, without values. Only that person reads it, in Configurações → Segurança. It also covers events with no active account. The cleanup of sessions does not touch it. **[confirmar]** how long to keep it (Marco Civil, art. 15).

   Tests: in T1, the audit of an assistant's sign-in is the same as before. After the second step, every event runs for an admin with an individual account and one without: nothing in the agency, the same rows in each person's record, each person lists only their own, and turning 2FA off is still there after the cleanup.

### Invitation and rule

15. Before the accept button, `/convite` shows: who keeps each customer; that owner and admins see what the broker registers in the agency; that they never see the individual account; which deals are held, including the 30 days of criterion 42, and the deadline in days; which customer data goes along and which does not (criterion 39); that the customers of whoever has no individual account wait 90 days, and what happens after (criterion 52), in the text from version 2 on, which must be out before agencies are turned on; that customers who arrive in the individual account are seen by everyone with access to customers there, and their CPF, RG and files by its owner, admins and brokers; and that a change of origin needs both sides. [L; visibility, data and team notices R]
16. Joining an agency requires ticking an unticked checkbox. Without it, or with a text version or deadline that is no longer the current one, the answer is 422 and nobody joins. [L; versions R]
17. Each acceptance is stored with the membership, the name of the agency at that moment, the text version, the deadline shown and the time, and is never changed: a new one is added. The broker can read what they accepted, at any time, including after leaving. [R]
18. The deadline is a number of whole days per agency, changed only by the owner, from 1 to 180, starting at **90 (provisional)**. A departure uses the number **that broker accepted**. A new number applies to whoever joins from then on, also through an invitation already sent, and to a current member only after they accept it. If it changed after the person opened the invitation, criterion 16 refuses and the page shows the new one. [L: configurable, 90 provisional; the rest R, Q2] The API gets `UPDATE` on that column only.
19. An admin joins under the same rule. The owner accepts nothing and has no departure: transferring an agency is out of scope. [R]

### Who brought the customer

20. In an agency, whoever registers a customer says who brought them, on the form and in quick creation. For a broker there are two choices, "Eu trouxe" and "A imobiliária entregou", with nothing preselected; without a choice, 422 on `ownership`. An owner or admin may choose the agency or themselves, never another broker. Customers from a site form are always the agency's. [L: marked at registration; the rest R] Owner and admin have a review list of recent "Eu trouxe" registrations, marked when the agency already had an **older** customer of its own with the same CPF or WhatsApp. The mark is calculated again whenever either of them changes, and those not reviewed are shown to owner and admin before they confirm a departure, without blocking it. The broker never sees that mark. A test registers with another number and adds the CPF later. [R]

   In an individual account the field does not exist, on screen or in the API.

### What each one sees in an agency

21. Without `customer:read_all`, a broker sees a customer at one of two levels. [L: the person in charge sees the whole record, with CPF and files; the rest R]

| Level | Who | What |
|---|---|---|
| Full | who brought them, or the person in charge of the customer | the whole record, within criterion 22 and the role's permissions |
| Through the deal | who is only in charge of a deal the customer takes part in | name, WhatsApp, role, and what belongs to that deal |

   Through the deal, the customer appears only inside that deal and by name on the board. They are absent from the customer list, searches (by name, WhatsApp, e-mail or document), matches, birthdays and filters by data of the record, which would confirm a guessed CPF or give the birth date. The API returns no CPF, RG, birth date, address, marital status, profession, e-mail, notes, files that are not of that deal or history of the contact, and refuses to reveal, edit, export or remove the customer. The detail of a deal, which today returns the address of its participants, follows this too. What is missing to close appears only as "Falta dado do cliente. Fale com quem o atende.", and the closing works once it is complete.
22. A broker without `customer:read_all` sees a deal only when among its people in charge. The record of a customer shows only those deals, and its timeline, files and follow-ups leave out what belongs to the others. Adding a customer to a deal requires full access to them. [R]
23. An agency's customer has at most one person in charge, set by owner or admin. Whoever registers a customer starts as that person. Handing the customer to another broker does not change who brought them. Giving someone a deal does not make them the person in charge of the customer; the screen offers both. [R]
24. What the broker cannot see behaves as nonexistent: 404 by id; absent from lists, board, search, matches, agenda, birthdays, Início and stopped deals; refused with 422 inside a body. **Counts too:** cards per column, totals of lists and the use of labels count only what the person sees. [R] A neighbouring card that is hidden gets the same answer as one that does not exist.
25. A broker adding a colleague to a deal gives them access **through the deal** (criterion 21), and nothing else. Leaving the deal ends it on the next request. The last person in charge cannot remove themselves from a deal of their own customer. [R]
26. Stages, labels and site forms are of the whole agency. Renaming or removing a label requires `customer:read_all`, because it changes cards the broker cannot see. The order of the board stays shared; a card goes right after the visible one above it, as in Phase 2, criterion 28. [R]
27. Nothing reveals a hidden customer: the 422 of a repeated CPF, possible matches, "Pode ser repetido", the 409 of removals, a 500, or work done only when the record exists. A test compares registering a CPF that a colleague has with one that nobody has: same status and body, ignoring ids and times. [R]

    **Who writes the CPF or CNPJ of a customer that a broker brought [M]:** only that broker, the owner and admins, to fill it in or to change it, also to empty it or to change between person and company, checked after locking the customer, in the transaction that writes. The person in charge who did not bring the customer gets 409, before the number is compared with any other record, with the same answer for any number. It holds in every way of writing it, also when closing a deal. Saving the record with the number it already has is not a change. The screen shows the field without editing and says: "Só quem trouxe o cliente, o titular ou um administrador preenche o CPF ou CNPJ." RG, address and the other data do not change with this rule, and neither do the customers of the agency, where a repeated number is only looked for among those of the same person in charge (criterion 29). Required before agencies are turned on. Tests: the person in charge fills in and changes it, with a number a colleague has, one the agency has and one nobody has: same status and body; the same in the closing; the broker who brought them, the owner and an admin; an agency's customer; the 409 writes no audit with the number that was tried.
28. A test covers each role against the new permission, in both kinds of account:

| Permission | owner | admin | broker | assistant | finance |
|---|---|---|---|---|---|
| `customer:read_all`, individual account | yes | yes | yes | yes | no |
| `customer:read_all`, agency | yes | yes | no | not offered | not offered |

   The other permissions do not change. Existing individual accounts behave exactly as before, including those that already have members with the role Corretor. [R]

### The same customer on both sides

Initial proposal, for `security-qa` to review. "Each one keeps their own record, without seeing the other's."

29. In an agency, the same CPF or CNPJ may exist once for each broker who brought the customer and, among the agency's customers, once for each person in charge. Otherwise a broker who types a customer "A imobiliária entregou" would learn from the 422 that a colleague already has them. In an individual account it stays unique, as today. Three separate partial unique indexes, all without removed and transferred records: [Q6]

| Records | Unique by |
|---|---|
| without ownership (individual accounts, and every row that exists today) | workspace, document |
| brought by a broker | workspace, membership of that broker, document |
| of the agency, **with** a person in charge | workspace, person in charge, document |

   - An agency's customer without a person in charge is in no index, so a departure never collides. Two of them may repeat; criterion 30 shows it.
   - Handing a customer to a broker who already is in charge of the same document: 409 to owner or admin, with the way to merge.
   - Accepting a change of who brought: checked when asked and again when accepted, under lock. If the broker concerned already has that document on the destination side, 409. That broker has full access to both records, so nothing is revealed.
   - A violation of any of the three is the same 422 on `document`. A test proves it for each index and under simultaneous requests: an unmapped name would answer 500.
30. Owner and admin, who see both records, get a "Cadastro repetido" notice with who brought each one. A broker gets no notice, not even that the other exists. Merging is allowed only between records of the same owner, checked under the same lock as a change request; otherwise 409 asks to change the origin first. [R]
31. A site lead joins only a customer of the agency with that WhatsApp. If only a broker has them, the agency gets its own new record, and the broker's does not change. [R]
32. Between an agency and an individual account there is no search, match or notice in either direction, not even for the person who belongs to both. [L]

### Changing who brought

33. The broker who owns, or wants to own, the customer and the agency side can each ask for the change, with an optional reason. Nothing changes until the other side accepts. [L]
34. Nobody answers their own request, also when an admin is the broker concerned: another admin or the owner answers. There is one open request per customer, and two simultaneous answers have one winner (409 for the other). [R]
35. A request can be accepted, refused or cancelled by who asked. It has no automatic answer: silence is not acceptance. Request and answer enter the customer's history and the audit. [L: both accept; the rest R]
36. The agency side cannot get around the rule. For a broker's customer:

   - **Refused (409)** to anyone but that broker: removing the customer or one of their deals, and merging with another owner's.
   - **Refused (409) to everyone but that broker, colleagues included:** emptying a protected block, or removing a file, that has a data fact of theirs (criterion 76). Otherwise the agency could strip the customer just before the departure. When the person concerned asks, or the file is of someone else, owner or admin uses the procedure of the anonymization below for that item alone, with the same terms **[confirmar]**.
   - **Refused (409) to the agency side:** a merge that would discard a block with a fact of that broker, or replace it with one without. Only the broker can do that merge.
   - **Refused (409) to both sides:** any change of participants, roles or order that makes the main customer of a deal someone of another owner, because the deal follows that customer. The origin has to change first.
   - **Allowed, in the history with who did it, and told to the broker** on screen and in at most one e-mail per day without customer names: editing, moving, marking Perdido, changing the person in charge of the customer, taking the broker out of the deal. A replaced WhatsApp or e-mail stays in the history, visible to that broker, until an anonymization erases it.
   - **Anonymizing** at the request of the person concerned stays with owner and admin, but not at once: it asks for the reason and the current password, and the broker has 5 days to contest. The broker is told at once, on screen and in an e-mail of its own, without the customer's name and outside the limit of one per day, because the 5 days are already running; the same for a request about a single item. At most one such e-mail per customer per day: another request for the same customer on that day is told on screen and in the daily e-mail. Without a contest it is applied. A contest does not block the broker. The agency has 10 days to attach the written request of the person concerned or cancel. With the request attached, it is applied. Without it, the request falls, stays in the history, and a new one for the same customer is only accepted with the document already attached. The agency sees the term and gets a notice before it ends. **[confirmar]** the procedure, the document and the terms. [R, Q11]
   - **A deal closed after the request** (whole or of one item) holds the erasure for the 5 years only with the confirmation of an owner or admin who is not the broker of the request. "After" is the moment the server recorded the closing, never the date typed. A deal closed before the request holds as today. [assumed by Maestro, Luan may revisit] **[confirmar]**
     - **A closing recorded while there was an open request for this customer, and that nobody confirmed, does not count as earlier in a new request.** If the deal is still closed, the new request asks the question about it; if it was reopened, it does not count.
     - Closed by an owner or admin who is not that broker: it is born confirmed.
     - Closed by anyone else: whoever made the request, the owner and the admins are told at once and reminded every 5 days, and the request **waits for the answer**. "Sim": the 5 years count. "Não": the request follows its term, and is applied if the term is over. Nothing is erased for lack of an answer. This is only about the closing. A broker who does not contest in the days they have does not stop the erasure. The longest wait is for the legal review **[confirmar]**.
     - The "Não" holds for the whole request, also if the deal is reopened and closed again, by whoever it is. Until the erasure is applied, an owner or admin who may answer can change it to "Sim". There is one question per request, with every deal that holds it, and a "Sim" is only about the deals that were shown.
     - Reopening a deal ends its hold, confirmed or still without an answer. Closed again, it follows these rules again, unless there was a "Não".
     - Somebody must be able to answer. Removing or demoting the last person who can answer an open question is refused (409). If there is nobody anyway, the owner and whoever asked read: "Ninguém pode responder a este pedido. Convide outro administrador." Who may answer is checked at the moment of the answer, under the lock.
     - The reminder goes to everyone who can answer and to whoever asked, without the customer's name, at most one per person, account and day, and stops with the answer. The screen says for how many days it waits, and "Atrasado" from the 15th on, which erases nothing **[confirmar]**. The broker only reads that the request waits for a decision of the account.
     - While it waits, merging stays refused and removing stays accepted, as in the wait of the 5 years.
     - The screen of the closing says it before confirming, to an owner or admin who is not the broker of the request: "Há um pedido para apagar os dados de quem participa deste negócio ou é proprietário do imóvel. Fechar este negócio guarda os dados por 5 anos." † It names the owner of the property where the account has Imóveis or the deal has a property, also one that cannot be opened any more, because the request may be only of that owner. That broker and the colleagues do not read it. After a "Não", closing does not confirm anything.
     - Answering is an action of its own on the request. It shows the deals, who closed each one and when, and carries the version of what was shown: 409 if there is another. "Não" asks for the current password, because it leads to the erasure. Its screen says when another deal holds the data anyway, and until what day: one already confirmed, or one closed before the request. With several, the one that holds the longest. The answer comes from the same calculation that applies the erasure: a deal closed before the request holds also if it was reopened, or if the customer left it, from its last closing; one confirmed for this request stops holding it when reopened. It never erases before the days to contest end, and a contested request without the document still falls. The closing, each answer and each end of a hold enter the audit, without the customer's data.
   - **Whoever made the request is told every time the erasure starts to wait,** on screen, with the deal that holds it and until when, and in the daily e-mail without names. If they left the account, owner and admins are told.

   Tests: a deal closed after the request by the broker, by a colleague, by an admin and by the broker who is also admin (who cannot confirm); "Sim", "Não" and no answer past the term, with a reminder on day 5 and day 10; "Não", reopened and closed again; confirmed and reopened; a typed date before the request; two deals closed, one confirmed (the screen of "Não" says that it holds, and until when); a deal closed before the request and another after it (the same), with the earlier one reopened, or the customer taken out of it (the same, from its last closing), and with it closed more than 5 years ago (nothing is said); a closing without an answer in a request that fell or was cancelled, and then a new request, with the deal still closed (it asks) and reopened (it does not count), and the same closing confirmed (it holds as earlier); 30 days without an answer, nothing erased; "Sim" with a second deal closed at the same moment (409); "Não" inside the 5 days, which erases nothing before they end; a person who lost the role while the page was open; the last one who can answer is not removed; an admin closing the deal reads the warning, and a colleague does not; each action by owner, admin, the broker and a colleague; adding a first buyer of another owner to a deal that had only a seller; a request for erasure, whole or of one item, on a day whose e-mail was already sent (its own e-mail goes at once, without a name, and only once if the sending is repeated); a second request for the same customer on that day (no second e-mail of its own); an anonymization on day 5 and day 6, with and without a contest; after a contest, day 10 and day 11, with and without the written request, with the broker still working on the customer; a repeated request for the same customer, without the document (refused) and with it.

### Departure

37. A broker can leave by themselves, and owner or admin can remove them. It cannot be undone, so it asks for the current password and, with 2FA on, a code. Before confirming, both see how many customers and deals leave, stay and are held; the broker sees which ones they can open, the reason of each hold, and that everyone with access to customers in their individual account will see who arrives. **The broker counts only the deals they can open,** and their screen always writes "negócios que você vê", also with zero. Exception: a deal held by a fact they recorded, or that criterion 43 lets them contest, is counted and listed even if they no longer open it, without the property. So the number of held deals is whole, and the screen writes it without "que você vê": every hold comes from a fact the broker recorded (42). The number can be smaller than the one the owner reads, because a colleague's deal with a customer who goes, goes too. The screen never says that there are others. **For each customer, the broker also sees exactly what goes and what stays:** the names of the fields and the files, never the values, and for what stays the reason: "Preenchido pela imobiliária" or "Faz parte de um negócio fechado". A field the agency side changed shows the date. Of what stays, only what the broker could already see at that moment is listed, with no count of the rest: the list of each customer always ends with the same sentence, "Pode haver outros dados que você não via. Eles também ficam na imobiliária.", whether there are others or not, and the API sends no sign of it. It never appears in the summary nor near the numbers; the names of the files leave the departure page when the customer arrives. Tests: this list against what arrives, where the only difference allowed is a colleague's deal that followed its customer; the sentence about other data, identical with and without hidden data; a deal held by a fact of the broker that they no longer open; a file of a colleague's deal is neither listed nor counted; a customer who goes with a deal of the broker and one of a colleague: the broker reads 1, the owner reads 2, both deals leave, and neither the screen nor the API tells the broker of the second before the departure. It also lists what criterion 43 allows to contest. A broker who was removed gets this on the departure page and by e-mail, without customer names. **The owner and the admins are told by e-mail too,** all but who confirmed, when somebody is removed and also when the person leaves by themselves: who left, who confirmed and the day, with a link to "Quem saiu"; never how many customers, nor whether there is an individual account. Who left gets the same text with or without customers and with or without an individual account. The e-mails go to the address of that day, are tried again when they fail and never undo the departure. **Limits:** 10 attempts in an hour for whoever confirms; an admin removes at most 10 people in a day, the owner has no ceiling, and leaving oneself does not count. **What was confirmed must still hold at the end of the wait:** a password that changed, a second step turned on or a code used meanwhile stop the departure. When somebody else holds these customers for more than 5 seconds, nothing changes, the code is not spent and the person is told to try again. **New terms waiting for acceptance [to confirm: legal review]:** who does not accept them still opens this preview and leaves by themselves, with the password and the second step. Nothing else of the account opens, and removing somebody waits for the acceptance (11.1 to 11.9 of `legal-and-own-account.md`). [L: the rule; the limits: Maestro, Luan may revisit; the rest R]
38. Access to the agency ends on the next request, as in Phase 1, criterion 27. In the same transaction the departure **ends every assignment of that membership**: person in charge of customers, of deals and of follow-ups; the history keeps the name. In that transaction, too, each customer who goes is marked as **leaving**: they disappear from the agency, every write on them is refused, and the list of what goes (fields and ids of files) is recorded. The transfer follows that list. A held customer freezes the same way when the hold ends. Tests: a write, a file being sent and an export at the same instant as the departure. The transfer runs afterwards: the agency's screen neither waits for it nor shows its result or errors. The person's login and individual account are not touched. Whoever is invited again starts from zero, with a new membership and a new acceptance: they see nothing of before. Deals still held follow the old departure, with its deadline, and give access only if the agency puts the person in charge of them, through the deal. A test leaves, returns, and gets 404 for every old customer and deal. At the departure, every open request for anonymization becomes a request of criterion 72, with 10 new days, and appears on the departure page. The transfer does not wait for it. A test asks for the anonymization and removes the broker on the same day: nothing is applied on the sixth day. [L: the end of access; the rest R]
39. **The broker's customers** leave for their individual account, with the deals that are not held or closed, and disappear from the agency, for owner and admin too, except as in criteria 42 and 45. **CPF, CNPJ, RG, address and files go too, when the broker recorded them** (criterion 76); birth date, marital status and profession follow the same rule. What only a colleague or the agency recorded stays: it does not go with the broker, and leaves with the original (criterion 74). The table "What the broker may take" says it field by field, and a test covers every column of the tables involved: one that is not in the table fails. [L: they leave with the history, CPF, RG, address and files, only what the broker recorded (relayed, 2026-12-23)]
40. **The agency's customers** stay, with everything. Their deals and follow-ups with nobody left appear under "Sem responsável". Nothing of them goes to the broker, not even a name; of a held deal, only what criterion 48 shows. [L]
41. A deal follows its main customer (first `buyer`, or first `seller` when nobody buys). In a deal with people of both owners, only the broker's customers go; the others are left out of the copy, without a name, an id or a count, including in the history of participants. Someone taken out of the deal before the departure counts as left out. The free texts of such a deal do not go, because they may name who was left out. Of its files, only those that name the broker's customer and are identity, CPF, proof of address, proof of income or marital status go. These can mention a spouse who was left out: the screen warns the broker **[confirmar]**. In any deal, the contract, file or link, always stays: it never goes with the broker, and leaves with the original (criterion 74). [R]
42. **Held deals.** What holds a deal is a **hold fact**, recorded apart when that broker personally records a proposal in it, or creates it in, moves it to or reopens it into Documentação. It keeps deal, membership, reason and the time of recording, never the date typed. [L: held deals, and that a proposal or Documentação holds them; the 30 days R]

   - **Nobody else creates it and no edit rewrites it.** An admin turning the broker's call into a proposal creates nothing. The broker turning a note into a proposal creates one, with today's date. Correcting the text or the value of a proposal that is still a proposal neither ends the fact nor changes its time, whoever does it.
   - It ends when the broker removes the proposal or turns it into something else, takes the card out of Documentação, marks the deal Perdido or removes it; but if that was **in the 30 days before the departure, it still counts**. The agency may then reopen or bring back that deal until the deadline.
   - It ends at once when the agency side takes the card out of Documentação or releases the deal. An ending by the agency side, here or in the next item, holds even after the broker had already ended the fact: from then on it no longer counts, also within the 30 days. Taking the card out of Documentação, by either side, ends only the fact of Documentação; a proposal in the same deal goes on holding it. Moving between two stages of that kind ends nothing. Perdido, removal and release end all of them. Editing or removing the broker's proposal does not change it.
   - Perdido marked by anyone other than the broker ends the fact at once. A colleague who marks Perdido or takes the card out of Documentação counts as the agency side, also in the list of criterion 43.
   - A deal with a fact that counts stays in the agency, which chooses who continues it. The broker's customer in it stays too, for that deal only, until the hold ends as in criteria 45 and 46.
   - **All of this is about what happened before the departure,** which fixes the deals that are held. After it, moving a held deal between open stages, or editing or removing the proposal, ends nothing: only criteria 45 and 46 do. Removing a held deal is refused (409) until the hold ends, also with an agency's customer; the agency marks it Perdido or releases it. [M]

   Tests: call edited into proposal by an admin; proposal edited into note by the broker 29 and 31 days before; text and value of a proposal corrected by the broker, still a proposal (it holds, with the first time); a fact ended by the broker 10 days before, and then by the agency (it does not hold); a deal with a proposal and in Documentação, whose card the agency takes out (the proposal still holds it); creation and reopening in Documentação; Perdido and removal by the broker 29 and 31 days before; a proposal typed with a past date; Perdido marked by an admin a year before, by an admin the day before and by a colleague in charge of the same deal; the card taken out of Documentação by that colleague: none of them holds. After the departure: the card taken out of Documentação, moved between stages and the proposal removed (still held, with the same deadline); removing the deal (409), with a customer of either side.
43. **After the departure,** and without ever delaying the cut of access [M], the agency records the broker's commission for each deal in progress, of either owner: an amount, or a percentage of the fee. The broker accepts it or marks "Não concordo", and neither answer blocks the departure. Until it is recorded, both see "Comissão não combinada". The system records and never moves money. [L: the commission is recorded; how, Q7] The departure page also lists the broker's deals that the agency side marked Perdido, or took out of Documentação, in the last 30 days. The broker can contest each one and ask for a commission, which the agency accepts or refuses; the answer is recorded. Tests: a deal marked Perdido 29 and 31 days before; one marked Perdido, and one taken out of Documentação, by a colleague; the access cut with no commission recorded, and one recorded and answered later. [R]
    For a deal that goes with the broker, the agency keeps, for this record alone, the title of the property, the date of the departure, the commission and the answer: never the customer's name, contact, value or history, and no link to the deal.
44. The deadline counts calendar days in `America/Sao_Paulo` from the day of the departure. On day 90 the deal can still be closed; on day 91 it cannot. Nobody can extend it alone. Test cases: 1, 90 and 180 days, across the turn of the year. [R]
45. **If it closes in time,** the agency keeps the closed deal and `deal.closed` is published once, as today. The customer then goes to the broker as in criterion 39, and the agency keeps only the data of the closed deal, visible to owner and admin and usable for nothing else. The same holds for deals closed before the departure. The broker keeps, in the history, the property and the close date. Of the files of a closed deal, a copy goes only of those the broker sent that name their customer and are of the kinds in criterion 41; the rest stays, also a file with no customer named. [Q5]

    **Explicit confirmation [M]:** closing a held deal, marking it Perdido or releasing it, when that makes a customer or the deal leave the agency, needs a confirmation that says which of them leaves. With two held deals of the same customer, marking the first Perdido or releasing it takes only that deal, for good, and the customer stays for the other. The customer and the deal are confirmed each by itself: a colleague may end the other hold after the page was read, and then the customer leaves too. Without a confirmation that applies, the API refuses with 422 and changes nothing. The confirmation and the 422 say only what leaves the agency, with the same words whether or not the broker has an individual account. Closing never takes the deal, so there only the customer is confirmed. When both stay, because they are the agency's, nothing is asked. Tests: the three actions with and without it; an agency's customer; a customer with two held deals, on the first, on the last, and on the last with a page read before the first ended.
46. **If it is lost after the departure, released by the agency, or the deadline passes,** the customer who was the broker's goes to the broker with that deal, as in criterion 39. An agency's customer stays, and so does the deal. A customer with two held deals goes when the last one ends. [L; the release R]
47. Closing and the deadline at the same instant have one result. A held deal that closed in time and is reopened after the deadline stays in the agency, and nothing is transferred again. [R]
48. Until the end, the departure page shows each held deal with the customer's first name and last initial (for an agency's customer, only the property), reason of the hold, state (in progress, closed, returned), deadline and recorded commission. It does not show stage changes, notes, sale value or who continued it. The broker can contest a hold; the agency side releases it or keeps it, the answer is recorded, and the deadline runs all the same. [R] The page belongs to the person and has no active account, so it is outside the header of criterion 12: every route takes the person from the session, and a test proves 404 for anyone else, including the agency's owner.
49. The transfer copies to the individual account and then marks the original in a column of its own, **not** `deleted_at`: the file cleanup deletes what has no live row, and would erase the files, including those of closed deals. It erases nothing by itself. Each customer goes whole or not at all, except for a file already missing at the origin (criterion 50); repeating after a failure duplicates nothing. A test interrupts it at every step and runs the cleanup after each. [R]
50. On arrival: a stage with the same name is used, otherwise Novo; labels are matched by name and created up to the limit; the broker becomes the person in charge. **Accepted limit:** a colleague's deal that followed its customer (41) arrives too, so after the arrival the broker may see more deals than the departure page counted (37). It arrives by the table "What the broker may take": property, value and stage go; what the colleague wrote comes only as kind and date, without the author, and the files the colleague sent stay. No screen explains the difference. The legal basis is **never copied**: a consent was given to the agency. The customer arrives as "Procedimentos para contrato", with a notice to review it **[confirmar]**. The RG is decrypted and encrypted again for the new record, because its encryption is tied to the id of the contact; the plain number never reaches a log, an event or an error. Each file is **copied** to a new key of the destination, never shared, because each account erases its own. All files are copied before the record is written, each with a hash calculated when the origin is read and checked at the destination, since the table keeps only the size. A passing failure is tried again. A file that no longer exists at the origin does not hold the customer: they go without it, the broker sees "Arquivo não encontrado: {nome}", and the operation of Imobflix is alerted; nothing in the agency changes. Leftovers of a failure are removed by the usual cleanup, which erases an unused file 12 hours after the time in its key, so a retry after that copies again with new keys. Tests: a colleague's deal, with a note, a proposal and a file of the colleague: the deal arrives, without the text, the author or the file; a deal the colleague marked Perdido arrives without the reason; the RG opens in the new record and the old ciphertext does not; erasing either copy leaves the other; a failure in the middle of the files, and a retry 13 hours later; a file missing at the origin. No arrival publishes `deal.closed` or counts as a new lead. [R]
51. If the individual account already has a customer with that WhatsApp or e-mail, the one who arrives enters separately, marked "Pode ser repetido", and the broker decides whether to merge. Nothing is joined by itself. The agency is told nothing in any case, not even an error or a delay. [R]

   **A CPF or CNPJ that the individual account already has** cannot repeat there. The customer arrives with everything else and that field empty, with the notice "Este CPF já está no cadastro de {nome}, na sua conta." and the way to merge. Nothing is lost, because the number is the same. The notice names the other record only to who has `customer:document`; others see only "Pode ser repetido". The check and the write are in one transaction: if someone registers that CPF at the same instant, the transfer tries again with the field empty, and never fails for it. The collision enters neither the agency's audit nor its screens, counts or erasure date. Tests: collision with a live record; a removed or merged one does not hold the number, so the customer arrives **with** it; two arrivals with the same CPF; registration at the same instant; the agency's answers and audit equal with and without a collision.
52. If the person owns no individual account, the customers wait, out of reach of the agency, until they create one, which is free, also from inside another account (criterion 78). What waits, now with CPF, RG and files, is a copy of its own, with CPF, CNPJ and RG encrypted for it, and files in a folder of its own, outside the agency's, which neither the cleanup nor the erasure of the agency reaches; leftovers there have their own cleanup. Nobody opens it, not even the broker, until it arrives. On arrival it is erased in the same transaction, and its files right after. The agency only sees "Entregue ao corretor", the same text and at the same moment as in the normal case. **They wait 90 days** [L, relayed 2026-12-23], counted for each customer from the day they left the agency, in `America/Sao_Paulo`; on day 90 they still arrive whole. The person is told by e-mail, without any customer's name, at the departure and 30, 7 and 1 days before the end. After that the CPF or CNPJ, RG, address, birth date, marital status, profession and files that wait are erased first, in every form the copy holds them (kept values, search hashes, names of files); that erasure is built **turned off by configuration**, with a switch of its own, until the legal review answers **[confirmar]**, and never runs before the notice of 7 days was accepted for sending at least 7 days earlier, except on day 120, after attempts on at least 3 different days and an alert to the operation; that limit does not run while sending fails for everybody. The term does not run for who already owns an individual account, even if the arrival is still being tried again. The switch only turns on with the one of criterion 74 on, or the documents would stay hidden in the agency. Until then nothing is erased and no text promises it. Name, contact, deals and history go on waiting (Q14). The agency sees no difference on day 90. Pending change requests are cancelled and the marked ownership is the one that counts. Open requests for anonymization follow criterion 38. A test does it with a person without an individual account; others cover days 90 and 91, a notice that failed, the account created at the same instant as the erasure, and an arrival that fails on day 89 and ends on day 92, whole. [R, except the 90 days and the e-mails]

### Isolation

Postgres tests, over every route and entity of `auth` and `customers`:

53. **Between workspaces:** the tests of Phase 1 (57) and Phase 2 (73) pass unchanged, and run again with a user who belongs to both workspaces: with A active, nothing of B is listed, read, changed, referred to in a body or revealed, although the person is a member of B.
54. **Agency against individual account:** the owner and an admin of the agency reach nothing of a member's individual account, before, during and after the membership. The inverse holds after the departure.
55. **Between brokers of one agency:** for every route, broker X gets the same answer for a record of broker Y as for an id that does not exist. The test lists the routes from the OpenAPI file, so a new route without a case fails.
56. **During the departure:** the transfer is the only code that writes in a workspace other than the active one: one module, documented in `multi-tenancy.md` as the single exception. Origin and person come from the membership that ended; the destination is the individual account that person **owns**, never one where they are only a member, and never comes from a request. A test proves that only what criterion 39 allows arrives, and that signed URLs of the agency stop being issued to the broker. Each account gets its own audit record; neither names the other. The one of the arrival uses the channel `system` and the nil actor (`Uuid::nil`), without the user or the name of who removed the broker. [R]

### Migration of what exists

57. **Separate deliveries, only forward**. First, the code that uses the active account, with `members_user_key` still in place; only then, in another deploy, the migration that replaces the index. Every delivery from T2 on has a migration, so the previous version does not start after it; code from before T3 would also show every customer to every broker. Each one requires a backup immediately before it, and problems are fixed with a new version. If a backup must be restored anyway, `docs/ops` has the script: save, from the current database, the ids of memberships ended, departures, acceptances, erasure requests and anonymizations since the backup; restore with the site closed; apply them again; **end every session**, because the backup revives old sessions and passwords, and ask who changed the password since then to reset it; check; only then open. If the current database is lost, the site stays closed until Luan decides, because the backup brings removed members back. The script is rehearsed once with invented data. [R]
58. Before the index is replaced, every use in the table of "The index `members_user_key`" is changed, and no code resolves a workspace from the user alone. A test drops the index in its own database, creates a person with three memberships and runs the whole flow; with the index in place it could not be written. [R]
59. The migrations only add columns, tables, constraints and indexes, and drop two unique indexes: `members_user_key` and `contacts_document_unique`. They contain no `DELETE`, no `UPDATE` of existing rows, no `DROP` of a table or column. The kind, in `workspaces` and `members`, has the constant default `individual`, so every existing account reads as individual; the other new columns are empty for existing rows. Replacements are created before the old index is dropped, and a test proves on migrated data that an individual account still refuses a repeated CPF and a person still cannot own two individual accounts. [L: no loss or change of existing data without his OK]
60. Merged into 59.
61. A test loads invented data on the previous schema, with members of all roles, contacts, closed and removed deals, files, finance and pending invitations. It runs the migrations and compares every old column of every row: identical. Then the Phase 1 to 3 flows pass on that database. [R]
62. Nobody needs to sign in again, pending invitations still work, and `grants.sql` covers each new table (a table without permission fails the existing test). [R]

### Quality

63. Every change writes its audit record in the same transaction. The audit and logs never hold customer names, reasons or commission amounts in plain text. The departure writes one record per customer in the agency, with the names of the fields and the ids of the files that went, without values, written at the same moment and with the same content for who has an account and who waits. The arrival writes one in the individual account, with the same kind of content. [R]
64. Screens have loading, empty and error states, work at 360 px and by keyboard, and have no axe violations at 360 and 1280 px. [R]
65. A Playwright flow: an agency invites a broker who already has an individual account; the broker accepts the rule, registers one customer of each origin, switches accounts, and leaves with one held deal. The deadline passes on a test clock, and each customer is where the rule says. [R]
66. `make check` passes and `security-qa` has no blocking finding.

### Security, exports and requests of the person concerned

67. **Creating an agency is refused by the server** while a configuration value, off by default, is not turned on: 403 with its own code, and neither `/criar-conta` nor the list of accounts (criterion 78) offers the choice. It is turned on only after T6. A test calls the API directly with it off. Until T6 is delivered, removing a member of an agency is refused too, because it would transfer nothing; **after T6 the value blocks only the creation**, so that turning it off never keeps a hostile member inside. A test removes a member with it off. [M]
68. **One scope for every read and write.** The repositories of `customers` take, as first argument, the account together with "everything" or "only what this person sees", instead of the workspace alone, so that the compiler finds each forgotten place. Without `customer:read_all` it restricts; if the kind of the account is unknown, it restricts. The kind comes with the membership, since the role alone does not know it. It covers contacts (list, search, total, matches, birthdays, removal), deals (board, totals, list, stopped, neighbouring card), activities and timeline, follow-ups, use of labels, ids sent in a body, and every write that looks a record up by id: deal, lead, checklist, label, file, closing. The review lists each place. [R]
69. In an agency, a follow-up can only be given to someone who sees that customer, or that deal when it has one; otherwise 422 on `assignee_id`. When a person stops seeing them, their open follow-ups there appear under "Sem responsável". [R]
70. No screen, count, search, match, export or index includes a transferred original, except criterion 72 and the closed deals of criterion 45. **The file cleanup does include them,** as records in use: otherwise it would erase their files, also those of closed deals. A test runs it with an original that has files. [R]
71. Exports carry only that one record, never the repeated one or what is of another person. They are limited to 10 per person per hour, as today, and **50 per day**, reserved before the export, so that parallel requests never pass the limit. From T5 on, the broker is told when owner or admin exports a customer they brought. [R; the numbers are configuration values]
72. **A request of the person concerned reaches both sides**. In the agency, owner and admin search customers who left by the whole CPF or WhatsApp, in the body of the request and audited. The answer says that the data went to {name of the broker} on {date}, and nothing about an account in Imobflix. From there they record a request for correction or erasure, and the broker gets it on the departure page and by e-mail, without the data. A request to erase has a last day for the answer, and silence erases what waits: the later of the 10th day and 3 days after the e-mail went out, and never after the 15th, also when no e-mail went out **[confirmar: 15 days, LGPD art. 18]**. The day the broker read never comes earlier. A correction has no term. After the original is erased (criterion 74), the whole CPF or CNPJ still finds them until the 90th day after leaving, by a keyed hash, with the same answer. [R, Q11]

   - **Erasure, the agency's own copy:** the same treatment at the same moment for a customer transferred or waiting. It is anonymized at once, within the 5 years of closed deals. What waits for the broker is stored apart from that copy and is not touched by this. If the copy is still being made, the request is recorded and answered the same way, and the agency's own copy is anonymized as soon as that copy is checked. Meanwhile no screen of the agency shows the customer. The data of a customer already transferred is up to the broker.
   - **Of a customer held or waiting for an account:** on the departure page the broker can carry it out or contest it, with a reason. **[confirmar]** the term (art. 18, § 6).
     - Waiting: the broker's decision holds, as for one already transferred. It is recorded, and the agency is not told.
     - Held: follows criterion 36, with 10 days for the agency to attach the written request.
     - Without an answer in 10 days, the system applies it.
   - **A request still open when the broker leaves** (criterion 36) goes on, and the transfer does not wait for it. The broker is no longer in the agency, so they answer on the departure page, never inside the account, and are told by e-mail without names. [assumed by Maestro, Luan may revisit]
     - Customer who goes, transferred or waiting: from the departure it is a request of this criterion, the same for the agency in both cases. Waiting, the broker has 10 new days, counted from the departure.
     - Customer held: a contest already made and a document already attached stay valid. With the document attached, the request keeps its day. Not contested yet, the broker has 10 new days to do it. Contested, the agency keeps the days it had to attach the document.
     - A broker who already left and does not answer in the 10 days does not stop the erasure: the request is applied, as today. The rule of 36 that nothing is erased for lack of an answer is only about a deal closed after the request.
     - A closing still without an answer (criterion 36) stays with the agency, which keeps the closed deal: its own copy waits for the answer, in the same way for a customer transferred or waiting.
     - Tests: a broker who left and does not answer in 10 days; a departure on day 3 of the 5, after a contest and with the document attached, for a customer transferred, waiting and held; the same answer to the agency for the first two.
   - **The agency gets the same answer in every case:** "Pedido registrado. {corretor} foi avisado." The customer then leaves that search. For a customer transferred or waiting, when the broker acts, or does not, the agency is not told, since it would show whether there is an individual account. In a held deal, which the agency sees anyway, the person shows as removed once it is applied.

   Tests: transferred and waiting customers, each also with a deal closed more than 5 years ago, give the same status, body, later search, audit and state of the agency's copy; a request while the files are being copied; day 10 and day 11 without an answer; a contest of a waiting customer keeps the data and tells the agency nothing; a contest of a held one, with and without the written request.
73. The broker can record the same kind of request on the departure page, with or without an individual account, and owner and admin get the notice. Anonymizing in the individual account asks whether to pass it on, and never does so alone, because it would show that the account exists. Anonymizing one of two repeated records in an agency tells owner and admin that there is another, and does not anonymize it alone. A request to erase that nobody answered before the term of criterion 74 goes on, with its reminders, while the person is an owner of a property of the agency or gave an authorization there; who left reads nothing new. [R]
74. **The original is erased 30 days** after the date the screen showed "Entregue ao corretor" [L, relayed 2026-12-23; Q10], keeping only what a closed deal requires (criterion 45), as a list of fields and kinds of file closed before it is turned on **[confirmar]**. What never had a copy outside goes too, on the same day: the file of a colleague, the contract of a deal that did not close and what only the agency recorded. Nobody keeps it, so Luan says yes to it, with the numbers in hand, before it is turned on **[confirmar]**. The erasure is built **turned off by configuration, and stays off until T6 passes its review**. Until then the originals stay hidden. [R, except the 30 days]

   - **One clock** for everyone, with or without an individual account, also for the search of criterion 72. What waits is a separate copy, so the erasure does not touch it. No screen counts originals: the number would show who is waiting.
   - An original whose copy, arrived or waiting, was not checked as complete is not erased. A file recorded as missing at the origin (criterion 50) does not make the copy incomplete. The search behaves the same, and the operation of Imobflix is alerted.
   - It **includes** the records merged into the original, which keep CPF and RG since C8, the kept values and facts of criterion 76, and removed files whose object still exists. Merged records never go with the broker.

   Tests: before and after the term, a customer who arrived and one who waits give the same answer in the search and the same state of the original; a customer with a chain of merges leaves no CPF, RG or file behind; a new column without a decision fails, as in C8; the copy not checked. [R]
75. The daily e-mail of charges says which account it is about, and its link opens that account after asking to switch. [R]
76. **Who recorded each protected data** (T3). Today a contact has no author per field and a file has no sender. The audit is not a source for this rule: it belongs to another module, is written later, and does not say which record a merged value came from. From T3 on, in agencies: [R]

   - **Blocks:** CPF or CNPJ; RG with issuer; address, whole; birth date; marital status; profession. When a person fills in a block, or changes its value, a **data fact** is recorded in the same transaction: contact, block, membership and time, without the value. It is written where contacts are inserted and updated in the database, so that no screen escapes; the merge has code of its own. Saving the same value records nothing.
   - **Files:** each one keeps the membership that sent it.
   - A block goes with the broker when there is a fact of theirs; a file, when they sent it. The address is one block, so a line filled in by a colleague may go with it.
   - **When someone else changes a block with a fact of the broker,** the last value the broker recorded is kept, encrypted, one per block, tied to the fact. No screen, search, log or audit shows it. The broker is told (criterion 36) and can go back to their value with a button that does not show it. If the departure happens within 30 days of the change, the broker's value goes, with "A imobiliária alterou este campo em {data}. Confira com o cliente." After 30 days without going back, the current value goes and the kept one is erased.
   - During a hold, what goes is what was valid for the broker on the day of the departure. What the agency changes later to close the deal does not replace it, and the 30 days do not run. On the day of the departure the value that would go is kept, encrypted, for each block of a held customer, under the same rules, and it is what goes when the hold ends.
   - The kept value is also erased when the broker records or empties the block, that item or the whole customer is erased at the request of the person concerned, the origin passes to the agency, or the departure ends. Erasing an item also erases its fact and takes it off the list of what goes (criterion 38). While it exists, it is in the export for the person concerned.
   - Facts are recorded for every customer of the agency, also those "da imobiliária", because who brought them may change (criterion 33). By themselves they give no access and no right: for an agency's customer nothing goes.
   - A merge keeps, for each block, the facts of the record its value came from, or of both when the values are equal; files keep their sender. Anonymizing erases the facts of that contact.
   - What has no fact, such as data from a site form, counts as recorded by the agency and stays. In an individual account nothing is recorded, and existing rows and files do not change.
   - Known limit: a broker who retypes a value that a colleague had filled in, after emptying it, gets a fact. It is their own customer and they could read that value; the history shows it.

   Tests, for each block and for files: filled by the broker, by a colleague and by an admin; the broker's value changed by an admin 29 and 31 days before the departure, and twice in a row (the broker's value counts, not the first change); going back; a change during a hold; anonymizing with a kept value; an item erased with a kept value, before the departure and during a hold: nothing of it arrives; the same value saved again by another person; emptied by an admin (409); merge in both directions, with equal and different values, by the broker and by an admin (409); data from a site form.
77. **Telling the customer** (T6). Imobflix sends no message to customers. On arrival, each customer shows "Avise o cliente" with a ready text, which the broker sends by WhatsApp and marks as done; the record keeps the date. The text says who now has the data and how to ask for correction or erasure. It does not block the arrival. The agency does not see whether it was sent. **[confirmar]** who must tell the customer, the text and the term. [R]
78. **Opening another account** (T4). `/criar-conta` sends to Início whoever has an account, so the list of accounts ends with what this person can still open, whatever their role in the active account: [M]

   - **"Criar imobiliária",** only with `AGENCY_CREATION_ENABLED` on.
   - **"Criar conta individual",** only for who owns none, such as a broker who is only in an agency, or an assistant. It does not depend on that value. It is how the customers of criterion 52 get an account to arrive in when the person is still in another account.
   - **Where:** the name of the active account, in the app shell, opens the list. For who has only one account, that name is plain text today; when there is something to open, it becomes the same button and opens the list "Suas contas", with that account and the items above. With nothing to open, it stays plain text.
   - **Form:** `/criar-conta?tipo=imobiliaria` or `/criar-conta?tipo=individual`, the form of that kind, without the choice of kind, and with a way back. For an item the person is not offered, that address sends to Início. If the value is turned off with the form of an agency open, the 403 of criterion 67 shows its message and keeps what was typed.
   - **After creating:** the current account stays active and nothing changes in the other tabs. The screen says that the account was created and offers "Ir para {conta}" (criterion 11), which is the switch of criterion 12, and "Ficar em {conta atual}". The list now shows both accounts. No screen, notice or audit of the current account tells that another one was created (criterion 8).
   - **Errors, those of criterion 4:** repeating a creation with the same kind and document returns the account the person already owns, with the same screen. A document already used by any other account, also by another one of the same person (Q4), gives today's message on the field and says nothing about whose it is. Refused documents count in today's limit of attempts. Accounts that are created count too: at most 3 agencies per person per day and 10 owned in total (configuration values), checked under the lock of the person, so that parallel requests never pass them. Above it, 429 for the day and 409 for the total, before the document is looked at and with the same answer for a free or used one; nothing is created. Otherwise one person could occupy the CNPJ of many companies. Repeating the creation of an account the person already owns does not count. The rule of the same answer with a free or used document holds for a request that would be refused anyway, such as a second individual account; it cannot hold for an account that may be created. Known limit: whoever may still create an account and knows a document can learn that some account uses it, as at sign-up today, within the limit of attempts. The answer never says whose it is nor of which kind.

   Tests: each item with one account and with several, value on and off, in the shell and at the address; an individual owner sees no "Criar conta individual"; a member who is only a broker of an agency, and an assistant, see it with the value off; after creating, `/api/me` and a second tab still show the previous account, whose audit has nothing about the new one, and "Ir para" opens the new one; the same document sent twice, also at the same time, creates one account; a document of another person and one the same person already used in an account of the other kind give the same answer and create nothing; the limit of attempts; the limits of created agencies, also with parallel requests, and the same answer above them with a free and a used document; a second individual account gets the same 409 with a free and a used document; the value turned off with the form open; in T6, customers waiting (criterion 52) arrive when the individual account is created from inside another account, which stays active; keyboard and axe at 360 and 1280 px.

## For `security-qa`

Legal points are **[confirmar]** with whoever writes the legal texts. The articles are our reading, not legal advice.

### What the broker may take (LGPD)

The agency and the broker's individual account are treated here as two controllers, so a departure is a sharing of personal data between them. Luan's reason for the documents to go: without them the procedure of the customer stops, which harms the customer. The legal basis for it is **[confirmar]** (arts. 6, III, and 7, V). What is not in this table does not go.

| Data of a broker's customer | Default | To confirm |
|---|---|---|
| Name, WhatsApp, e-mail, type, profiles (comprador...), first contact date, marketing source, labels | goes | Legal basis of the broker after leaving: pre-contract procedures or legitimate interest (art. 7, V and IX) |
| CPF, CNPJ, RG and issuer, address | **goes** if the broker recorded it (criterion 76) [L, relayed] | Legal basis, written; whether the notice of criterion 77 is enough |
| Birth date, marital status, profession | **goes** by the same rule [L, relayed] | Same |
| Files of the customer | **goes** if the broker sent it [L, relayed] | Same; proof of income and marital status can name a spouse |
| Files of a deal that leaves, except the contract | goes if the broker sent it; with someone left out, only as in criterion 41 | |
| Files of a closed deal | only as in criterion 45 | The 5 years |
| Contract, file or link, of any deal | stays | |
| Link of a deal to a registered property (`property_id`) | stays: the copied text goes | |
| Any of the above recorded only by a colleague, the agency or a site form | stays | |
| Lead: intent, property of interest, down payment, installment, date | goes | |
| Lead: message, campaign, UTM fields, page and consent | stays | A consent given to the agency does not cover the broker (art. 7, § 5) |
| `legal_basis` | not copied: criterion 50 | Which one applies on arrival |
| `external_reference` | stays | |
| Deal: property, value, stage, due date | goes | |
| Loss reason | goes only when the broker who leaves was the one who marked the deal Perdido, and nobody is left out of the deal (criterion 41); otherwise, or when it is not known who marked it, it stays | It is free text, and a colleague may have written it |
| Deal: description, checklist, contract link, fee | stays | |
| `contacts.notes` | stays: it has no author, and may hold matters of the agency or of other people | |
| History: calls, messages, visits, proposals, notes written by the broker; follow-ups they were in charge of | goes, with text, except in a deal with someone left out (criterion 41) | Texts can still name third parties. The departure screen tells the broker |
| History written by other people | only kind and date, without text or author | |
| Templates of contracts (`contract-templates.md`) | stay | Texts of the agency, about no customer |
| Who referred the customer (`referral-and-reviews.md`, criterion 18) | goes, with the note, only when the broker recorded it, nobody else changed it, and who referred goes too; otherwise it stays, and nothing says so | It speaks of another person, and somebody of the agency may have written the note |
| What the customer looks for (`property-match.md`, criterion 19) | goes only when the broker recorded it and nobody else changed it; otherwise it stays | Somebody of the agency may have written it |
| Automatic history (stages, value, participants) | goes, without people left out and without the names of members | |
| Requests to erase, with the answers of the agency about its own 5 years of a closed deal and who gave them | stays | |
| Closed deal, before or during the hold | stays; the broker keeps property and close date | The 5 years |
| Data of other people in the deal (spouse, seller) | stays, unless they are also the broker's customers | How to treat a couple registered with mixed origins |

To confirm with whoever writes the legal texts:

1. Who tells the customer about the change of controller, when and by which channel (arts. 9 and 18, VII). Imobflix sends no message to customers today.
2. Whether 30 days (Q10) is right for the original, and what exactly a closed deal requires to be kept (arts. 15 and 16).
3. Whether the acceptance in the invitation is enough, or the agency and the broker need an agreement.
4. Who is the controller while the customers wait for an account (criterion 52), and for how long documents may wait.
5. Whether the broker has a legal basis to take the documents, or needs the customer's agreement. If it is needed, the alternative is: name, contacts and history go at once; CPF, RG and files stay in the waiting copy of criterion 52 and are released customer by customer, when the broker records the agreement.

The answers block turning T6 on, not building it, and none blocks T3.

### Settled with `security-qa`

1. **Same customer on both sides:** each one keeps their own record. Inside an agency, only owner and admin see that it repeats. On arrival nothing is joined.
2. **Export before a removal:** criterion 71 adds limits and a notice, besides the audit.
3. **False "Eu trouxe":** review list for owner and admin (criterion 20).
4. **Writing in another account without an `Actor`:** accepted as a single exception (criterion 56).
5. **One individual account per person** through the kind in `auth.members`, and **409 when the agency removes a deal** of a broker's customer: accepted.
6. **No record for a person without an individual account:** accepted in T1 only; the record of the person comes before T4 (criterion 14).

## Out of scope

- Properties at a departure and the captor rule: Luan decided them (item 7), but the modules do not exist yet. They go in the properties and captor specs.
- Referrals, captor and referrer sign-up, reviews, rental, the new look.
- Assistants and finance people in agencies; other roles; teams or managers inside an agency.
- Turning an individual account into an agency, transferring or closing an agency, merging accounts (Q4).
- Automatic distribution of leads, duty shifts, commission split between brokers beyond criterion 43, payments.
- Bringing many customers from the individual account at once. In this delivery the broker registers in the agency those they want to bring.
- Moving customers from one broker to another when both stay in the agency.

## Suggested order

| Step | Delivers (criteria) | Depends on |
|---|---|---|
| **T1** Active account of the session, memberships by workspace, account header | 9–12, 14 (first step), 58 | none |
| **T1.1** Screens of T1: switcher, account header, stopped page | 12, 13, 75 | goes out together with T1 |
| **T2** Kind of account, one individual account per person, creation of agencies turned off. Forward-only | 1–6, 59, 67 | T1 |
| **T3** Ownership, person in charge, scope, visibility, repeated customers, exports. Forward-only | 20–32, 36 (emptying and removing files), 59, 68–71, 76 | T2 |
| **T3.1** Record of the person. Forward-only | 14 (second step) | T1 |
| **T4** Index, invitation with the rule, opening another account from the list. Its screens also update `screens/app-shell.md` and `screens/workspace-creation.md`. Forward-only | 8, 15–19, 57, 59, 61, 62, 78 | T1 and T1.1 in production; T3; T3.1 |
| **T5** Change requests, notices to the broker, hold facts. Forward-only | 33–36, 42 (recording), 71 (notice) | T3 |
| **T6** Departure, transfer, held deals, requests of the person concerned, term of the original. Forward-only | 37–52, 56, 72–74, 77 | T4, T5; legal review before it is turned on |
| **S, E1** Security review and full flow | 53–55, 63–66 | all |

- **The backend of T1 goes out only together with its screens** (criteria 12, 13 and 75). Otherwise a person who left one account and joined another would be stuck in `/criar-conta` on their other device, whose session still records the old account. Assumed by Maestro, Luan may revisit.
- Data facts (criterion 76) are in T3, before any broker enters an agency. What is not recorded then cannot be recovered later.
- Hold facts are recorded before any agency exists, so none is missing at the first departure.
- T4 waits for T3: a broker must not enter an agency before the visibility rule exists.
- **No agency is created before T6**, and the server refuses it (criterion 67). Otherwise a broker accepts a rule that the system cannot fulfil.
- C7 (site forms) and C8 (merge, export, anonymize) of Phase 2 are touched by criteria 30, 31, 36 and 71 to 73. T3 adapts them.
- **Turning agencies on** needs criterion 78 in production, T6, the legal review and Luan's GO.

## Open questions for Luan

The recommendations below are **assumed by Maestro, Luan may revisit**. The spec follows them until he answers. The numbers do not change: questions 1, 8 and 9 were answered on 2026-12-23 and left the list ("What Luan said", 14 and 16 to 19). Question 10 has his answer of 2026-12-23, relayed.

2. **Is 90 days the deadline, and what is its range?** *Recommendation (assumed by Maestro, Luan may revisit):* 90, from 1 to 180, always the number the broker accepted.
3. **Does an agency need a CNPJ?** *Recommendation (assumed by Maestro, Luan may revisit):* yes; whoever works with a CPF uses the individual account.
4. **Can an individual account become an agency?** The document is unique, so a broker who already used the company's CNPJ in an individual account cannot open the agency with it. *Recommendation (assumed by Maestro, Luan may revisit):* not in this delivery; handle the first cases with support and spec the conversion if they appear.
5. **When a broker's customer has a closed deal, who keeps what?** *Recommendation (assumed by Maestro, Luan may revisit):* the closed deal stays in the agency, as its record, and the customer goes to the broker with their history, with the data and files of criterion 76; the contract and the other files of that deal stay.
6. **Can the same person be registered more than once in an agency, one for each side?** It bends "one person, one record", which he confirmed on 2026-12-21. *Recommendation (assumed by Maestro, Luan may revisit):* yes, only in agencies; owner and admin see both.
7. **Who sets the commission of a held deal?** *Recommendation (assumed by Maestro, Luan may revisit):* the agency types it at the departure and the broker accepts or disagrees; without agreement the departure goes on and the disagreement is recorded. Also to confirm: whether the commission still holds when a deal of an agency's customer closes after the deadline. We recommend that it does not.
10. **When is the agency's copy of a customer who left erased?** *Luan's answer, relayed (2026-12-23):* in 30 days, keeping only what a closed deal requires. They count from "Entregue ao corretor", the same for everyone, so that the date does not show who has no individual account. The erasure stays turned off until T6 passes its review.
11. **Which terms apply to a request for erasure that involves the broker?** *Luan's answer (2026-12-23):* he does not know; the 5 and the 10 days stand as **provisional**, to confirm with the legal review and with him. *Recommendation (assumed by Maestro, Luan may revisit):* 5 days for the broker of the agency to contest; after a contest, 10 days for the agency to attach the written request of the person concerned, or the request falls; 10 days for a broker who left to carry it out or contest before the system applies it. The same 5 and 10 days apply to erasing a single data or file of the broker's customer. **[confirmar]** all three.
12. **May the sign-ins of an assistant leave the audit of the broker they work for?** It changes criterion 59 of Phase 1. *Recommendation (assumed by Maestro, Luan may revisit):* yes, before agencies open. What the assistant does in the account stays audited; sign-in, password and 2FA go to a record that only the assistant sees, because with several accounts they would show the routine in other jobs.
13. **Is a customer that the broker had already removed from the list erased 30 days after the departure?** They stay in the agency, under Removidos, and do not go with the broker. *Recommendation (assumed by Maestro, Luan may revisit):* yes, by the same clock of criterion 74, turned off by configuration and with a switch of its own. Until he answers nothing of them is erased by term.
14. **After the 90 days of criterion 52, for how long do the name, the contact and the history go on waiting** for who never created the account? *Recommendation (`security-qa`; Luan has not answered):* erase the rest on day 180, counted from the same date, with the same notices, turned off and with a switch of its own; only a record with the date and the number of customers stays. The term goes to the legal review too **[confirmar]**. Until then they are kept.

Also decided by the Maestro, assumed by Maestro, Luan may revisit: agencies cannot be created until the departure is ready (criterion 67).
