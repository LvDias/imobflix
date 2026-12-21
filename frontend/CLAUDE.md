# Frontend

Next.js (App Router) + TypeScript strict + Tailwind v4 + shadcn/ui. Rules: `docs/conventions/frontend.md`, tokens: `docs/product/design-system.md`, screens: `docs/product/screens/`.

| Path | What |
|---|---|
| `app/` | routes only |
| `features/<module>/{api,components}` | feature code; never import another feature |
| `components/ui` | shadcn components (only those listed in the design system) |
| `components/shared` | app shell, nav items, page header, empty/error states, pagination |
| `lib/brand.ts` | the only place with the brand name |
| `lib/api/` | `openapi-fetch` client; `schema.d.ts` is generated, never edit |
| `test/` | Vitest setup and the MSW server |
| `e2e/` | Playwright + axe |

Commands: `pnpm dev`, `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`, `pnpm test:e2e` (starts its own dev server on `E2E_PORT`, default 3100), `pnpm gen:api` (after `openapi.json` changes).

In development `/api/*` is rewritten to `API_URL` (default `http://localhost:8080`).

If you create `frontend/public/`, add a `COPY` for it in `frontend/Dockerfile` (standalone output does not include `public/`, so its files would 404 in the image).
