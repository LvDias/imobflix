# Area of our team: CRECI queue (`/equipe/creci`)

**Approved to build switched off, by the Maestro, 2026-12-27.** Turning it on for real brokers waits for "What holds turning it on" of `../creci-review.md`. Uses `platform-entry.md`. Criteria 18, 20, 25 and 28 of `../creci-review.md`. API: `GET /api/platform/creci-checks`, `GET /api/platform/creci-checks/search`. Every text is new and waits for review †. Examples use invented people.

## Purpose

Say what there is to check now, the oldest first, and open it in one touch.

## Page

1. `h1` "CRECI".
2. `nav` "Listas", with links and counts: "Para conferir (3)", "Conferir de novo (1)", "Buscar uma inscrição". In the address: `?lista=conferir` (default), `de-novo`, `buscar`. The one of now has `aria-current="page"`.
3. The list, 20 per page, with the shared pagination (`?pagina`).

### Rows

`ul` in a `Card`, `divide-y`. The whole row is a link to the case.

| List | Row |
|---|---|
| "Para conferir" | "Ana Exemplo" (full name), "CRECI-GO 00000 · Pessoa física", "Pediu em 26/12/2026 14:05 · há 2 dias" |
| "Conferir de novo" | the same two lines, "Conferido em 29/06/2026 · conferir em 26/12/2026", and "Atrasada há 5 dias" (`StatusBadge`, `Clock`, warning) after the day |
| "Buscar uma inscrição" | the same two lines, and "Conferido em …", "Recusado em …", "Suspenso em …" or "Dados mudaram depois da conferência". Who asked again: "Pediu em …", or "Pediu em …, e os dados mudaram depois" |

- The number is shown as the broker typed it, in `font-mono`, and wraps.
- One of the person who is looking: "É o seu CRECI. Outra pessoa da equipe precisa conferir.", without a link.
- No photo, CPF or e-mail in a list.

### Search

"Estado (UF)" and "Número do CRECI", button "Buscar". Help: "Digite o número completo. A busca só encontra quem já foi conferido, recusado ou suspenso, também por um número que a pessoa usou antes." The number **does not go to the address** nor to the history of the browser. Dots, spaces and capital letters do not matter.

## States

| State | What appears |
|---|---|
| Loading | 5 skeleton rows, "Carregando pedidos…" |
| "Para conferir", empty | `CircleCheck` "Nenhum pedido na fila", "Quando um corretor pedir a conferência, ele aparece aqui." |
| "Conferir de novo", empty | "Nada para conferir de novo hoje" |
| Search without result | "Nenhuma inscrição decidida com este número neste estado." |
| Search, a field empty | "Preencha este campo." |
| Search, 429 | "Muitas buscas. Tente de novo em {N} minutos." |
| Error | shared error state, "Não foi possível carregar os pedidos." |
| Page past the end | as in `audit-list.md` |
| Entry ended | `platform-entry.md` |

The list is read again when the page opens and when the person comes back to the tab. It does not refresh by itself. A search is not repeated when the person comes back to the tab, because it counts in the limit.

## Layout

360 px: one column, each part of the row in its line, 44 px at least. From `md`: name and CRECI on the left, days on the right.

## Keyboard and screen readers

- Order: lists, search, rows, pagination.
- The name of each link is its own text, so that who uses the voice says what is on the screen.
- Changing list or page moves the focus to its `h2`, hidden, with the name of the list. The number of results of a search is announced politely.

## Not included

Search by name, e-mail or CPF; list of everybody; filters; export; numbers of the month; assigning a case to somebody.
