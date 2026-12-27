# Frontend

Next.js (App Router) + TypeScript strict + Tailwind v4 + shadcn/ui. Rules: `docs/conventions/frontend.md`, tokens: `docs/product/design-system.md`, screens: `docs/product/screens/`.

| Path | What |
|---|---|
| `app/` | routes only, in groups: `(app)` with the shell, `(access)` for signed-out forms, `(legal)` |
| `features/<module>/{api,components}` | feature code; never import another feature |
| `features/finance/shared` | base of the finance area: page frame, navigation, book and period, chart (`docs/conventions/frontend.md`, "Finance area") |
| `features/properties` | properties: list, record and how another feature adds a section to it (`docs/conventions/properties-frontend.md`) |
| `features/home` | frame of Início. Its blocks are listed, in order and with their permission, in `app/(app)/page.tsx`: a module adds one entry there |
| `features/dashboards` | the panels, up to ten for each person: ready cards, one reading for all, formulas over it (`docs/product/screens/dashboards.md`) |
| `components/ui` | shadcn components (only those listed in the design system) |
| `components/shared` | app shell, nav items, page header, empty/error states, pagination, form fields, sheets and dialogs, blocks of a record (`RecordSection`, `RecordBlock`, `Values`, `LoadMore`), `HomeBlock`, shared copy (`messages.ts`) |
| `lib/brand.ts` | the only place with the brand name |
| `lib/api/` | `openapi-fetch` client; `schema.d.ts` is generated, never edit. On a 401 it refreshes the session once across tabs and repeats the request. `ApiError(response, error)` has `status`, `retryAfter` (seconds) and `detail` (`code`, `field`, `message`) |
| `lib/api/send.ts` | how requests go out: refresh, session lock, the account of the page in `X-Workspace-Id` (set once, never read again), and the check that a write still belongs to the person who opened the page. Another person, a lost account or a session that ended drops the page; another active account stops it (`components/shared/person-watch.tsx`), so no screen handles `workspace_changed`. `sendWithProgress` is the same path for an upload that shows progress |
| `lib/formula/panel.ts` | the formulas of a dashboard: `toSaved` and `toTyped` for the field, `calculate` for the results of the whole panel. Exact fractions, never floating point, with a ceiling of steps. Give it the state of the last reading of each card, never an older number |
| `lib/formula/csv.ts` | the spreadsheets: of one card (`csvOf`) and of any table (`csvOfRows`), with `csvName` and `downloadCsv`. A text that a spreadsheet would run is neutralized, and a column with `isPerson` never leaves. `csvOfRows` has no `isPerson`: whoever calls it chooses the columns. Any other CSV written in the browser uses it |
| `lib/cities.ts` | the municipalities of Brazil and their search. 28 KB compressed: only with `import()`, when the person enters the field. The states are in `lib/states.ts` |
| `lib/session.ts` | `useCurrentUser`, `useAccountEntry` (where someone without a workspace goes), `switchAccount`, `signOut`, `signInPath` (notice and return page), `replaceDocument` (its second argument is a notice the next page shows as a toast) |
| `test/` | Vitest setup and the MSW server |
| `e2e/` | Playwright + axe |
| `e2e-stack/` | Playwright against the real Compose stack (`make e2e-stack`), no mocks |

Navigation by permission: an item of `nav-items.ts` with `permission` is hidden without it, and `PagePermission` in the `(app)` layout shows the 403 page for its address and everything below it. An item with `flag` does not exist, nor does its address, while that field of `/api/me` is false. `AppShell` takes `counters`, a number beside an item, drawn only for who can open it, and `help`, the entry of the chat in its three places.

Session: `features/session/components/session-guard.tsx` wraps every `(app)` page, so `useCurrentUser().data` is there and has a workspace. Whatever starts, ends or changes the session (sign-in, sign-out, creating or joining a workspace) navigates with `replaceDocument`, never the router: Next keeps hidden pages, typed passwords and cached data alive between routes.

`e2e/test.ts` exports a `test` signed in as the owner; import it instead of `@playwright/test`. For axe, call `expectAccessible` of `e2e/axe.ts`: it waits for the theme, fonts and transitions.

`proxy.ts` sets the page CSP with a nonce per request, so the root layout renders every page on request (`instant = false`). Never put a `<Suspense>` above `<html>`: React rebuilds the element and the theme class is lost. Next puts the nonce on its own scripts; an inline script of ours needs the `x-nonce` request header. A new external origin for images goes in that policy. `instrumentation-client.ts` turns off Zod's `eval` probe, which the policy would report on every form.

Commands: `pnpm dev`, `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`, `pnpm test:e2e` (starts its own dev server on `E2E_PORT`, default 3100), `pnpm gen:api` (after `openapi.json` changes).

`page.e2e.tsx` files are routes only when `E2E_FIXTURES` is set at build time (`make e2e` and CI do it). `/componentes` and `/financeiro/componentes` show the shared components for axe and keyboard tests.

`NEXT_PUBLIC_SUPPORT_EMAIL` is read at build time (a build argument in the `Dockerfile`), only by `components/shared/support-contact.tsx`. While empty, "suporte" is plain text.

In development `/api/*` is rewritten to `API_URL` (default `http://localhost:8080`).

`public/` has two files. `sw.js`, the service worker, only shows the reminders that arrive with the site closed: it never answers a request nor keeps a page. `licencas.txt` has the licences of the code of others that the site sends: generated, never edit. After a change in the dependencies, `pnpm gen:notices` (`docs/conventions/frontend.md`, "Licences of others"). The standalone output does not include `public/`: `Dockerfile` and `make e2e-run` copy it.
