# Pre-deploy checklist

Steps and variables: `deploy.md`.

Items that must be done before the first production deploy. From security reviews; remove an item only when it is done and verified.

- [ ] Production env sets `APP_ENV=production` explicitly: only `development` relaxes the startup checks (security-qa Phase 0, finding 1).
- [x] Separate Postgres role for migrations; the app role cannot update or delete `audit.records` (finding 6). Done in I1c, with tests; confirm on the server with `deploy.md`, check 4.
- [x] The API uses its own RustFS key, limited to the bucket, instead of the root key (security-qa I1b). Done in I1c.
- [x] Containers run with a read-only disk, no capabilities and `no-new-privileges`; exceptions in `deploy.md`. Done in I1c.
- [x] Backup and restore procedure written and executed once on a local stack with the same images, on 22/12/2026, with invented data (`backup.md`). Done in I1c.
- [ ] RustFS root key and API key are both non-default and different. The production Compose already turns the console off and blocks public access.
- [ ] **Before the first real customer:** `deploy/backup.sh` running every day on the server and sending to a storage outside it, one copy of the night seen in the list, one real copy restored on another machine, the key proven unable to delete for good ("Prove the key"), and the warning e-mail tested, with the Monday check in the calendar (`backup.md`).
- [ ] How long to keep the backups decided by Luan with the lawyer, and written in `KEEP_DAYS` ("How long to keep the copies", in `backup.md`; the proposal is 30 days in total, `KEEP_DAYS=16`).
- [ ] `SHOW log_error_verbosity` answers `terse` (`deploy.md`, check 4). The Compose files set it; a managed Postgres needs it set in its panel. Without it the log keeps the CPF, e-mail or phone of a refused registration (LGPD, criterion 60).
- [ ] `files.` answers 404 for everything but reads of the bucket (`deploy.md`, check 3): the RustFS administration API must never be public (security-qa I1b).
- [ ] Transactional e-mail provider chosen with Luan's GO; SPF, DKIM and DMARC set.
- [ ] Sensitive values (CPF, RG, bank data) are masked before they enter audit `changes` (finding 6, applies from Phase 1).
- [ ] (Not blocking, Luan 2026-12-22) Legal basis for the international transfer to Resend (US storage, 30-day content retention, no ANPD standard clauses) confirmed by a lawyer (LGPD art. 33) before real users.
- [ ] Evolution API: instance created with its own key and the private webhook address (`deploy.md`, section 3); its licence notice kept in `gateways.md`; in `baileys` mode, a number that can be lost and a check that its database keeps no message text. The production Compose already sets the variables of section 1.2 of docs/product/research/phase-1-evolution-resend.md.
- [ ] **Before the first real customer,** because these functions come on by themselves: the legal basis of what a customer looks for (`../product/property-match.md`, criterion 16), what the export says about who referred a customer (`../product/referral-and-reviews.md`, criterion 16), the legal reading of "Nova tabela", "Simular parcelas" and the templates of contracts, the owner's reading of the texts marked †, and a try in Safari on a real device. One that is not ready is turned off with `false`.
- [ ] Nothing in EasyPanel was copied from `.env.example`: it is of development, and has keys that production refuses.
- [ ] `AUTH_HMAC_KEY`, `AUTH_ENCRYPTION_KEY` and `AUTH_JWT_KEY` generated with `openssl rand -hex 32`, different from each other and from `.env.example`, stored outside the repo (security-qa A0 #2, A2). Changing `AUTH_JWT_KEY`: `access-token-keys.md`.
- [ ] **Required before the first real customer:** the API sees the real visitor address behind EasyPanel (`deploy.md`, check 6), checked again after every update of EasyPanel; `TRUSTED_PROXIES` stays only Caddy, and `EASYPANEL_PROXY` is decided (`deploy.md`, section 5).
- [ ] `WEB_URL` is the public https address of the site, without a final slash: links in e-mails use it, and it turns on `upgrade-insecure-requests`.
- [ ] `S3_PUBLIC_ENDPOINT` is https, without a final slash, on a different host from the site: signed links and the CSP `img-src` use it.
- [ ] `ALERT_EMAIL` and `NEXT_PUBLIC_SUPPORT_EMAIL` are real mailboxes that somebody reads: the API refuses to start without them.
- [ ] Every subdomain of the site's host is https: HSTS is sent with `includeSubDomains`.
- [ ] Real e-mail and WhatsApp gateways configured; the API refuses in-memory gateways outside development (security-qa A0 #1).
- [ ] **Before the first real customer:** the warning that the site is down is on, one run started by itself, and its e-mail arrived (`site-watch.md`). The other alerts come from the server, and say nothing when it is off.
- [x] Alert when the oldest pending outbox event of a type that has a consumer is older than 1 hour (K2): the API sends it to `ALERT_EMAIL`, also every day while one that gave up was not delivered; `gateways.md` says how to put it back.
- [ ] (Not blocking, Luan 2026-12-22) Confirmed by a lawyer later: the LGPD legal basis and consent text for leads (Phase 2 A16), and the 5-year retention before anonymizing a contact in a closed deal, Lei 9.613/98 and COFECI (Phase 2 A17).
- [ ] No access log of the proxies in front of the API or of the API itself keeps the query string: `GET /api/contacts?text=` carries a name, e-mail or phone (security-qa Phase 2 C1). Caddy and the API log no requests today; check EasyPanel's proxy too.
