# Phase 1 — Access

**Status: DRAFT. Luan has not given the Phase 1 GO.** Nothing here starts before that GO and the end of Phase 0.

Goal: a broker creates an account, proves e-mail and phone, signs in safely, opens a `Workspace` on the Gratuito plan, invites the team and fills in the professional profile. From here on, every request has a real `Actor`.

Track: Full (auth, isolation, migrations, secrets). Sources: brief sections 4 (isolation), 5, 9 (billing only), 12 and 13; `docs/delivery/decisions.md` (2026-12-21).

`(Qn)` marks a value or rule that is **not in the brief**. It is a proposal, and only becomes valid when Luan answers question n.

## User stories

1. As a broker, I sign up with name, e-mail, phone and password, and confirm both channels, so that only I can open my account.
2. As a broker who stopped halfway, I continue the sign-up from where I was.
3. As a user, I sign in, stay signed in and sign out.
4. As a user who forgot the password, I recover access by e-mail.
5. As a user, I turn on 2FA and keep recovery codes, so that a leaked password is not enough.
6. As a user, I see where my account is signed in and end one session or all of them.
7. As a user, I change my e-mail, phone or password without losing the account.
8. As a broker, I create my workspace with my CPF or CNPJ and start on the Gratuito plan.
9. As an owner, I invite people, choose their role and remove them.
10. As a broker, I fill in my professional profile in steps and see what is still missing to publish.
11. As an owner, I see my plan and measured usage in Configurações.

## Scope

### `auth` module (schema `auth`)

- Users, sign-up, verification codes, sessions, password recovery, TOTP, workspaces, members, invitations, roles and broker profile. The brief has no separate crate for workspaces or profile.
- Traits `EmailGateway` and `PhoneCodeGateway` (WhatsApp, SMS), each with a fake.
- Publishes `workspace.created` with `{ workspace_id, occurred_at }` through the outbox. This is the only contract with `billing`.

### `billing` module (schema `billing`)

- `Plan`, `Subscription` and `UsageRecord`, as in brief section 9. Seeds the Gratuito plan with no limits.
- Consumes `workspace.created`. Reads: current plan and usage of the period.

### Frontend

| Route | Screen |
|---|---|
| `/cadastro`, `/cadastro/verificacao` | sign-up and both codes in one step |
| `/entrar`, `/entrar/verificacao` | sign-in, TOTP or recovery code |
| `/recuperar-senha`, `/redefinir-senha` | password recovery |
| `/criar-conta` | workspace name and holder's CPF or CNPJ |
| `/convite` | accept an invitation |
| `/configuracoes/perfil` | profile, in steps |
| `/configuracoes/seguranca` | password, e-mail, phone, 2FA, active sessions |
| `/configuracoes/membros` | members and invitations |
| `/configuracoes/plano` | plan and usage |

## Acceptance criteria

### Sign-up and verification

1. Sign-up asks for name, e-mail, phone and password only. Terms acceptance: (Q9). An invalid field returns 422 with `field` and a pt-BR message shown on that field.
2. The password is stored only as an Argon2id hash with a per-user salt. A test checks the stored format. Password policy: (Q2).
3. E-mail and phone each receive a different 6-digit code, both entered on the same step. A code works once and expires 10 minutes after it is sent.
4. Only the HMAC of each code is stored, with a key from the environment. The plain code appears in no table (including `kernel.outbox` and `audit.records`), log or API response.
5. No account gets an access session until both channels are confirmed. With one or none confirmed, every protected route returns 401.
6. A user who left halfway continues with the confirmed channel still confirmed: in the same browser, or by signing in once the e-mail is confirmed. Before the e-mail is confirmed, signing in returns the same 401 as a wrong password (otherwise it would reveal which e-mails exist), and signing up again restarts the step.
7. The phone is stored in E.164. Only Brazilian mobile numbers (+55) are accepted; anything else returns 422 with `field: "phone"`.
8. The code goes by WhatsApp. It goes by SMS when the user asks for it or when the WhatsApp gateway fails. Both paths are tested with the fake.
9. Asking for a new code invalidates the previous one for that channel.
10. E-mail is unique after normalization: lower case and, for Gmail, no dots and nothing after `+`. `Ana.Silva+x@gmail.com` and `anasilva@gmail.com` are the same account.
11. A verified phone belongs to one account only. What the second person sees: (Q3).
12. Sign-up with an e-mail or phone already in use returns the same status, body and next screen as a new one, and hashes the password in both cases. The owner of an existing e-mail receives a notice instead of a code.
13. Sign-up with a disposable e-mail domain is refused with 422.

### Limits

14. The limits below hold, return 429 with a pt-BR message, and are counted in Postgres. They also hold under parallel requests (test: 20 simultaneous attempts never exceed the limit, and one code is never consumed twice).

| Limit | Proposed value (Q1) |
|---|---|
| Interval between sends, per channel | 60 s |
| Wrong attempts per code | 5, then the code is dead |
| Codes per phone number or e-mail | 5 per day |
| Codes per IP | 30 per day |
| Sign-ups per IP | 10 per day |
| Failed sign-ins | 5 per e-mail and IP in 15 min; 20 per e-mail in 1 h; 30 per IP in 15 min |
| Wrong TOTP or recovery codes | 5 per account in 15 min |
| Recovery e-mails | 3 per e-mail in 1 h |

15. Limits by e-mail count the same whether or not the e-mail has an account.
16. The client IP comes from the forwarding header only when the request arrives through the trusted proxy. A forged header does not bypass a limit.
17. Phone codes have a daily spending ceiling. Reaching it stops sending and raises one alert that day; the user sees a message to try later. Ceiling and recipient: (Q4).

### Sign-in, tokens and sessions

18. A wrong password and an unknown e-mail return the same 401 body, and both run a password hash check.
19. The access JWT lasts 15 minutes, is signed with an asymmetric key and carries `kid`. A token that is expired, altered, unsigned, signed with another algorithm or with an unknown `kid` returns 401.
20. After a key rotation, new tokens use the new `kid` and tokens from the previous key work until they expire.
21. The refresh token is opaque, stored only as a hash and replaced on every use.
22. Using an already replaced refresh token revokes the whole family: the thief's token and the legitimate one both return 401. A test covers it.
23. Two tabs refreshing at the same time do not sign the user out.
24. Both cookies are `HttpOnly`, `Secure` and `SameSite=Lax`. No token appears in a response body, `localStorage` or `sessionStorage`.
25. Every write without valid CSRF protection returns 403 and changes nothing, including sign-in, refresh and sign-out.
26. The sessions screen lists the user's active sessions with device, approximate last use and a mark on the current one. The user can end one or all.
27. An ended session stops working on the next request, without waiting for the 15 minutes of the JWT. The same holds for a removed member or a changed role.
28. Session lifetime without use: (Q5).
29. The Phase 0 development actor (`DEV_WORKSPACE_ID`, `DEV_USER_ID`) is removed from the code and from `.env.example`.

### Password, e-mail and phone changes

30. Changing the password requires the current one and ends all other sessions.
31. Password recovery goes only by e-mail, never by phone. The request returns the same answer for known and unknown e-mails. Method: (Q6).
32. Resetting the password ends all sessions and does not sign the user in. With 2FA on, the next sign-in still asks for the code.
33. Changing the e-mail or phone requires the password and a code sent to the new one. The old one stays valid until then, and a notice goes to the old e-mail (for a phone change, to the current e-mail).

### 2FA

34. 2FA is optional. It turns on only after the user confirms a valid TOTP code; abandoning the setup leaves it off.
35. Turning it on shows 10 recovery codes once. Each works once, and only their hashes are stored.
36. The TOTP secret is encrypted in the database, with a key from the environment, and is never returned after setup.
37. With 2FA on, a correct password alone gives no session. The same TOTP code is not accepted twice.
38. Turning it off requires the password and a code. Lost device: (Q10).

### Workspace, members and roles

39. A verified user without a workspace is taken to `/criar-conta`. Business routes return 403 until a workspace exists.
40. Creating a workspace requires the holder's CPF or CNPJ with valid check digits, including the alphanumeric CNPJ **[confirmar format with Receita Federal]**. The creator becomes `owner`.
41. The holder's document is unique across workspaces, also under two simultaneous requests. Message shown: (Q11).
42. The roles are `owner`, `admin`, `broker`, `finance` and `assistant`. A test covers each role against each Phase 1 permission, following the matrix in (Q7).
43. Finance access is its own permission, not implied by any listing, customer or member permission.
44. An invitation is tied to one e-mail and one role, works once and stores only the hash of its token. Only an account with that verified e-mail can accept it. The invited person verifies e-mail and phone like anyone else. Rules: (Q8).
45. The inviter never learns whether the invited e-mail already has an account.
46. No one can give a role above their own, and the workspace never ends up without an `owner`.

### Broker profile

47. The profile has every field listed in brief section 5, saved step by step. Leaving and returning keeps what was saved. Ownership and fixed lists: (Q12).
48. The profile shows which of the five items required to publish are missing: document, CRECI, photo, address and area of activity. No missing item blocks the rest of the CRM.
49. Bank data and the Pix key are encrypted in the database. Documents, bank data and the Pix key are masked by default; revealing one writes an audit record.
50. Public data (professional name, photo, CRECI, presentation, area of activity) and private data come from separate response types. A test proves the public one carries no private field.
51. The form says what each sensitive field is for.
52. Photo and CRECI card go to the private bucket. The type is checked by content, not by extension; a wrong type or a file above the limit (Q12) returns 422. They are read only through short-lived signed URLs.

### Billing

53. Every new workspace gets exactly one subscription to Gratuito, even if `workspace.created` is delivered twice.
54. A usage record is counted once per source event, tested with invented events. Published properties and received leads show zero until their sources exist (Phases 6 and 9). Period: (Q13).
55. `/configuracoes/plano` shows the plan name and usage, with no price and no payment option.
56. No module other than `billing` contains a plan name or price.

### Isolation, audit and quality

57. Postgres tests prove that workspace A cannot list, read, change or remove workspace B's members, invitations, profiles, files, subscription or usage: 404 by id, absent from lists.
58. A user cannot see or end another user's session, not even within the same workspace (404).
59. Every change made inside a workspace writes an audit record with actor, time, channel and what changed. Passwords, codes, tokens, secrets and the values of encrypted fields never appear in it.
60. No log contains name, e-mail, phone, document, code or token. A test runs the full sign-up and inspects the captured logs.
61. With `APP_ENV=production` the API refuses to start with a fake gateway or without the required keys.
62. Responses carry a CSP and the security headers agreed with `security-qa`.
63. Every screen has loading, empty (where there is a list) and error states, works at 360 px and by keyboard, and has no axe violations at 360 px and 1280 px. Code fields accept pasting the whole code.
64. A Playwright flow covers: sign-up, both codes, workspace, profile step, 2FA on, sign-out and sign-in with TOTP.
65. `make check` passes and `security-qa` has no blocking finding.

## Out of scope

- Affiliate access and `/afiliado` (Phase 4.1); OAuth, personal tokens and connections (Phase 5); extension pairing (Phase 7).
- CRECI verification and the platform admin area (Phase 9). In this phase the CRECI is self-declared.
- Payment, invoices, prices and changing plans. The "does this fit the plan?" port, which arrives with its first caller (Phase 6).
- WhatsApp or SMS for anything but the verification code. Phone as 2FA or recovery.
- Sign-in with Google or others, passkeys, "remember this device". Not in the brief.
- Deleting a workspace and transferring ownership (Q8); exporting or deleting a user's data (Q9).
- Hiring providers and production deploy.

## External providers

All stay behind gateways, with fakes in development and tests. **Hiring any of them needs Luan's GO** (Q4).

| Need | Development and tests | Production |
|---|---|---|
| E-mail | in-memory fake; Mailpit in Compose | transactional e-mail provider, to choose before the first deploy |
| WhatsApp | in-memory fake; in Compose the message lands in Mailpit, so QA can read the code | official API, authentication template **[confirmar requirements, approval and price with Meta]** |
| SMS | same as WhatsApp | SMS provider with delivery in Brazil **[confirmar sender rules and price]** |

The disposable-domain list is a file in the repository, with its source and licence noted. It is not a service.

## Suggested task split

One agent per module, each task at most one day of work. Tasks in the same crate run in sequence; different tracks run in parallel.

| Task | Agent · Owns | Delivers (criteria) | Depends on |
|---|---|---|---|
| D1 | `ux-ui-designer` · `docs/product/screens` | screen specs: access, security, then members, profile and plan | GO and answers |
| A1 | `backend-dev` · `auth` | sign-up, codes, gateways, limits (1–17) | GO and answers |
| A2 | `backend-dev` · `auth` | sign-in, tokens, CSRF, sessions, password (18–28, 30–32) | A1 |
| A3 | `backend-dev` · `auth` | workspace, members, invitations, roles, event (39–46) | A2 |
| A4 | `backend-dev` · `auth` | 2FA (34–38) | A2, after A3 |
| A5 | `backend-dev` · `auth` | profile and files (47–52) | A3, after A4 |
| A6 | `backend-dev` · `auth` | e-mail and phone change (33) | A2, after A5 |
| B1 | `backend-dev` (second) · `billing` | plan, subscription, usage (53–54, 56) | GO; the event contract above |
| I1 | one integrator · `app`, `shared_kernel`, `deploy`, OpenAPI | real `Actor`, wiring, proxy IP, headers, keys (16, 29, 61, 62) | A2; a short pass after each backend task |
| F1 | `frontend-dev` · `features/auth` | sign-up, sign-in, recovery, single refresh across tabs (23) | D1, OpenAPI of A1 and A2 |
| F2 | `frontend-dev` · `features/workspace` | workspace, invitation, members | D1, OpenAPI of A3 |
| F3 | `frontend-dev` · `features/security` | password, sessions, 2FA, e-mail and phone | D1, OpenAPI of A2, A4 and A6 |
| F4 | `frontend-dev` · `features/profile` | profile in steps | D1, OpenAPI of A5 |
| F5 | `frontend-dev` · `features/billing` | plan and usage (55) | D1, OpenAPI of B1 |
| Q | `backend-qa`, `frontend-qa` | check each task and write missing tests (57–60, 63–64) | each task |
| S | `security-qa` · read-only | first pass after A2 and I1, final pass at the end (65) | A2, I1; all |

- **In parallel from the start:** D1, A1 and B1. Then the frontend follows one step behind `auth`, using MSW over the published OpenAPI.
- **Critical path:** `auth` (A1 to A6). It is one crate, so a second agent there would conflict.
- **For I1 to settle:** Phase 0 audit records need a `workspace_id`, but sign-up happens before one exists. Proposal: audit starts at workspace creation; earlier steps keep only timestamps in `auth` tables.
- New dependencies (Argon2, JWT, TOTP, encryption, SMTP) each need a written reason in the PR.

## Open questions for Luan

"Before start" blocks the first tasks. The others can be answered while those run.

**Before start**

1. **Are the limits in criterion 14 good?** The brief asks for limits but gives no numbers. *Recommendation:* accept the table and keep the values in configuration, to adjust with real use.
2. **What is the password policy?** *Recommendation:* 10 to 128 characters, refusing common passwords, with no forced symbols or periodic change.
3. **What happens when someone confirms a phone that already belongs to another account?** *Recommendation:* send the code normally and, only after the right code proves the number is theirs, say it is already in use and offer sign-in or another number. Until then nothing is revealed.
4. **Providers: may we hire, what is the daily ceiling, and who gets the alert?** *Recommendation:* hire nothing now; build with fakes. Bring you a price comparison before the first deploy. Start with a ceiling of R$ 20 per day, with the alert by e-mail to you. Begin the Meta business registration early, because its approval does not depend on us.
5. **How long does a session last without use?** *Recommendation:* 30 days, renewed at each use.
6. **How does password recovery work?** *Recommendation:* a single-use link by e-mail, valid for 30 minutes.
7. **What can each role do?** The brief only fixes that finance is separate and that whoever handles listings sees neither finance nor customer documents. *Recommendation:* the matrix below for Phase 1, with the rest decided in each module's phase.

| Phase 1 permission | owner | admin | broker | finance | assistant |
|---|---|---|---|---|---|
| Edit workspace data | yes | yes | no | no | no |
| Invite, change role, remove | yes | yes, except the owner | no | no | no |
| See members | yes | yes | yes | yes | yes |
| See audit | yes | yes | no | no | no |
| See plan and usage | yes | yes | no | no | no |
| Finance (used from Phase 3) | yes | no, unless granted by the owner | no, unless granted by the owner | yes | no |

8. **How do invitations and ownership work?** *Recommendation:* invitation by e-mail, valid for 7 days, revocable. One owner per workspace, with no transfer in this phase. Each person belongs to one workspace for now; someone who already has one is told so only when accepting. If brokers will commonly work in two accounts, tell us now, because it changes the sign-in.
9. **Terms of use, privacy policy and data requests (LGPD)?** The brief does not mention them for brokers. *Recommendation:* a required acceptance at sign-up, storing version and date, with a placeholder text now and the final text from you before the first deploy. Export and deletion of an account handled by hand until a later phase.

**During the phase**

10. **What if the user loses the phone and the recovery codes?** *Recommendation:* no self-service; you confirm the identity and a documented procedure in `docs/ops/` turns 2FA off. A recovery code is also accepted to turn 2FA off.
11. **What do we show when the CPF or CNPJ already has a workspace?** *Recommendation:* "Não foi possível usar este documento. Fale com o suporte.", without confirming that it exists, and with an attempt limit.
12. **Who owns the profile, and which lists are fixed?** *Recommendation:* the profile belongs to the person, not the workspace; only that person sees their private data, and colleagues see the public part. CRECI type: Pessoa física, Pessoa jurídica, Estagiário. CRECI status: Ativo, Suspenso, Cancelado **[confirmar both lists with CRECI]**. Cities, neighbourhoods, specialties and languages as free tags. Photo and card in JPG, PNG or WebP, up to 10 MB.
13. **What is the usage period?** *Recommendation:* calendar month in `America/Sao_Paulo`. How to count a property published for part of the month can wait for Phase 6.
