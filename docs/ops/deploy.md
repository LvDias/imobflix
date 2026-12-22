# Production deploy

For Luan. Agents never deploy. The stack is `deploy/compose.prod.yml`, run as a **Compose service in EasyPanel**. Finish `pre-deploy-checklist.md` first.

```
browser ── EasyPanel (TLS) ─┬─ app.example.com ───── caddy ─┬─ /api/*  → api
                            │                               └─ the rest → web
                            └─ files.example.com ─── caddy ─── GET /imobflix-private/* → rustfs
api → postgres, rustfs: private network. api ⇄ evolution: another private network
```

Caddy (`deploy/Caddyfile`) routes and sets the security headers; the page CSP comes from `frontend/proxy.ts`. Never point a domain straight at `api`, `web` or `rustfs`: RustFS answers its administration API on the same port as the files.

## 1. Before the first deploy

1. DNS: `app.` and `files.` point to the server. They must be different hosts.
2. HSTS covers every subdomain of the site's host for a year. Use a host whose subdomains are all https.
3. Resend domain verified, and the WhatsApp number or Meta template ready (`gateways.md`).
4. The API still connects to Postgres as a superuser, and runs the migrations with the same user. The checklist asks for a separate role before real users; it needs a backend change first.
5. The network `10.231.77.0/24` is free on the server (`ip route`). If not, change the subnet, Caddy's address and `TRUSTED_PROXIES` together in the Compose file.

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
| `POSTGRES_PASSWORD`, `EVOLUTION_POSTGRES_PASSWORD` | secrets; only letters and digits, because they go inside a URL |
| `RUSTFS_ACCESS_KEY` | a name of your choice, not the development one |
| `RUSTFS_SECRET_KEY` | secret |
| `AUTH_HMAC_KEY`, `AUTH_ENCRYPTION_KEY`, `AUTH_JWT_KEY` | three different secrets |
| `RESEND_API_KEY`, `EMAIL_FROM` | see `gateways.md` |
| `ALERT_EMAIL` | who receives the spending alert |
| `NEXT_PUBLIC_SUPPORT_EMAIL` | support address shown on screen; read when the image is built |
| `WHATSAPP_GATEWAY` | `cloud_api` or `baileys` |
| `EVOLUTION_GLOBAL_API_KEY`, `EVOLUTION_META_WEBHOOK_TOKEN`, `EVOLUTION_WEBHOOK_KEY` | three different secrets |
| `EVOLUTION_INSTANCE` | `otp-cloud` or `otp-baileys` |
| `EVOLUTION_API_KEY` | `cloud_api`: the permanent Meta token. `baileys`: another secret |
| `EVOLUTION_PUBLIC_URL` | only for `cloud_api`: `https://evolution.example.com` |

Domains:

| Host | Service | Port |
|---|---|---|
| `app.example.com` | `caddy` | 80 |
| `files.example.com` | `caddy` | 9000 |
| `evolution.example.com`, path `/webhook/meta` only | `evolution` | 8080 (only for `cloud_api`; Meta calls it) |

No other service gets a domain, and nothing publishes a port.

## 3. Deploy and create the WhatsApp instance

Press **Deploy**. The API runs the migrations when it starts, and refuses to start if a variable is missing or invalid: the reason is in its log, without the value.

Then create the Evolution instance once. On the server, save the body of section 1.4 of `docs/product/research/phase-1-evolution-resend.md` as `instance.json`, run this and delete the file, which holds two keys:

```
docker exec -i <evolution container> sh -c 'wget -q -O - --header "apikey: $AUTHENTICATION_API_KEY" --header "Content-Type: application/json" --post-data "$(cat)" http://localhost:8080/instance/create' < instance.json
```

In the body:

- `instanceName` is `EVOLUTION_INSTANCE` and `token` is `EVOLUTION_API_KEY`;
- `webhook.url` is `http://api:8080/api/webhooks/evolution` and `webhook.headers.jwt_key` is `EVOLUTION_WEBHOOK_KEY`.

For `baileys`, open the value of `qrcode.base64` in the answer as an address in the browser and scan it with the sending phone.

## 4. Check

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
4. Make a real sign-up: both codes arrive. Upload a profile photo and see it on the screen.
5. **The API sees real visitor addresses.** The IP limits depend on it. EasyPanel must send `X-Forwarded-For` with the visitor's address. Temporarily run `docker exec <postgres container> psql -U imobflix -c "SELECT count(*) FROM auth.rate_limits"` before and after a wrong sign-in with the same e-mail from two networks (home and mobile data): the second attempt must add a row. If it does not, everybody shares one limit: stop and fix the proxy.

## 5. Update

1. Read the PRs since the last deploy for new variables and migrations.
2. Back up (section 7).
3. Press **Deploy**. The site is unavailable for a moment while the containers change.
4. Repeat checks 1 to 3.

## 6. Go back

Choose the previous commit as the Git ref and press **Deploy**. Migrations are not undone: if the previous version does not start on the new schema, restore the backup from before the update, which **loses what was written since**.

## 7. Backup

Daily, copied off the server, and tested by restoring it once before real users:

```
docker exec <postgres container> pg_dump -U imobflix -Fc imobflix > imobflix.dump
docker run --rm -v <project>_rustfs-data:/data:ro postgres:18.7 tar cz -C /data . > rustfs.tgz
```

`docker volume ls` shows the exact volume name. The files hold personal data: encrypt them before they leave the server.

To restore the files, extract the archive into an empty volume with RustFS stopped. To restore the database into an empty one: `docker exec -i <postgres container> pg_restore -U imobflix -d imobflix --clean --if-exists < imobflix.dump`.

**Destroying the Compose service in EasyPanel removes its files.** Back up first.

## Decisions behind this setup

- **`/api/webhooks/*` is 404 on the public site.** Evolution runs in the same Compose project and calls `http://api:8080` directly, so the webhook works without being public. It also checks a JWT.
- **Caddy replaces `X-Forwarded-For`** with the address EasyPanel reports, and the API trusts only Caddy. Caddy believes that header from any private address, so another container on the EasyPanel network could forge one: run nothing untrusted on this server. Evolution is on a separate network and cannot reach Caddy, Postgres or RustFS through ours. Once you know the address of EasyPanel's proxy, put it in `trusted_proxies` instead of `private_ranges`.
- **Caddy waits 60 s for the API.** A sign-up can take about 46 s, when both providers are slow. A proxy in front with a shorter limit would break it.
