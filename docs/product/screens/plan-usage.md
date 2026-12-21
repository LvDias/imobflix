# Plan and usage (`/configuracoes/plano`)

**DRAFT.** Uses `access-shared.md`. Criteria 53 to 56. Titular and Administrador only (depends on Q7).

## Purpose

Show the plan and the measured usage. Nothing here sells, prices or changes a plan.

## Content

- Back link "← Configurações". `h1`: "Plano e uso".
- **Card "Seu plano":** plan name from the API ("Gratuito"; never written in the frontend) and "Sem limite de uso.", shown only when the API returns no limits.
- **Card "Uso em dezembro de 2026":** calendar month in `America/Sao_Paulo` (depends on Q13). A `<dl>` with two measures:

| Label | Value | Text |
|---|---|---|
| "Imóveis publicados" | `0`, `tabular-nums text-2xl font-semibold` | "Conta quando um imóvel é publicado em um portal." |
| "Leads recebidos" | same | "Conta quando um contato chega por um anúncio." |

- Below: "A contagem recomeça no dia 1º de cada mês."
- No price, payment, upgrade, progress bar (there is no limit to compare with) or chart.

## Layout

- **360 px:** cards stacked; the two measures stacked.
- **≥ md:** measures side by side in the usage card. `max-w-2xl`.

## States

- **Loading:** two skeleton cards.
- **Zero usage:** the normal state in this phase, not an empty state. Shows `0` and "Ainda não há uso neste mês."
- **Subscription not ready yet** (the event after creating the account has not been processed): "Estamos preparando seu plano. Atualize em alguns instantes.", button "Atualizar".
- **Load error:** shared error state: "Não foi possível carregar seu plano."
- **403:** shared copy. **429:** shared error state with the 429 text.

## Keyboard and screen readers

The only controls are the back link and, in the states above, one button. Each measure is read with its label, value and text, in that order.
