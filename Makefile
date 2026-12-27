-include .env
export DATABASE_URL

COMPOSE := docker compose --env-file .env -f deploy/compose.dev.yml

E2E_PORT ?= 3200
E2E_STACK_PORT ?= 3400
E2E_BUILD ?= --build

.PHONY: dev down check check-backend check-frontend openapi e2e e2e-run e2e-stack e2e-stack-up e2e-stack-run e2e-stack-down clean

dev:
	$(COMPOSE) up -d --build --wait

down:
	$(COMPOSE) down

check: check-backend check-frontend

check-backend:
	@if [ ! -f backend/Cargo.toml ]; then echo "backend/ missing, skipping"; exit 0; fi; \
	set -ex; cd backend; \
	cargo fmt --all --check; \
	cargo clippy --workspace --all-targets -- -D warnings; \
	cargo test --workspace; \
	cargo deny check

check-frontend:
	@if [ ! -f frontend/package.json ]; then echo "frontend/ missing, skipping"; exit 0; fi; \
	set -ex; cd frontend; \
	pnpm lint; \
	pnpm typecheck; \
	pnpm test; \
	pnpm build; \
	pnpm audit --prod

openapi:
	cd backend && cargo run -q -p app -- openapi > target/openapi.json && mv target/openapi.json ../frontend/openapi.json
	@if [ ! -f frontend/package.json ]; then echo "frontend/package.json missing, skipping types"; exit 0; fi; \
	set -ex; cd frontend; \
	pnpm run --if-present gen:api

e2e:
	cd frontend && E2E_FIXTURES=1 pnpm build && pnpm exec playwright install chromium
	$(MAKE) e2e-run

e2e-run:
	@set -e; cd frontend; \
	if curl -s -o /dev/null http://localhost:$(E2E_PORT)/; then echo "port $(E2E_PORT) is in use, set E2E_PORT" >&2; exit 1; fi; \
	cp -R .next/static .next/standalone/.next/; \
	cp -R public .next/standalone/; \
	PORT=$(E2E_PORT) HOSTNAME=localhost API_INTERNAL_URL=http://localhost:$(E2E_PORT)/api-de-exemplo node .next/standalone/server.js & pid=$$!; \
	trap 'kill $$pid 2>/dev/null || true' EXIT; \
	tries=0; until curl -fs -o /dev/null http://localhost:$(E2E_PORT)/; do \
		kill -0 $$pid; tries=$$((tries + 1)); [ $$tries -lt 60 ]; sleep 0.5; \
	done; \
	env -u CI E2E_PORT=$(E2E_PORT) pnpm test:e2e --reporter=line $(E2E_ARGS)

# Eight ports from E2E_STACK_PORT on. Own project, volumes and network: it never touches `make dev`.
e2e-stack-%: export WEB_PORT := $(E2E_STACK_PORT)
e2e-stack-%: export API_PORT := $(shell expr $(E2E_STACK_PORT) + 1)
e2e-stack-%: export POSTGRES_PORT := $(shell expr $(E2E_STACK_PORT) + 2)
e2e-stack-%: export RUSTFS_PORT := $(shell expr $(E2E_STACK_PORT) + 3)
e2e-stack-%: export MAILPIT_SMTP_PORT := $(shell expr $(E2E_STACK_PORT) + 4)
e2e-stack-%: export MAILPIT_UI_PORT := $(shell expr $(E2E_STACK_PORT) + 5)
e2e-stack-%: export AGENCY_API_PORT := $(shell expr $(E2E_STACK_PORT) + 6)
e2e-stack-%: export LISTED_API_PORT := $(shell expr $(E2E_STACK_PORT) + 7)
# The departure of a broker and the properties of an agency are off in the site and on here. E2E_DEPARTURES=false, on both
# `up` and `run`, proves both off.
E2E_DEPARTURES ?= true
e2e-stack-%: export DEPARTURES_ENABLED := $(E2E_DEPARTURES)
e2e-stack-%: export DEPARTURE_PACKAGES_ENABLED := $(E2E_DEPARTURES)
e2e-stack-%: export AGENCY_PROPERTIES_ENABLED := $(E2E_DEPARTURES)
E2E_COMPOSE := docker compose --env-file .env.example -f deploy/compose.dev.yml -f deploy/compose.e2e.yml -f deploy/compose.e2e-agency.yml

e2e-stack:
	@trap '$(MAKE) e2e-stack-down' EXIT; $(MAKE) e2e-stack-up && $(MAKE) e2e-stack-run

e2e-stack-up:
	$(E2E_COMPOSE) up -d $(E2E_BUILD) --wait

e2e-stack-run:
	cd frontend && pnpm exec playwright install chromium && pnpm exec playwright test -c playwright.stack.config.ts $(E2E_STACK_ARGS)

e2e-stack-down:
	$(E2E_COMPOSE) down -v

clean:
	$(COMPOSE) down -v
	rm -rf backend/target
