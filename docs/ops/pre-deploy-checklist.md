# Pre-deploy checklist

Items that must be done before the first production deploy. From security reviews; remove an item only when it is done and verified.

- [ ] Production env sets `APP_ENV=production` explicitly: only `development` relaxes the startup checks (security-qa Phase 0, finding 1).
- [ ] Separate Postgres role for migrations; the app role has `REVOKE UPDATE, DELETE ON audit.records` (finding 6).
- [ ] RustFS: `RUSTFS_CONSOLE_ENABLE=false`, non-default credentials, private bucket with public access block, daily off-site backup.
- [ ] Request timeout, body size limit and security headers (CSP, HSTS, nosniff) at the proxy.
- [ ] Transactional e-mail provider chosen with Luan's GO; SPF, DKIM and DMARC set.
- [ ] CSP with per-request nonce (`script-src 'self' 'nonce-…' 'strict-dynamic'`, no `'unsafe-inline'`) once Phase 1 makes pages dynamic; nonce passed to the theme provider; `upgrade-insecure-requests`; `Strict-Transport-Security: max-age=31536000; includeSubDomains`; bucket origin in `img-src`/`connect-src` when signed URLs are shown; `/api/*` gets `default-src 'none'; frame-ancestors 'none'` (security-qa Phase 0 part 2, finding 1).
- [ ] Every production image pinned by digest (node, postgres, rustfs, caddy, mailpit if used) (finding 2).
- [ ] Production Compose: only Caddy publishes ports; api and web run with `no-new-privileges`, `cap_drop: [ALL]`, `read_only` (finding 4).
- [ ] Review compression of `/api/*` responses for BREACH once CSRF tokens or secrets appear in responses (finding 5).
- [ ] Sensitive values (CPF, RG, bank data) are masked before they enter audit `changes` (finding 6, applies from Phase 1).
- [ ] Legal basis for the international transfer to Resend (US storage, 30-day content retention, no ANPD standard clauses) confirmed by a lawyer (LGPD art. 33) before real users.
- [ ] Evolution API configured per docs/product/research/phase-1-evolution-resend.md section 1.2 (own API key, no instance key in webhooks, reduced logs, current Graph version, message storage off); Baileys mode only with a number that can be lost.
- [ ] `AUTH_HMAC_KEY` and `AUTH_ENCRYPTION_KEY` generated with `openssl rand -hex 32`, different from each other and from `.env.example`, stored outside the repo (security-qa A0 #2).
- [ ] `AUTH_JWT_KEY` generated with `openssl rand -hex 32`, different from the other `AUTH_*` keys and from `.env.example`, stored outside the repo. Changing it: `docs/ops/access-token-keys.md`.
- [ ] `NEXT_PUBLIC_SUPPORT_EMAIL` and `ALERT_EMAIL` are real mailboxes somebody reads: the API refuses to start without them.
- [ ] `S3_PUBLIC_ENDPOINT` is the public https address of the bucket, on another host than `WEB_URL`, without a final slash.
- [ ] `TRUSTED_PROXIES` lists only the production proxy, and that proxy replaces (does not append to) `X-Forwarded-For`.
- [ ] `WEB_URL` is the public https address of the site, without a final slash: links in e-mails use it.
- [ ] Real e-mail and WhatsApp gateways configured; the API refuses in-memory gateways outside development (security-qa A0 #1).
