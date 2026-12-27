# Area of our team: entry and frame (`/equipe`)

**Approved to build switched off, by the Maestro, 2026-12-27.** Turning it on for real brokers waits for "What holds turning it on" of `../creci-review.md`. Uses `access-shared.md`. Criteria 13 to 17 of `../creci-review.md`. API: `GET /api/platform/entry`, `POST /api/platform/entries`. Every text is new and waits for review †. The other pages of the area use this file.

## Purpose

Let a person of our team open the area with one more proof of who they are, and keep it visibly apart from the app.

## Frame of every page of the area

- Route group `(platform)`, with a layout of its own. **No menu of the app, no account, no chat, no counters**, and no `X-Workspace-Id`.
- Header: "{brand} · Área da equipe", and on the right "Voltar ao {brand}" (`/`) and "Sair". At 360 px both go to a second line, 44 px high.
- Under it, in `bg-muted text-sm`: "Você vê dados de outras pessoas. Cada abertura de documento fica registrada com o seu nome." The broker does not see the name; we do.
- `<title>`: "CRECI · Área da equipe" in the queue and "Conferência · Área da equipe" in a case, also with the form on the screen. **Never the name of the person:** the browser keeps the titles in its history. `max-w-4xl`, `px-4`, `md:px-6`.
- Data of a case never goes to the address, except the id of the person, nor to `localStorage`. Leaving the area, or losing the entry, drops everything that was read: "Voltar ao {brand}" opens a new document, and a page that the browser kept to go back to is empty and reads again.

## Who gets here

| Who | What appears |
|---|---|
| Not of the team, signed in or not, or with the switch off | the page of an address that does not exist, the same of the app, with the status 404 |
| Of the team, whose session ends with the area open | `/entrar`, and back here |
| Of the team, has to accept new Terms | `/novos-termos`, and back here. Who is not of the team is in the line above, also with new Terms to accept |
| Of the team, without two-step verification, or with another enrolment than the one of the team | below |
| Of the team, without a valid entry | the form |
| Of the team, with a valid entry | the page asked for |
| Of the team, at `/equipe` alone | `/equipe/creci` at once, before the form too |

**The server asks first.** `proxy.ts`, for `/equipe` and everything under it, asks `GET /api/platform/entry` with the access cookie of the visitor before any page is chosen: a 200 or a 403 is somebody of the team. Everything else, an error or no answer in 2 seconds too, is sent to an address that does not exist, so the status, the headers and the source of the page are the ones of any unknown address. No other address asks this, and nothing here renews the session or redirects. The layout and each page ask again, in case a request gets past the proxy. The change of address is in `next.config.ts`, by a header that the proxy sets, because Next tells the visitor about a rewrite made in the proxy (`x-middleware-rewrite`). To a request with the header `RSC`, which the code of Next sends, it tells the new address all the same: Caddy takes those two headers out (`deploy/Caddyfile`). **Known limit:** with any access cookie, even an invented one, `/equipe` takes one trip to the API more than an unknown address, and whoever measures it sees the difference.

1. **Signed out is a 404 too,** and not `/entrar`: sending there would say that the area exists. A person of the team signs in first, and then opens `/equipe`.
2. **After 15 minutes without using the system the access cookie is over,** and the first opening of `/equipe` is a 404 for the team too. That page renews the session by itself, as every page of the app: loading it again opens the area. To say more there would tell the others.
3. Inside the area the session is renewed before each page is asked for, so 2 never happens there.

A person of the team may have no account: this layout does not send to "Escolha uma conta" nor to `/criar-conta`.

## Form

- `h1` "Área da equipe". "Confirme que é você. A entrada vale por 4 horas nesta sessão."
- `PasswordField` "Senha", `autocomplete="current-password"`.
- `CodeField` "Código do aplicativo", `autocomplete="one-time-code"`. Text button "Usar um código de recuperação", as in `security.md`.
- "Entrar na área". Sending: "Entrando…".

| Case | Text |
|---|---|
| Wrong password | on the field: "Senha incorreta." |
| Wrong or used code | on the field: "Código incorreto ou já usado. Espere o próximo código do aplicativo." |
| 429 | shared copy |
| No answer, 5xx | shared copy of a submit that does not save |

**Without two steps, or with another enrolment:** in place of the form, "Sua verificação em duas etapas mudou ou está desligada. Fale com quem cuida da equipe." There is no button: turning it on again does not open the area (criterion 14).

## The entry ends while a page is open

Every 30 seconds, and when the person comes back to the tab, the page compares the clock with `entered_until`, because a timer does not count while the device sleeps. Once past it, the page asks again, without waiting for a touch. No answer in 10 seconds counts as the end, and so does a renewal of the session, or a second question, without an answer in the same time. That, or a 403 `platform_entry_required`, takes the data off the screen, card included, and shows the form in the same address: "Sua entrada terminou. Confirme que é você para continuar." After it, the page is read again. A reason or a message being written in a decision stays in memory and comes back, in its sheet; the four confirmations and the photo do not.

**Another tab signs out, or somebody else signs in there:** the page becomes empty at once and is loaded again, for whoever is signed in now. Going back to a page that the browser kept does the same.

**A 404 is asked twice.** The area never answers 401, and the session is only renewed by one: with the access token over, after 15 minutes, a person of the team gets the 404 too. So on a 404 the page asks `GET /api/me`, which renews the session, and repeats the request **once**. What was being written stays in memory meanwhile. Repeating a write is safe: the refusal comes before anything is read or written. Only the second 404 means that the person left the team, or that the case does not exist: the page of an address that does not exist, or the one of `platform-creci-case.md`. When `GET /api/me` fails, the error state, and not the 404.

## States

- **Loading:** title and skeleton of the form. Nothing of a case is drawn before the entry is known to be valid.
- **Error:** shared error state, "Não foi possível abrir a área da equipe."

## Keyboard and screen readers

- One `h1`. Landmarks `<header>`, `<main>`. No skip link: only two links come before the content.
- After entering, the focus goes to the `h1` of the page asked for. When the entry ends, to the `h1` of the form, and the sentence is announced.

## Not included

Adding or removing people of the team (`docs/ops/platform-team.md`), a list of who is in it, a panel with numbers, and a link to the area inside the app.
