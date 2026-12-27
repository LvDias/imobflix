# Local development

Needs Docker with Compose. `make check` also needs the Rust toolchain, `cargo-deny` and `pnpm`.

## Run

```
cp .env.example .env
make dev
```

`make dev` returns when every service is healthy. It builds the API and web images and starts everything (the first build takes a few minutes).

Open `http://localhost:3000`. Caddy (`deploy/Caddyfile`) answers there: `/api/*` goes to the API and everything else to the web app, the same layout as production (`deploy.md`). Check it with `curl http://localhost:3000/api/health`.

The web container runs the production build, so it does not reload on code changes: run `make dev` again to rebuild. For hot reload, keep the stack up and run `pnpm install` once, then `pnpm dev --port 3001` in `frontend/`; Next sends `/api/*` to `API_URL` (default `http://localhost:8080`).

E-mails and WhatsApp codes land in Mailpit, at `http://localhost:8025` (see `gateways.md`).

RustFS creates the private bucket `imobflix-private` on startup from `deploy/rustfs/bootstrap`. Its console is off.

`migrate` and `rustfs-key` run once and stop: the first applies the migrations, the second creates the API's bucket key. The API connects as `imobflix_app`, which cannot change the schema (`deploy.md`, "The database roles"). `DATABASE_URL` in `.env` is the superuser, which the tests need to create databases. To run the API outside Compose: `cargo run -p app -- migrate`, then `cargo run -p app`.

**Database created before these roles existed:** copy the new variables from `.env.example` to `.env`. `make dev` then stops at `migrate`: run `docker exec imobflix-postgres /docker-entrypoint-initdb.d/roles.sh` and `make dev` again. `make clean` also works, and deletes the data.

## Ports

All bind to `127.0.0.1`. If another project uses one, change the variable in `.env`.

| Service | Default | Variable |
|---|---|---|
| Caddy (web and `/api`) | 3000 | `WEB_PORT` |
| API | 8080 | `API_PORT` |
| Postgres | 5432 | `POSTGRES_PORT` |
| RustFS (S3) | 9000 | `RUSTFS_PORT` |
| Mailpit SMTP | 1025 | `MAILPIT_SMTP_PORT` |
| Mailpit UI | 8025 | `MAILPIT_UI_PORT` |

## Check

The backend tests use the Postgres in `DATABASE_URL`, so run `make dev` first. `make check` runs the backend checks, then the frontend ones. `make -j2 check` runs both at the same time. A missing `backend/Cargo.toml` or `frontend/package.json` is skipped with a message.

`make e2e` builds the web app, starts its standalone server and runs the Playwright tests against it. It needs no backend or `make dev`: the tests mock the API. It uses port 3200; for another one, run `make e2e E2E_PORT=3300`. It rebuilds `frontend/.next`, so do not run it while another server is using that folder.

`make e2e-stack` runs the specs of `frontend/e2e-stack` against the real stack: Caddy, web, API, Postgres, RustFS and Mailpit, with codes and links read from Mailpit. It builds the images, starts its own Compose project (`imobflix-e2e`, from `deploy/compose.e2e.yml`), and deletes it with its data at the end, so it can run beside `make dev`. It uses the eight ports from 3400 on; for others, `make e2e-stack E2E_STACK_PORT=3500`. While writing specs, run `make e2e-stack-up` once, `make e2e-stack-run` as often as needed, then `make e2e-stack-down`. Docker must be able to mount the repository folder (Colima mounts only the home folder). Agencies are off in this stack too. A second API, `api-agency`, has them on, to create one, and has the chat with Claude on for every account. A third, `api-listed`, has the chat only for the accounts that `openChatTo` lists, and starts again with each list. The catalogue between brokers is off too: only the Playwright project `catalogue` turns it on, by starting the three APIs again with its list, so it runs alone after the others, and not at all when one of them fails. For it alone, as GitHub does in a step of its own, also after a failure: `make e2e-stack-run E2E_STACK_ARGS='--project catalogue --no-deps'`. The departure of a broker and the properties of an agency, off in the site, are on in this stack: `make e2e-stack-up E2E_BUILD= E2E_DEPARTURES=false`, then `make e2e-stack-run E2E_DEPARTURES=false`, turn both off and run only the files that prove it, the ones that end in `-off`, as GitHub does at the end. No real key is used and no call reaches Anthropic: the key is an invented word, the address of the API points to the container itself, and the API of the web never takes an `ANTHROPIC_API_KEY` exported in the terminal.

The same suite runs on GitHub (`.github/workflows/e2e-stack.yml`) on every push to `main`, every night at 02:17 (Brasília) and on demand (`gh workflow run e2e-stack.yml`). It does not run on PRs. A newer run cancels the one in progress. When it fails, the run keeps the service logs, and the artifact `e2e-stack-traces` holds the traces for 7 days: open one with `pnpm exec playwright show-trace <trace.zip>`. The repository is public, so are the logs and traces: the stack must only ever use the values of `.env.example` and invented people.

## Stop and reset

- `make down` stops the containers and keeps the data.
- `make clean` **deletes the local database and files** (volumes `imobflix-postgres-data` and `imobflix-rustfs-data`) and `backend/target`. Run `make dev` to start again from empty.

Postgres reads its user, password and database name only when the volume is empty. After changing them in `.env`, run `make clean`.
