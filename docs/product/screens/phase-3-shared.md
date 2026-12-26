# Phase 3 shared patterns (Financeiro)

Every other `phase-3-*.md` file describes only what differs from this one. Voice, form behavior and shared copy (network, 403, 409, 429, required field) come from `access-shared.md`. Rules: `../phase-3.md`, which wins if a text here differs. Example amounts are invented; screens that need a full set use `../phase-3-year/README.md`.

## Vocabulary (pt-BR)

| Concept | Say | Never |
|---|---|---|
| `Book` | "livro"; types "Empresa (PJ)" and "Pessoal (PF)" | "book", "carteira" |
| `Entry` | "lançamento" | "transação" |
| `Transfer` | "transferência entre livros" | "TED", "Pix" (it only records) |
| `Account` | "conta bancária" | "conta" alone, which means the workspace |
| Card statement | "fatura" | "extrato" (that is the bank file) |
| `RecurringCharge` | "cobrança"; its area is "Cobranças" | "assinatura" |
| Effective part | "Efetivado" | "Pago", "Realizado" |

The system records money and never moves it. No text says "pagar agora" or "transferir dinheiro"; actions say "Registrar pagamento", "Registrar transferência".

## Who gets in

| Situation | What shows |
|---|---|
| No `finance:access` | "Financeiro" is not rendered in the navigation. Opening any `/financeiro` address: the shared 403 page. |
| Access, but no book granted | Page header "Financeiro" and an empty state, on every route. Icon `BookLock`, "Nenhum livro liberado para você", "Peça ao titular da conta para liberar o acesso a um livro." No action, no area navigation. |
| Titular, no book created yet | Empty state: icon `Wallet`, "Comece criando um livro", "É onde você anota o que entra e o que sai. Você pode ter um da empresa e um pessoal.", button "Criar livro" → `/financeiro/ajustes?secao=livros&novo=1`. |
| `?livro=` unknown or not granted | Empty state "Livro não encontrado", "Ele pode ter sido removido, ou você não tem acesso a ele.", button "Ver meus livros" → same route without `?livro=`. It never says which of the two happened. |
| Access removed while the page is open | The next request answers 404 for that book: same state as the row above. Values already on screen are removed. |

Access to a book means reading and writing in it, so no screen has a read-only version.

## Area header (`FinanceHeader`)

On every route except `/financeiro/ajustes` and `/financeiro/comissoes`, which have no book in the address:

1. `h1` with the page name. `<title>`: "{Página} · Financeiro · {brand}".
2. **Book picker (`BookPicker`):** native select labelled "Livro", options "{nome} · Empresa (PJ)" or "{nome} · Pessoal (PF)". With a single book it is plain text, not a disabled select. Changing it updates `?livro=` and drops the filters that belong to the old book (category, account, card, page). Without `?livro=`, the first book in the API's order opens and the address is completed with `replace`.
3. **Period (`PeriodPicker`)**, where the page has one: buttons "Mês anterior" / "Próximo mês" (icons, 44 px) around two native selects, "Mês" and "Ano". Year-only pages have only the year part, and the buttons are "Ano anterior" / "Próximo ano", as they also are with "Ano todo" chosen. In Lançamentos the month select also has "Ano todo" (`mes=todos`). In the URL: `?ano=2026&mes=12`; default is the current month in `America/Sao_Paulo`; an invalid value falls back to it with `replace`. A link "Ir para hoje" shows only outside the current period.

Changing book or period keeps focus on the control and announces "Mostrando {mês} de {ano}, livro {nome}." once the data arrives. Every link inside the area carries `livro`, `ano` and `mes`.

**Layout.** 360 px: title, then book (full width), then period (full width). ≥ md: book and period on one row.

## Area navigation (`FinanceNav`)

`<nav aria-label="Financeiro">` under the header: one row, 44 px high, with a bottom border. The open page has `aria-current="page"`, `font-semibold` and a 3 px bottom bar in `primary`.

| Width | Links in the row | Inside "Mais" |
|---|---|---|
| < md | Resumo, Lançamentos, Cobranças, **Mais** | the others |
| ≥ md | Resumo, Lançamentos, Fluxo de caixa, Cartões, Cobranças, Metas, **Mais** | Dívidas, Patrimônio, Conciliação, Comissões, Importar extrato, Ajustes |

- Below md, "Mais" shows only the word, without the icon, so that "Cobranças (12)" fits at 360 px.
- "Mais" is a button (`aria-haspopup="dialog"`, accessible name "Mais em Financeiro") that opens a `Sheet`: from the bottom on the phone, from the right from md. Rows of 48 px, icon and label. When the open page is inside it, "Mais" gets the active look.
- Counters, as text after the label: "Cobranças (3)" for charges in Avisar or Atrasado in the open book; "Comissões (1)" for those to review plus pending issues. Zero shows no counter. The accessible name says "Cobranças, 3 para ver".
- Cobranças counts only active charges with notices on (criterion 49). The same number, for all books, goes beside "Financeiro" in the app navigation.
- "Conciliação" is rendered only when the person sees at least one PJ book. "Comissões" too, and also for the Titular without one, who may have commissions waiting for a book (criterion 83).
- Icons in "Mais": Fluxo de caixa `ChartLine`, Cartões `CreditCard`, Metas `Target`, Dívidas `Banknote`, Patrimônio `Landmark`, Conciliação `Scale`, Comissões `Percent`, Importar extrato `FileUp`, Ajustes `Settings2`. `Landmark` is never used for a bank account.

## Money

- **Display (`Money`).** `R$ 1.234,56`, `tabular-nums`, `whitespace-nowrap`, right aligned in columns. Zero is `R$ 0,00`, never a dash. A negative number uses the real minus before the symbol, `−R$ 1.234,56`, and screen readers hear "menos R$ 1.234,56". The plus of an entry follows the same form, with no space: `+R$ 1.500,00`, heard as "mais R$ 1.500,00".
- **Direction of an entry** is always sign plus group name plus icon:

| Group | Sign | Icon |
|---|---|---|
| Receita | + | `ArrowDownLeft` |
| Gasto | − | `ArrowUpRight` |
| Investimento | − | `ChartNoAxesColumnIncreasing` |
| Resgate | + | `Undo2` |
| Aporte | + | `HandCoins` |
| Retirada | − | `LogOut` |

  Amounts of entries stay in `foreground`: a normal expense is not an error. Only a negative **result, balance or net worth** uses `text-destructive`, always with the minus.
- **Input (`MoneyField`).** The one of `phase-2-shared.md`, with the same typing and pasting rules: the whole app has a single amount field. Finance adds the limits: zero or negative, "Informe um valor maior que zero."; above R$ 999.999.999,99, "Este valor passa do limite." The formatted amount shows on blur, so a wrong reading is seen before saving.
- **Percentages:** field with "%" suffix, `inputmode="decimal"`, comma. Displayed percentages are **cut**, not rounded, to one decimal place: 79,96% shows "79,9%", so it never reads "80%" next to "Dentro da meta". The amount left or in excess is always beside it, which explains cases such as "100,0%" with "Estourou".

## Total and Efetivado

Every total has two numbers: **Total** (Efetivado + Aguardando) and, in it, **Efetivado**. Cancelado is in neither.

- ≥ md: two columns with those headers. 360 px: the total on the right and, under it, `text-xs text-muted-foreground`, "Efetivado: R$ 900,00". Both are always shown, even when equal.
- Once per page, under the first totals: "O total soma o que já foi efetivado e o que está aguardando. Cancelados ficam de fora."

## Status

`Badge variant="outline"` with icon and text (`StatusBadge`). Color goes only on the icon.

| Subject | States (icon, token) |
|---|---|
| Lançamento | Efetivado (`CircleCheck`, success) · Aguardando (`Clock`, muted) · Cancelado (`Ban`, muted; the amount is also struck through) |
| Fatura | Aberta (`CircleDashed`, muted) · Fechada (`Lock`, warning) · Atrasada (`CircleAlert`, destructive) · Paga (`CircleCheck`, success) |
| Cobrança | Em dia (`CircleCheck`, success) · Avisar (`Bell`, warning) · Atrasado (`CircleAlert`, destructive) · Desativada (`BellOff`, muted) · Encerrada (`Archive`, muted) |
| Meta | Dentro da meta (`CircleCheck`, success) · Atenção (`TriangleAlert`, warning) · Estourou (`CircleAlert`, destructive) |

The state always comes from the API; the screen never works it out from the percentage or the date.

## Meter (`Meter`)

Bar for a share of a limit (card limit, goal, reserve). 8 px, `rounded-full`, track `muted` with a 1 px `input` border, fill in `primary`; warning or destructive only when the status next to it says the same. Stops at 100% and never grows past the track. It is decoration (`aria-hidden`): the numbers are always written beside it.

## Forms in a sheet

Creating and editing happens in a `Sheet`: from the bottom at 360 px (up to 92% of the height, scrolls inside), from the right, 480 px, from md.

- Under the title: "Livro: {nome} · Empresa (PJ)". Recording in the wrong book is the most likely mistake here, so the book is always in sight.
- The save button stays in a fixed footer of the sheet, full width at 360 px. With the keyboard open it stays above it.
- Fields sit in a `fieldset disabled` until hydration.
- Closing (Esc, "Fechar", tapping outside) with changes asks "Sair sem salvar?", "O que você preencheu será perdido.", "Continuar editando" / "Sair sem salvar".
- Save error: the sheet stays open with everything typed.
- **A save that may have been done** (no answer, or an error of the server): "Não deu para confirmar se foi salvo. Confira antes de repetir." †, and without any answer "Não deu para confirmar se foi salvo. Verifique sua conexão e confira antes de repetir." †. The lists behind the sheet are read again. The sheet stays open, with what was typed and the due date or installment that it opened with. If the sheet was closed before, or that reading takes it away, a notice that stays until "Fechar" says that it may have been saved.
- **A removal, and an action without a form, that may have been done** never say that they failed. In the sheet, and in a notice that stays when it was already closed: "Não deu para confirmar se “Excluir lançamento” foi feito. Confira antes de repetir." †, with the name of the button. Undoing the payment of an invoice: "Não deu para confirmar se o pagamento da fatura de {mês} de {ano} ({cartão}) foi desfeito. Confira na fatura antes de repetir." † Moving an entry: "… se o lançamento mudou para a fatura de {mês} de {ano}. Confira a fatura dele antes de repetir." † Pairing in Conciliação, and undoing a pair: "… se o lançamento de {data} foi pareado. Confira na Conciliação antes de repetir." † and "… se o par do lançamento de {data} foi desfeito. …" † A commission: "… se a comissão do negócio fechado em {data} foi descartada. Confira em Comissões antes de repetir." †, or "foi marcada como resolvida" or "foi restaurada". They never say an amount, a description or a customer. Known limit: two of the same day have the same sentence. What is behind is read again. The notice of an action without a form leaves with the next answer about it. The notice of a form that edits a record, and the one of its removal, leave with the next answer about the same. The one of a new record stays until "Fechar", because saving another one says nothing about it. Two tries of the same form without an answer say it once. When the second is refused because the data changed, and the form is not on the screen, the notice says that it may have been saved, never that it was not: the first try may be what changed the data.
- **One save, one record.** While sending, a second submit is ignored. Trying again after a network error must not create a second record: the form sends the same key on every attempt until it succeeds or closes.
- Success: closes, toast, list and totals refresh. Focus goes back to the trigger, or to the list heading if it is gone.
- A record brought from outside (criterion 87) shows "Referência externa: {texto}" as muted text at the end of the sheet, only when there is one. It is not a field.
- Dates are native `<input type="date">`; the value starts today in `America/Sao_Paulo`.

## Lists

- 360 px: `<ul>` of rows with a divider, not one card per row, so more fits on the phone. ≥ md: `Table` with a hidden `<caption>`. Never both in the accessibility tree.
- The name of the record is a button that opens its sheet. Rows themselves are not clickable.
- Shared pagination, 20 per page (import preview: 50). Order is the API's.
- Actions with an icon only have an accessible name with the record: "Registrar pagamento de Aluguel".

## Charts

shadcn `chart` (Recharts). Few and quiet; the numbers in text are the content.

- Fixed colors by meaning, never by position: Receitas `chart-1`, Gastos `chart-2`, saldo `chart-3`. Checked for color blindness in light and dark (worst pair ΔE 8.7 and 13.4).
- One vertical axis, starting at zero for bars, horizontal grid lines only, no 3D, no pie. Axis labels short: "R$ 10 mil".
- Two series: legend above, text in `muted-foreground`. One series: no legend, the title names it.
- Tooltip on hover, focus and tap: month, series, Total and Efetivado.
- Every chart has the button "Ver em tabela" / "Ver em gráfico" (`aria-pressed` not used; the name changes). The chart is `role="img"` with a one-sentence `aria-label` with the main fact.
- The library of charts (112 KB) is not part of the page, which the menu loads ahead: it comes when a chart is on the screen, with a skeleton of the same height meanwhile. If it does not come, only the chart says it: "Não foi possível abrir o gráfico. Os números estão em “Ver em tabela”." † and "Tentar novamente". Limit: after a deploy the old file may be gone for good, and then only opening the site again brings the chart.
- No drawing animation. A chart with only zeros shows the text "Sem lançamentos em {ano}." instead of an empty grid.

## States used everywhere

- **Loading:** header, book, period and navigation render at once; the content shows a skeleton of its own shape. Changing the period keeps the old numbers dimmed with `aria-busy` until the new ones arrive; if that fails, they are replaced by the error state, so a number never sits under the wrong month.
- **Error:** shared error state, "Não foi possível carregar", with the sentence of each spec. Each block of a page fails on its own.
- **404 on an action** (removed, or no longer seen by this person): "Não encontramos este registro. Ele pode já ter sido removido ou ter saído da sua lista." † and the list reloads.
- **409:** shared copy. "Recarregar" brings the current version and drops what was typed, so with changes that are not saved it asks "Descartar o que você digitou?" first. "Continuar editando" keeps the text and the notice. The sheet closes only after the reading: until then the button says "Recarregando…" and nothing is sent. When the reading fails, the sheet stays with what was typed and says "Não foi possível recarregar. Tente de novo."

## Keyboard

Tab order: header → book → period → navigation → content → pagination. Sheets trap focus and close with Esc. No single-letter shortcuts and no drag. Results of actions are announced through the toast (`role="status"`).
