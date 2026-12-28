# Deals: board and list (`/negocios`)

Uses `phase-2-shared.md`. Criteria 24 to 33, 75, 77 to 79.

## Purpose

See every deal by stage, move it, and find what is late or stopped.

## Page

- Header: `h1` "Negócios", action "Novo negócio" (`Plus`), link "Agenda" (`CalendarDays`) and, for who has `workspace:write`, link "Editar etapas" † (`Settings2`) to `/configuracoes/funil#etapas`, where each account adds, renames, moves and removes its stages.
- Toolbar: search, filters, and the view switch, two links "Quadro" and "Lista" with `aria-current="true"` on the open one (`?ver=lista`). The filters stay when switching.
- The page uses the full width at every size, instead of `max-w-6xl`.

### Filters

| Label | URL | Control |
|---|---|---|
| "Buscar por cliente" | `busca` | search input, 300 ms after typing stops |
| "Responsável" | `responsavel` | select: "Todos", "Eu", members, "Sem responsável" (`ninguem`) |
| "Etiqueta" | `etiqueta` | select |
| "Origem" | `origem` | select, with "Não informada" |
| "Imóvel" | `imovel` | text |
| "Etapa" (list only) | `etapa` | select |

- **≥ lg:** all in one row. **< lg:** search visible, plus the button "Filtros" ("Filtros (2)" when active), which opens a `Sheet` with the rest and "Ver resultados" / "Limpar filtros".
- While the options of a filter load, the chosen one says "Carregando…"; if they fail, "Não carregado". It never shows "Todos" with a filter on.
- After a change, one polite message: "12 negócios encontrados.".

## Board layout

**≥ lg.** Columns 288 px, `gap-3`, side by side in one area with horizontal scroll. The board fills the height that is left, and each column scrolls on its own. Column header stays at the top of the column.

**360 px.** One column at a time, 85% wide, so the next one shows at the edge, with scroll snap. Above it, a `native-select` labelled "Etapa", with "Novo (12)", goes straight to a stage and follows the scroll. **With a filter,** if the stage in view has no result and another has, the board goes to the first that has, only to the side and without moving the focus, and says "Mostrando a etapa {etapa}." † to screen readers; without the filters, it goes back to the stage where the person was, unless they went to another one meanwhile. The page itself scrolls vertically and never horizontally. Between the two, same layout with more columns visible.

**Column:** `<section aria-labelledby>` with `h2` "{etapa}" and the number of cards ("12", read as "12 negócios"). `bg-muted`, `rounded-lg`, `p-2`. Cards in an `<ul>`. After 30: "Carregar mais" ("Mostrando 30 de 84").

## Card

`Card`, `p-3`, `gap-2`, one column:

1. Customer name, `font-semibold`, the link to `/negocios/{id}`. The whole card is clickable by pointer, but there is one link.
2. Property, `text-sm`, 2 lines at most. None: no line.
3. Value, `tabular-nums`, when there is one, in the same line as "Sem próxima ação" or as the end of the deal.
4. Next action, in lines of its own: `CalendarClock` + action + date. When it is of today and its time has passed, "Visita / Hoje às 10:00 · Passou da hora" †, in `text-warning`: it is not late, and has no border. None: "Sem próxima ação".
5. Labels: up to 3, then "+2" with hidden text "e mais 2 etiquetas".
6. Footer: checklist "3/7" (`ListChecks`, read as "3 de 7 itens feitos"), people in charge as initials with full names for screen readers ("Sem responsável" in text), and the actions. When every deal on the screen has the person who reads it as the only one in charge, the people are left out, as in the table of the list.

**Highlights**, at the top of the card, icon + text + a 3 px left border:

| State | Look |
|---|---|
| Late | `CircleAlert` "Atrasado", `text-destructive` |
| Stopped | `Hourglass` "Parado há 9 dias", `text-warning` |
| Both | both texts, border of late |
| Possible duplicate | `Users` "Pode ser repetido", neutral, no border |

**Card actions:** "Mover" (`ArrowRightLeft`, "Mover negócio de {cliente}") at every width; from `md`, also a drag handle (`GripVertical`, "Arrastar negócio de {cliente}"). Neither has a border in the card, and from `md` "Mover" shows only its icon. 44 px targets below `md`, 36 px above.

A card in Fechado shows the close date instead of the next action, and one in Perdido shows the reason; neither is ever late or stopped.

## Creating

**At the top of each open column:** button "Adicionar negócio" ("Adicionar negócio em {etapa}"). It opens in place:

- "Nome", `InternationalPhoneField`, buttons "Adicionar" / "Adicionando…" and "Cancelar". Esc cancels. With a name or WhatsApp typed, both ask "Descartar o que você digitou?", as in the sheets.
- `PossibleMatches` as in the shared file; "Usar este cadastro" creates the card for that customer.
- Success: the card enters at the top, the form empties and keeps focus on "Nome" for the next one. Polite: "Negócio de {nome} criado em {etapa}.".
- If the active filters hide the new card: toast "Negócio criado. Os filtros atuais escondem este cartão." with "Limpar filtros".

**"Novo negócio"** in the header opens a `FormSheet` for the full version: customer (`ContactSearch`, or name and WhatsApp), "O cliente quer" ("Comprar" / "Vender", with nothing chosen at first and "Escolha uma opção." when it is missing; choosing a customer takes the focus there while it is; for who registers properties, the help "Para alugar, marque follow-ups no cliente e, ao fechar, registre a locação na ficha do imóvel." †, because there is no deal of a rental before P4, and not in a deal of a development), "Origem (opcional)", "Imóvel (opcional)" (help "Exemplo: Apartamento de 3 quartos, Setor Bueno. Não escreva nome de pessoa: este texto também aparece no Financeiro." †, because the title stays after a customer is erased), "Valor (opcional)". It enters Novo. "Cadastrar novo cliente" is there from the start, before any search (`phase-2-shared.md`). After saving, the page stays, and "Negócio criado." has "Abrir negócio" † for 10 seconds. **With the first customer of the account** the record of the deal opens instead, where "Novo follow-up" already knows the customer and the deal, and going back leads to the board. Not after a lost answer, nor when the person may be registered already. Limit: the page knows that there is nobody only from Início or Agenda; who comes straight to Negócios stays on the board. Quick creation assumes "Comprar"; it changes in the open card.

**Lost answer (none, or an error of the server), in both:** "Não deu para confirmar se o negócio foi criado. Toque de novo em Salvar, sem mudar nada: ele não será criado duas vezes." †, and without any answer "… Verifique sua conexão e toque de novo em…" †. In the column the button is "Adicionar". The board and the list are read again and what was typed stays. The same content goes again with the same code, without "Esta pessoa já está cadastrada?", and the API answers the deal that it had made. Anything changed is another deal, with another code, and a new customer is looked for again. Until what was typed is the same as before, a line above the button, which is also its description, says "O negócio de antes pode já ter sido criado. Confira em Negócios antes de salvar este." †, or "… antes de adicionar este." † in the column. "Novo negócio" discarded meanwhile: "O envio de “Novo negócio” pode ter sido salvo. Confira em Negócios antes de repetir." † "Adicionar negócio" left during the sending says the same of "Adicionar negócio" †, or the reason of a refusal; left while the person is still being looked for, it creates nothing.

## Moving

### "Mover para" (every width; the main way at 360 px)

Button "Mover" opens a `FormSheet`: title "Mover negócio de {cliente}". Radios with every allowed stage, the current one marked "(etapa atual)" and selected; then "Posição": "Primeiro da etapa" (default) / "Último da etapa". Buttons "Mover" and "Cancelar". Pressed before the stages arrive, the sheet opens at once, loading; if they fail, "Não foi possível carregar as etapas." with "Tentar novamente", which sends the focus to the title of the sheet.

First and last count the whole stage, even cards hidden by filters or not loaded yet.

### Dragging with the pointer

- From `md`: from the handle or any part of the card that is not a control; it starts after 8 px of movement, so a click still opens the card. On touch screens, only after a long press (250 ms); scrolling must win.
- The card lifts (shadow and 2 degrees, no tilt with reduced motion); a gap shows where it lands. Near an edge, the board or the column scrolls by itself.
- It moves at once on screen and goes back if the API refuses.

### Dragging with the keyboard

On the handle: Space or Enter picks up; ↑ ↓ move within the column; ← → change column; Space or Enter drops; Esc cancels. Tab is held until then. The handle's description: "Pressione Espaço para pegar o cartão, use as setas para mover e Espaço de novo para soltar. Esc cancela.".

Announcements, in an assertive region:

| Moment | Text |
|---|---|
| Pick up | "Negócio de {cliente} selecionado. {etapa}, posição 2 de 12." |
| Within the column | "Posição 3 de 12." |
| New column | "{etapa}, posição 1 de 5." |
| Drop | "Negócio de {cliente} movido para {etapa}, posição 1 de 5." |
| Cancel | "Movimento cancelado. O cartão voltou para {etapa}, posição 2." |
| Column that does not accept | "{etapa} não aceita este cartão." |
| Drop on it | the text of Cancel, and the reason in the same toast as with the mouse |

After a drop, focus stays on the handle of the same card in its new place; after "Mover para", on its "Mover" button.

Positions refer to the cards on screen. With filters on, the card goes right after the visible card above it, or to the start of the stage when there is none, and a note above the board says: "Com filtros ligados, a posição considera só os cartões visíveis.".

### What each column accepts

| From → to | Result |
|---|---|
| Open → open | moves, no confirmation |
| Open → Fechado | closing (`phase-2-closing.md`) |
| Open → Perdido | loss reason |
| Perdido → open | moves, no confirmation |
| Perdido → Fechado | not accepted: "Volte o negócio para uma etapa aberta antes de fechar." |
| Fechado → open | reopening, with a reason |
| Fechado → Perdido | not accepted: "Reabra o negócio antes de marcar como perdido." |

A column that does not accept the card is dimmed during the drag, with the icon `Ban`, and is absent from "Mover para". A dialog that is cancelled returns the card to where it was, with focus on it.

## Changes by other people

- The board refreshes every 30 s and when the window gets the focus back. It waits while a card is held, a dialog is open or a move is being saved. Scroll and focus stay; a refresh is not announced.
- If the focused card is gone, focus goes to the heading of its column.
- **409 on a move:** the card goes to its current place, and a toast says "Este negócio mudou em outro lugar. O quadro já mostra a versão atual." †. It blames nobody: most times it was the same person, in another tab, or in a try whose answer was lost. If a "Mover para" sheet was open, it closes.
- **404:** the card leaves: "Não encontramos este negócio. Ele pode já ter sido removido ou ter saído da sua lista." †.
- **No answer (network failure or 5xx):** the move may have been saved. The card goes back, the board is read again, and a toast says "Não deu para confirmar se o negócio foi movido. Verifique sua conexão e confira a etapa antes de repetir." †, or "… Confira a etapa antes de repetir." with a 5xx. It says nothing of what the board shows, because reading it again may fail too. "Mover para" stays open: "… toque de novo em Mover, sem mudar nada: ele não será movido duas vezes." † The version of the deal keeps that promise.
- Refresh fails with cards on screen: they stay, and a line above the board says "Não foi possível atualizar. Última atualização às 14:05." with "Tentar novamente".

## List view (`?ver=lista`)

- **≥ md:** `Table`: "Cliente" (link), "Imóvel", "Etapa", "Valor", "Próxima ação", "Prazo", "Responsáveis", "Última mudança", and the "Mover" button. "Atrasado" / "Parado" under the customer's name. "Responsáveis" shows only when some deal of the page is not only of who reads: an individual account may have other people. "Última mudança" shows from 1536 px on; below, "Ordenar por" still orders by it. So the table fits at 1280 px for who works alone, and at 1440 px for a team. **Limit:** with "Responsáveis" at 1280 px, and below it, the table scrolls inside its card, with "Mover" always in sight.
- **< md:** cards as on the board, with the stage as a `Badge`, one under the other.
- "Ordenar por" (`ordem`): "Última mudança" (default, newest first), "Maior valor", "Menor valor", "Prazo mais próximo". Deals without a value or a date go last.
- Shared pagination, 20 per page. Changing a filter or the order returns to page 1.

## States

- **Loading:** board: 4 columns with 3 skeleton cards (1 column at 360 px); list: 10 rows.
- **No deals at all:** the columns still show; Novo has "Nenhum negócio ainda", "Adicione o primeiro com nome e WhatsApp.". The list uses the shared empty state with "Novo negócio".
- **Empty column:** "Nenhum negócio nesta etapa." It still accepts cards. In Fechado, for who has `deal:close`, also "Para fechar um negócio, você vai precisar do CPF ou CNPJ, do RG e do endereço de quem compra." †. Limit: with a card there it is not shown, and "Mover para" does not say it before the sheet of the closing.
- **Nothing with the filters:** shared text above the board.
- **Error:** shared error state: "Não foi possível carregar seus negócios." "Carregar mais" failing affects only its column: "Não foi possível carregar mais." + "Tentar novamente".

## Keyboard and screen readers

- Tab order: header → toolbar → column by column. In each card: link, handle, "Mover".
- Each column starts with a link visible on focus, "Pular para {próxima etapa}", because a full column has 90 stops.
- The horizontal area is a `<section aria-label="Quadro de negócios">`. Focusing a card scrolls it into view, clear of the bottom bar.
- Enter on the customer's name opens the card. "Voltar ao quadro" there returns to the same filters, scroll and card.

## With a rental funnel (`docs/product/rent-funnel.md`)

In an account that has it, in the header, before "Agenda":

- `<nav aria-label="Funil">` with the links "Vendas" and "Aluguel" †, in the look of "Quadro" and "Lista", with `aria-current`. The address keeps `funil=aluguel`; without it, Vendas. Changing keeps the filters, except the stage. "Editar etapas" leads to the stages of the funnel that is shown.
- In Aluguel, "Novo negócio" asks "Alugar" or "Colocar para alugar" † and "Aluguel por mês em reais (opcional)" †, and creates in Novo of Aluguel. The card that ended says "Alugado em" †.
- Turned off with rental deals left, Aluguel stays, without "Novo negócio" and "Adicionar negócio".
- The help of "O cliente quer" in Vendas, for who registers properties: "Para alugar, crie o negócio em Negócios, no funil Aluguel." †
