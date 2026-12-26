# Phase 1 — Access

**Status: approved.** Luan gave the GO on 2026-12-21. Track: Full (auth, isolation, migrations, secrets).

Goal: an individual broker creates an account, proves e-mail and phone, signs in safely, opens a `Workspace` on the Gratuito plan and fills in the professional profile. Whoever helps the broker (assistant, finance) can be invited. From here on, every request has a real `Actor`.

Sources: `docs/delivery/decisions.md` ("Phase 1 GO"), which wins over the brief; brief sections 4 (isolation), 5, 9 (billing only), 12 and 13; screens in `docs/product/screens/`; provider facts in `docs/product/research/phase-1-providers.md`.

## User stories

1. As a broker, I sign up with name, e-mail, phone and password, and confirm both channels, so that only I can open my account.
2. As a broker who stopped halfway, I continue the sign-up from where I was.
3. As a user, I sign in, stay signed in and sign out.
4. As a user who forgot the password, I recover access by e-mail.
5. As a user, I turn on 2FA and keep recovery codes, so that a leaked password is not enough.
6. As a user, I see where my account is signed in and end one session or all of them.
7. As a user, I change my e-mail, phone or password without losing the account.
8. As a broker, I create my workspace with my CPF or CNPJ and start on the Gratuito plan.
9. As an owner, I invite whoever helps me, choose their role and remove them.
10. As a broker, I fill in my professional profile in steps and see what is still missing to publish.
11. As an owner, I see my plan and measured usage in Configurações.

## Scope

### `auth` module (schema `auth`)

- Users, sign-up, verification codes, sessions, password recovery, TOTP, workspaces, members, invitations, roles and broker profile. The brief has no separate crate for workspaces or profile.
- Traits `EmailGateway`, `WhatsAppGateway` and `SmsGateway`, each with a fake. Real implementations: Resend and Evolution API. SMS stays with the fake only.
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
| `/termos`, `/privacidade` | legal pages, placeholder text for now |
| `/configuracoes/perfil` | profile, in steps |
| `/configuracoes/seguranca` | password, e-mail, phone, 2FA, active sessions |
| `/configuracoes/membros` | members and invitations |
| `/configuracoes/plano` | plan and usage |

## Acceptance criteria

### Sign-up and verification

1. Sign-up asks for name, e-mail, phone and password, plus acceptance of the terms, which starts unticked and is required. The accepted version and time are stored, and the version is the one shown on `/termos` and `/privacidade`. An invalid field returns 422 with `field` and a pt-BR message shown on that field.
2. The password is stored only as an Argon2id hash with a per-user salt; a test checks the stored format. It has 10 to 128 characters, at least one special character, and is not in the common-password list. A special character is anything that is not a letter, a digit or a space; accented letters are letters. Backend and frontend run the same test cases (`senhalonga1` fails, `sénhalonga1` fails, `senha longa 1` fails, `senhalonga1!` passes). The rule applies to sign-up, reset and change.
3. E-mail and phone each receive a different 6-digit code, both entered on the same step. A code works once and expires 10 minutes after it is sent.
4. Only the HMAC of each code is stored, with a key from the environment. The plain code appears in no table (including `kernel.outbox` and `audit.records`), log or API response.
5. No account gets an access session until both channels are confirmed. With one or none confirmed, every protected route returns 401.
6. A user who left halfway continues with the confirmed channel still confirmed: in the same browser, or by signing in once the e-mail is confirmed. Before the e-mail is confirmed, signing in returns the same 401 as a wrong password (otherwise it would reveal which e-mails exist), and signing up again restarts the step.
7. The phone is stored in E.164. Only Brazilian mobile numbers (+55) are accepted; anything else returns 422 with `field: "phone"`.
8. The phone code goes only by WhatsApp. There is no SMS option on screen or in the API; `SmsGateway` exists as a trait with a fake and is not wired. When the WhatsApp gateway refuses the send, the API says so and the user can ask again at once, without the 60 s wait.
9. Asking for a new code invalidates the previous one for that channel.
10. E-mail is unique after normalization: lower case and, for Gmail, no dots and nothing after `+`. `Ana.Silva+x@gmail.com` and `anasilva@gmail.com` are the same account.
11. A verified phone belongs to one account only. The code is sent normally; only after the right code does the API answer that the phone is already in use, and the screen offers sign-in or another number.
12. Sign-up with an e-mail or phone already in use returns the same status, body and next screen as a new one, and hashes the password in both cases. The owner of an existing e-mail receives a notice instead of a code. An unconfirmed sign-up reserves neither the e-mail nor the phone.
13. Sign-up with a disposable e-mail domain is refused with 422.

### Limits

14. The limits below hold, return 429 with a pt-BR message, and are counted in Postgres. They also hold under parallel requests (test: 20 simultaneous attempts never exceed the limit, and one code is never consumed twice).

| Limit (kept in configuration) | Value |
|---|---|
| Interval between sends, per channel | 60 s |
| Wrong attempts per code | 5, then the code is dead |
| Codes per phone number or e-mail | 5 per day |
| Codes per IP | 30 per day |
| Sign-ups per IP | 10 per day |
| Failed sign-ins | 5 per e-mail and IP in 15 min; 20 per e-mail in 1 h, counted apart for each browser where the current password was already used; 30 per IP in 15 min |
| Wrong TOTP or recovery codes | 5 per account in 15 min |
| Recovery e-mails | 3 per e-mail in 1 h |
| Wrong current password, signed in | counts as a failed sign-in; the 20 per e-mail are counted apart from the ones of who is signed out |
| Refused documents when creating a workspace * | 5 per person per day |
| Invitation e-mails, resends included * | 20 per workspace per day and, from T4 on, 40 per person per day across all accounts |

\* Value set by the PO: the decisions ask for a limit on documents but give no number, and invitations send e-mail to any address.

15. Limits by e-mail count the same whether or not the e-mail has an account.
16. The client IP comes from the forwarding header only when the request arrives through the trusted proxy. A forged header does not bypass a limit.
17. Phone codes have a ceiling of R$ 20 per day (`America/Sao_Paulo`): accepted sends times a configured unit price, in both WhatsApp modes. Reaching it stops sending, sends one alert that day to the address in configuration, and the user sees a message to try later.

### Sign-in, tokens and sessions

18. A wrong password and an unknown e-mail return the same 401 body, and both run a password hash check.
19. The access JWT lasts 15 minutes, is signed with an asymmetric key and carries `kid`. A token that is expired, altered, unsigned, signed with another algorithm or with an unknown `kid` returns 401.
20. After a key rotation, new tokens use the new `kid` and tokens from the previous key work until they expire.
21. The refresh token is opaque, stored only as a hash and replaced on every use.
22. Using an already replaced refresh token revokes the whole family: the thief's token and the legitimate one both return 401. A test covers it.
23. Two tabs refreshing at the same time do not sign the user out.
24. Every authentication cookie, including the ones for a sign-up in progress and a pending second step, is `HttpOnly`, `Secure` and `SameSite=Lax`. No token appears in a response body, `localStorage` or `sessionStorage`.
25. Every write without valid CSRF protection returns 403 and changes nothing, including sign-in, refresh and sign-out.
26. The sessions screen lists the user's active sessions with device, approximate last use and a mark on the current one. The user can end one, or all, which includes the current one.
27. An ended session stops working on the next request, without waiting for the 15 minutes of the JWT. The same holds for a removed member or a changed role.
28. A session ends after 30 days without use. Each use renews it.
29. The Phase 0 development actor is gone: `inject_dev_actor`, `DEV_WORKSPACE_ID` and `DEV_USER_ID` appear nowhere in code, `.env.example` or Compose. The `Actor` comes from the session, with permissions read from the current role.

### Password, e-mail and phone changes

30. Changing the password requires the current one and ends all other sessions.
31. Password recovery goes only by e-mail, never by phone, with a single-use link valid for 90 minutes; only the hash of its token is stored. Opening the link does not use it up. The request returns the same answer for known and unknown e-mails, and an expired, used or invalid link returns one single error.
32. Resetting the password ends all sessions and does not sign the user in. With 2FA on, the next sign-in still asks for the code.
33. Changing the e-mail or phone requires the password and a code sent to the new one. The old one stays valid until then, and a notice goes to the old e-mail (for a phone change, to the current e-mail).

### 2FA

34. 2FA is optional. Turning it on starts with the password, and the API creates the secret only after the password is right. It is on only after a valid TOTP code; abandoning the setup leaves it off, and the next attempt gets a new secret.
35. Turning it on shows 10 recovery codes once. Each works once, and only their hashes are stored. Status and sign-in with a recovery code return how many remain.
36. The TOTP secret is encrypted in the database, with a key from the environment. It is returned only during setup and never sent to an external service, including for the QR code.
37. With 2FA on, a correct password alone gives no session: it opens a second step valid for 10 minutes. The same TOTP code is not accepted twice.
38. Turning it off requires the password and a TOTP or recovery code. There is no self-service for someone who lost both: the screen points to support, and `docs/ops/` has the manual procedure.

### Workspace, members and roles

39. A verified user without a workspace is taken to `/criar-conta`. Business routes return 403 with code `workspace_required` until a workspace exists.
40. Creating a workspace requires the holder's CPF or CNPJ with valid check digits, and the creator becomes `owner`. The CNPJ is accepted in the numeric and in the alphanumeric format, with or without mask and in lower case, and stored normalized. Test cases: `12ABC34501DE35`, `00000000E08G12`, `12345678000A08` and `62658737000153` pass; repeated digits such as `00000000000000` fail.
41. The holder's document is unique across workspaces, also under two simultaneous requests. A repeated one returns 422 on the field with "Não foi possível usar este documento. Fale com o suporte.", without saying why. Repeating the request after creating the workspace returns that workspace, not an error.
42. The roles are `owner`, `admin`, `broker`, `finance` and `assistant`. A test covers each role against each permission in the matrix below.
43. Finance access is its own permission, not implied by any other. Only the owner can grant it to an `admin` or `broker`, member by member. It is stored now and used from Phase 3.
44. An invitation is tied to one e-mail and one role, or to no role, when it is only for the person to create an account of their own (nobody joins the inviting account with it). It lasts 7 days, works once, can be cancelled, and stores only the hash of its token. Resending cancels the previous link. Only an account with that verified e-mail can accept it, by an explicit action. The invited person verifies e-mail and phone like anyone else.
45. The inviter never learns whether the invited e-mail already has an account. Until T4 of `accounts-and-team.md`, each person belongs to one workspace, and someone who already has one is told so only when accepting. **From T4 on, a person may belong to several workspaces, once in each,** and the inviter does not learn that either (`accounts-and-team.md`, criterion 8; decision of 2026-12-23).
46. There is exactly one `owner` per workspace, who cannot be removed, demoted or invited as such. No one can give a role above their own.

| Permission | owner | admin | broker | finance | assistant |
|---|---|---|---|---|---|
| `workspace:write` | yes | yes | no | no | no |
| `member:write` (invite, change role, remove) | yes | yes, except the owner | no | no | no |
| `member:read` (e-mails only with `member:write`) | yes | yes | yes | yes | yes |
| `audit:read` | yes | yes | no | no | no |
| `billing:read` | yes | yes | no | no | no |
| `finance:access` | yes | if granted | if granted | yes | no |

### Broker profile

47. The profile has the fields listed in brief section 5, except birth date, saved step by step. Leaving and returning keeps what was saved. It belongs to the person, not the workspace: only that person reads the private part. For the owner, the CPF starts filled with the workspace holder's CPF; a CNPJ is not copied.
48. The profile shows which of the five items required to publish are missing: document, CRECI, photo, address and area of activity. The CRECI counts only with status Ativo and a type other than Estagiário. A test covers every type and status. No missing item blocks the rest of the CRM.
49. Bank data and the Pix key are encrypted in the database. Documents, bank data and the Pix key are masked by default; revealing one writes an audit record.
50. Public data (professional name, photo, CRECI number, state, type and status, presentation, area of activity, specialties and languages) and private data come from separate response types. A test proves the public one carries no private field.
51. The form says what each sensitive field is for.
52. Photo and CRECI card are JPG, PNG or WebP up to 10 MB and go to the private bucket. The type is checked by content, not by extension; a wrong type (HEIC included) or a larger file returns 422. They are read only through short-lived signed URLs, which open in the browser under Compose.

### Billing

53. Every new workspace gets exactly one subscription to Gratuito, even if `workspace.created` is delivered twice.
54. A usage record is counted once per source event, tested with invented events. The period is the calendar month in `America/Sao_Paulo`. Published properties and received leads show zero until their sources exist (Phases 6 and 9). While the subscription is not ready, the API says so instead of failing.
55. `/configuracoes/plano` shows the plan name and usage, with no price and no payment option.
56. No module other than `billing` contains a plan name or price.

### Isolation, audit and quality

57. Postgres tests prove that workspace A cannot list, read, change or remove workspace B's members, invitations, profiles, files, subscription or usage: 404 by id, absent from lists.
58. A user cannot see or end another user's session, not even within the same workspace (404).
59. Every change made inside a workspace writes an audit record with actor, time, channel and what changed. Auditing starts at workspace creation, because a record needs a `workspace_id`. **From T3.1 of `accounts-and-team.md` on, the events of the person** (sign-in, sessions, password, 2FA, contact data and profile) go to a record that only that person sees, no longer to the audit of the workspace (its criterion 14; decision of 2026-12-23). Sensitive values are handled as in criterion 74.
60. No log contains name, e-mail, phone, document, code or token. A test runs the full sign-up and inspects the captured logs.
61. With `APP_ENV=production` the API refuses to start with a fake or development gateway for e-mail or WhatsApp, or without the required keys, support e-mail and alert e-mail.
62. Responses carry the security headers and a CSP with a nonce per request and no `'unsafe-inline'` in `script-src`, as in `docs/ops/pre-deploy-checklist.md`, and the CSP allows images from the bucket origin.
63. Every screen has loading, empty (where there is a list) and error states, works at 360 px and by keyboard, and has no axe violations at 360 px and 1280 px. Code fields accept pasting the whole code.
64. A Playwright flow covers: sign-up, both codes, workspace, profile step, 2FA on, sign-out and sign-in with TOTP.
65. `make check` passes and `security-qa` has no blocking finding.

### Added from the design and security reviews

66. Codes that cannot be used return 422 on the `code` field with distinct error codes: `code_invalid`, `code_expired` and `code_blocked` (too many attempts). Every 429 carries `Retry-After` in seconds, and tells apart a temporary limit (`rate_limited`), the daily limit (`daily_limit_reached`) and the spending ceiling (`sending_unavailable`).
67. The verification step has a read endpoint with, for each channel, its state, address, code expiry and when a resend is allowed. The screen and its countdowns survive a reload using only this answer.
68. For an e-mail that already has a login, the whole verification step behaves like a new one: states, wrong, expired and blocked codes, resend, limits and times. A test runs both flows side by side and compares status, code and body, ignoring only ids and timestamps.
69. If a send fails during sign-up, the sign-up still goes on to the verification step, with that channel marked as failed and free to resend.
70. "Usar outro número" replaces the phone at any moment before it is confirmed, including after "already in use". The confirmed e-mail stays confirmed, the old phone code dies, and the new number follows the same validation and limits.
71. A WhatsApp send accepted by the provider is reported as sent, never as delivered, in the API and on screen. The user can ask for another code after 60 s.
72. A wrong current password returns 422 with `field: "current_password"`, never 401, and does not end the session. When turning 2FA off, the error does not say which of the two was wrong.
73. An invitation survives sign-up: a person who opens the link, signs up and confirms both channels in the same browser returns to that invitation, still to be accepted. The same holds for signing in, with or without 2FA.
74. Sensitive values are masked before they enter audit `changes`, so neither `kernel.outbox` nor `audit.records` ever holds them. Passwords, codes, tokens and secrets are left out entirely; CPF, CNPJ, bank data and Pix keys are masked; other private profile fields record only that they changed. A test looks for the original values in both tables.
75. `clippy.toml` disallows `time::OffsetDateTime::now_utc`. Only `shared_kernel::clock` may call it, and `cargo clippy --workspace --all-targets -- -D warnings` fails if any other code does, tests included.
76. The WhatsApp mode comes from configuration. `cloud_api` sends an approved template; `baileys` sends plain text. Each has a test of the exact request against a local HTTP server, including refusal and timeout. The domain and the screens do not know which one is in use.
77. Two sessions editing the same profile step: the second save returns 409 and overwrites nothing.

## Out of scope

- Affiliate access and `/afiliado` (Phase 4.1); OAuth, personal tokens and connections (Phase 5); extension pairing (Phase 7).
- CRECI verification and the platform admin area (Phase 9). In this phase the CRECI is self-declared.
- Payment, invoices, prices and changing plans. The "does this fit the plan?" port, which arrives with its first caller (Phase 6).
- Sending SMS. WhatsApp for anything but the verification code. Phone as 2FA or recovery.
- Sign-in with Google or others, passkeys, "remember this device". Not in the brief.
- Deleting a workspace, transferring ownership. One person in several workspaces: now in `accounts-and-team.md`. Exporting or deleting a user's data is done by hand until a later phase.
- Generating new recovery codes without turning 2FA off and on. HEIC images.
- Production deploy, which only Luan does.

## External providers

| Need | Development and tests | Production |
|---|---|---|
| E-mail | in-memory fake; Mailpit in Compose | Resend |
| WhatsApp | in-memory fake; in Compose the message lands in Mailpit, so QA can read the code | Evolution API, in `cloud_api` or `baileys` mode |
| SMS | in-memory fake | none |

- **Evolution API**, per its documentation: `POST /message/sendTemplate/{instance}` (`number`, `name`, `language`, `components`) and `POST /message/sendText/{instance}` (`number`, `text`), with the `apikey` header. **[confirmar in the installed version]**: the components of an authentication template, and the answer for a number without WhatsApp in each mode.
- Evolution API is one more service to host, with its own database. It must not store message content, or the plain code would sit there **[confirmar the setting]**.
- `baileys` is unofficial and Meta can ban the number. `cloud_api` needs Meta business verification and an approved template, for which the research suggests reserving 3 to 4 weeks: start early.
- Resend's free plan stops at 100 e-mails per day (research, section 4).
- Luan supplies before the deploy: Resend key and sender domain, Evolution API number and mode, support e-mail, alert e-mail and the final legal texts. None of them goes into the repository.
- The disposable-domain and common-password lists are files in the repository, with source and licence noted.

## Tasks

One git worktree and one branch per task (`phase-1/<task>`), at most one day each. `auth/` means `backend/crates/auth/`. "Area" means the folders of that subject inside each layer (`usecases/<area>`, entities, repositories, `infra/database`, `infra/http/<area>`), plus its own migration.

### Backend

| Task | Owns | Touches | Delivers (criteria) | Depends on |
|---|---|---|---|---|
| **K1** Kernel | `shared_kernel` | `crates/shared_kernel`, `backend/clippy.toml`, tests in `crates/audit`, `docs/conventions/errors.md` | error codes, `Retry-After`, audit masking, clock rule (66, 74, 75) | none |
| **B1** Billing | `billing` | `crates/billing`, `app/src/dispatcher.rs` (more than one consumer) | plan, subscription, usage (53, 54, 56) | none |
| **A0** Auth base | `auth` | all of `auth/`, wiring in `app/src/{http,config,main}.rs`, `.env.example` | crate; `users`, `workspaces`, `members` and limits tables; gateway traits and fakes; password, HMAC, encryption, e-mail, phone and CPF/CNPJ rules; permission matrix; client IP (2, 7, 10, 14, 16, 40 validation, 42, 43) | K1 |
| **A1** Sign-up | `auth`: `sign_up` | that area | sign-up, codes, resend, ceiling (1, 3–6, 8, 9, 11–13, 15, 17, 67–71) | A0 |
| **A2** Sessions | `auth`: `session` | that area, plus the auth middleware | sign-in, JWT, refresh, CSRF, sessions, signed-in user endpoint (18–22, 24–28, 58) | A0 |
| **A3** Workspace | `auth`: `workspace`, `member`, `invitation` | those areas | creation, `workspace.created`, members, invitations (39–41, 44–46, 73) | A0 |
| **A4** Profile | `auth`: `profile` | that area, `Storage` wiring in `app`, S3 variables in Compose | profile and files (47–52, 77) | A0 |
| **G1** Gateways | `auth/src/infra/gateways` | that folder, gateway variables in `app/src/config.rs` and Compose, `docs/ops` | Resend, Evolution API, Mailpit (76) | A0 |
| **A5** 2FA | `auth`: `two_factor` | that area, sign-in use case in `session` | setup, second step, recovery codes (34–38, 72) | A2 |
| **A6** Password | `auth`: `password` | that area | recovery and change (30–32, 72) | A2 |
| **A7** Contact change | `auth`: `contact_change` | that area | e-mail and phone change (33, 72) | A1, A2 |
| **I1** Integration | `app`, `deploy` | `app/src`, `deploy/`, `.env.example`, `frontend/proxy.ts` for the nonce, `docs/ops` | dev actor removed, production start checks, headers and CSP (29, 60–62) | A2, A4, G1, F0 |

### Frontend

| Task | Owns | Touches | Delivers (criteria) | Depends on |
|---|---|---|---|---|
| **F0** Shared | `components/shared`, `components/ui` | those, `app/` route groups (with and without the shell), `/termos`, `/privacidade` | access layout, fields, dialogs, legal pages (63) | none |
| **F1** Sign-up | `features/sign-up` | its folder and routes | sign-up and verification (1–9, 66–71) | F0, A1 |
| **F2** Session | `features/session` | its folder and routes, `lib/api`, app shell, Configurações list | sign-in, one refresh across tabs, route guard, sign-out (18, 23, 25) | F0, A2 |
| **F3** Recovery and second step | `features/recovery`, `features/second-step` | their folders and routes | (31, 32, 37) | F2, A5, A6 |
| **F4** Security | `features/security` | its folder and route | password, contact, 2FA, sessions (26, 30, 33–38, 72) | F0, A2, A5, A6, A7 |
| **F5** Workspace | `features/workspace` | its folder and routes | creation, members, invitation (39–46, 73) | F0, A3 |
| **F6** Profile | `features/profile` | its folder and route | profile in steps (47–52, 77) | F0, A4 |
| **F7** Plan | `features/billing` | its folder and route | plan and usage (55) | F0, B1 |

### Checks

| Task | Who | Delivers | Depends on |
|---|---|---|---|
| **Q** | `backend-qa` or `frontend-qa`, in the task's own branch | its criteria checked and missing tests written, always including isolation (57) and audit (59) | each task |
| **S** | `security-qa`, read-only | review of every backend PR and of F2; final pass (65) | each PR; all |
| **E1** | `frontend-qa` · `frontend/e2e` | the full flow against Compose, reading the codes from Mailpit (60, 63, 64) | all |

### What can run at the same time

1. **K1, B1, F0.**
2. **A0**, once K1 is merged. F7 can start once B1 and F0 are merged.
3. **A1, A2, A3, A4, G1**, once A0 is merged.
4. **A5, A6** after A2; **A7** after A1 and A2; **I1** after A2, A4 and G1. F1, F2, F5 and F6 as soon as their backend is merged.
5. **F3, F4**, then **E1** and the final **S**.

Longest chain: K1 → A0 → A2 → A5 → F4 → E1. A delay in A0 delays everything after it.

### Rules for the worktrees

- **One Postgres per worktree**, on its own port, set in that worktree's `.env`. `#[sqlx::test]` names each database after the test path, so two worktrees on the same server drop each other's databases.
- **One `make dev` at a time.** Container and volume names in `deploy/compose.dev.yml` are fixed.
- **Shared files** (`mod.rs`, `lib.rs`, `Cargo.toml`, `backend/Dockerfile`, `app` wiring): add only your own lines. Whoever merges second rebases.
- **Generated files** (`Cargo.lock`, `openapi.json`, `schema.d.ts`): never merge by hand; regenerate after the rebase.
- **Migrations:** a new file per task, with a unique timestamp. Never edit one already merged, nor change another area's table without its owner.
- **`auth` areas do not import each other.** What two of them need belongs to A0. Exceptions: A5 changes the sign-in of A2, and A7 uses the codes of A1.
- Tests build the `Actor` or signed-in user directly, so A3 and A4 do not wait for A2.
- A new dependency needs a written reason in the PR.

## Open question for Luan

Does not block any task.

1. **How long do we keep a sign-up that was never finished?** It holds name, e-mail and phone. *Recommendation:* delete it after 7 days. Until the answer, nothing is deleted.

## Addendum (2026-12-21, Luan)

78. Sign-up shows an optional, unchecked checkbox "Quero receber novidades e ofertas do Imobflix". When checked, the account stores the consent with timestamp and the version of the text; the user can revoke it in Configurações → Segurança (or the profile). Unfinished sign-ups are never deleted. Owner: A1 (backend) and F1 (frontend).
