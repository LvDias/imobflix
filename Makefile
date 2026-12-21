-include .env
export DATABASE_URL

COMPOSE := docker compose --env-file .env -f deploy/compose.dev.yml

E2E_PORT ?= 3200

.PHONY: dev down check check-backend check-frontend openapi e2e e2e-run clean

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
	PORT=$(E2E_PORT) HOSTNAME=127.0.0.1 node .next/standalone/server.js & pid=$$!; \
	trap 'kill $$pid 2>/dev/null || true' EXIT; \
	tries=0; until curl -fs -o /dev/null http://localhost:$(E2E_PORT)/; do \
		kill -0 $$pid; tries=$$((tries + 1)); [ $$tries -lt 60 ]; sleep 0.5; \
	done; \
	env -u CI E2E_PORT=$(E2E_PORT) pnpm test:e2e --reporter=line

clean:
	$(COMPOSE) down -v
	rm -rf backend/target
