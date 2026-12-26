# Auditoria (`/configuracoes/auditoria`)

## Purpose

Let the account owner see who changed what, when and through which channel. Read-only. Data: `GET /api/audit-records?page=&per_page=20` → `{ data, meta { page, per_page, total } }`.

## Page header

- Title: "Auditoria"
- Description: "Histórico de alterações feitas na conta, por quem e por qual canal."
- After the list, for whoever can open it: "Entradas, trocas de senha e mudanças no perfil não entram nesta lista: cada pessoa vê só as suas. Registros antigos desse tipo continuam aqui.", with the link "Ver a sua atividade" to `security-activity.md`.
- `<title>`: "Auditoria · {brand}"
- Above the title, a back link "← Configurações" to `/configuracoes` (`text-sm`, 44 px target on mobile).

## Field formats (pt-BR)

| Field | Label | Display |
|---|---|---|
| `occurred_at` | Data | `dd/MM/yyyy HH:mm` in `America/Sao_Paulo`, e.g. `21/12/2026 14:05`. `Intl.DateTimeFormat("pt-BR", { timeZone: "America/Sao_Paulo", day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit", hourCycle: "h23" })`, joined from `formatToParts` so there is no comma. Wrapped in `<time dateTime={iso}>`. `tabular-nums`. |
| actor | Autor | Phase 0 has no user names: show the first 8 chars of the actor id in `font-mono` with the full id in `title`. If channel is `system` and there is no user, show "Sistema". |
| `channel` | Canal | `Badge variant="secondary"`: `web` → "Web", `mcp` → "Assistente de IA", `extension` → "Extensão", `import` → "Importação", `system` → "Sistema". Unknown → raw value. |
| `action` | Ação | `created` → "Criou", `updated` → "Alterou", `deleted` → "Excluiu", or "Apagou pelo prazo" † when `changes` has `copy_of_who_left_erased`, in the name of "Sistema"; anything else → raw value. |
| `entity` | Entidade | The word of `format.ts`: "Cliente", "Negócio", "Conta" †, "Pessoa da conta" †, "Convite", "Plano" †, "Arquivo de cliente ou negócio" †, "Busca de cliente que saiu" †, "Item do checklist" †, "Interesse recebido" †, "Formulário do site", "Contato ou comentário" †, "Follow-up", "Etapa do funil" †, "Etiqueta" and the ones of Financeiro and Imóveis. A test fails when the server writes a record with no word. Unknown → raw value. |
| `entity_id` | ID | First 8 chars, `font-mono text-xs`, full id in `title`. |
| `changes` | Alterações | Collapsed by default. Toggle "Ver alterações" / "Ocultar alterações". Expanded: `<pre class="font-mono text-xs whitespace-pre-wrap break-all bg-muted p-3 rounded-md">` with `JSON.stringify(changes, null, 2)`. Empty or `{}` → "Sem detalhes" and no toggle. A finance record shows `{ "changed": true }` for a text that a person types; an older one still shows the text, as `"description": "…"` or `[before, after]`. The panel reads both. |

## Layout

**≥ md (768 px): table.** shadcn `Table` inside a `Card`, wrapper `overflow-x-auto`. Columns: Data, Autor, Canal, Ação, Entidade, ID, and a last column with the "Ver alterações" ghost button. Rows 40 px, `text-sm`. Expanded changes render in a full-width row right below (`<td colSpan={7}>`). Table has a visually hidden `<caption>` "Registros de auditoria, página N de M".

**< md: cards.** `<ul>` of cards, `p-4`, `gap-3`. Each card:
- Line 1: Ação + Entidade in `font-semibold` (e.g. "Criou · Cliente"), Canal badge on the right.
- Line 2 (`text-sm text-muted-foreground`): Data · Autor.
- Bottom: "Ver alterações" button, full width, `variant="ghost"`, 44 px. Below it, expanded: "ID " + short entity id (`text-xs`) and the JSON. A record without changes shows no ID here.

**Pagination:** shared pattern below the list (`?pagina=N`, 20 per page, "Página N de M · T registros").

## States

**Loading** — page header renders immediately; list area shows the shared skeleton: 10 table rows (≥ md) or 5 cards (< md), `aria-busy="true"`, hidden text "Carregando registros…".

**Empty (no records at all, page 1)**
- Icon `ScrollText`
- Title: "Nenhum registro ainda"
- Text: "As alterações feitas na conta aparecerão aqui."

**Empty (page beyond the last, e.g. `?pagina=99`)**
- Title: "Esta página não existe"
- Text: "A lista tem menos páginas do que o endereço pede."
- Button: "Ir para a primeira página" → `?pagina=1`.

**Invalid page in URL** (`pagina=abc`, `0`, negative) — treat as 1 and rewrite the URL with `replace`.

**Error**
- Network or 5xx: title "Não foi possível carregar", text "Verifique sua conexão e tente de novo." with no answer, and "O problema é nosso, não da sua conexão. Tente de novo em alguns minutos." with a 5xx, button "Tentar novamente" (`refetch`).
- 401 / 403: title "Acesso não permitido", text "Você não tem permissão para ver a auditoria desta conta.", no retry button.
- When the previous page's data is on screen (`placeholderData: keepPreviousData`) and the next page fails, keep the old rows, show the error state above them, and keep "Anterior"/"Próxima" usable.

## Keyboard and accessibility

- Tab order: back link → (each row) "Ver alterações" → pagination buttons. Rows themselves are not focusable.
- Toggle is a `<button aria-expanded aria-controls="alteracoes-{id}">`; the button's accessible name includes the record: "Ver alterações de Criou contact em 21/12/2026 14:05" via `aria-label`.
- On page change, focus moves to the list heading (visually hidden `h2` "Registros") and the pagination label announces the new page (`aria-live="polite"`).
- No axe violations at 360 px and 1280 px, light and dark (acceptance criterion 12).

## Out of scope (Phase 0)

Filters (entity, entity id) in the UI, record detail page, export, user names for actors.
