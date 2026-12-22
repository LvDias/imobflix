# Pre-deploy checklist

Steps and variables: `deploy.md`.

Items that must be done before the first production deploy. From security reviews; remove an item only when it is done and verified.

- [ ] Production env sets `APP_ENV=production` explicitly: only `development` relaxes the startup checks (security-qa Phase 0, finding 1).
- [ ] Separate Postgres role for migrations; the app role has `REVOKE UPDATE, DELETE ON audit.records` (finding 6). Needs a backend change: today the API runs the migrations with its own user, a superuser.
- [ ] RustFS: non-default credentials; daily off-site backup of the bucket and of Postgres, restored once as a test (`deploy.md`, section 7). The production Compose already turns the console off and blocks public access.
- [ ] The API uses its own RustFS key, limited to the bucket, instead of the root key (security-qa I1b).
- [ ] `files.` answers 404 for everything but reads of the bucket (`deploy.md`, check 3): the RustFS administration API must never be public (security-qa I1b).
- [ ] Transactional e-mail provider chosen with Luan's GO; SPF, DKIM and DMARC set.
- [ ] Sensitive values (CPF, RG, bank data) are masked before they enter audit `changes` (finding 6, applies from Phase 1).
- [ ] Legal basis for the international transfer to Resend (US storage, 30-day content retention, no ANPD standard clauses) confirmed by a lawyer (LGPD art. 33) before real users.
- [ ] Evolution API: instance created with its own key and the private webhook address (`deploy.md`, section 3); its licence notice kept in `gateways.md`; in `baileys` mode, a number that can be lost and a check that its database keeps no message text. The production Compose already sets the variables of section 1.2 of docs/product/research/phase-1-evolution-resend.md.
- [ ] `AUTH_HMAC_KEY`, `AUTH_ENCRYPTION_KEY` and `AUTH_JWT_KEY` generated with `openssl rand -hex 32`, different from each other and from `.env.example`, stored outside the repo (security-qa A0 #2, A2). Changing `AUTH_JWT_KEY`: `access-token-keys.md`.
- [ ] The API sees the real visitor address behind EasyPanel (`deploy.md`, check 5); `TRUSTED_PROXIES` stays only Caddy.
- [ ] `WEB_URL` is the public https address of the site, without a final slash: links in e-mails use it, and it turns on `upgrade-insecure-requests`.
- [ ] `S3_PUBLIC_ENDPOINT` is https, without a final slash, on a different host from the site: signed links and the CSP `img-src` use it.
- [ ] `ALERT_EMAIL` and `NEXT_PUBLIC_SUPPORT_EMAIL` are real mailboxes that somebody reads: the API refuses to start without them.
- [ ] Every subdomain of the site's host is https: HSTS is sent with `includeSubDomains`.
- [ ] Real e-mail and WhatsApp gateways configured; the API refuses in-memory gateways outside development (security-qa A0 #1).
