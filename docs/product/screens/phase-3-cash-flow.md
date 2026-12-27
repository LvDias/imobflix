# Fluxo de caixa (`/financeiro/fluxo-de-caixa`)

Uses `phase-3-shared.md`.

## Purpose

See the twelve months of a year side by side and where the balance is heading.

## Content

1. `FinanceHeader` with **year only**; `h1` "Fluxo de caixa".
2. **Chart "Saldo acumulado em 2026"**: one line in `chart-3`, 12 points, a zero line in `input` when any month is negative.
   Under it: "Só entra o que já é lançamento. Cobranças ainda não pagas e comissões a revisar não aparecem aqui."
3. **Table**, one row per month from "Janeiro" to "Dezembro": "Receitas", "Gastos", "Resultado", "Investimentos", "Resgates", "Aportes", "Retiradas", "Saldo do mês", "Acumulado". Above January, the row "Saldo inicial"; at the end, the row "Total do ano" (the accumulated column repeats December).
   - Radio group above it, "Mostrar": "Total" / "Só efetivado" (`?valores=efetivado`). Two numbers per cell in ten columns would be unreadable, so here the person chooses, and the caption says which one is on screen. The chart follows the same choice.
   - The month name links to that month's Resumo. The current month has "(mês atual)" in muted text. Future months show whatever is already recorded.

## "Baixar em planilha" †

A button beside "Mostrar", which it follows; below it on the phone. Same file, same rules for texts and money, and no audit either, as in `phase-3-entries.md`.

1. **What goes:** the table of the year on the screen, also on the phone, where it is a list: "Saldo inicial", the twelve months and "Total do ano".
2. **Columns,** in the order of the table: "Mês", "Saldo do mês", "Acumulado", "Receitas", "Gastos", "Resultado", "Investimentos", "Resgates", "Aportes", "Retiradas". Gastos, Investimentos and Retiradas are negative, as on the screen. "Saldo inicial" fills only "Acumulado".
3. **After an empty line:** "Período: 2026.", "Total, com o efetivado e o que está aguardando." or "Só o efetivado.", and "Livro: {nome}".
4. **Name:** `imobflix-fluxo-de-caixa-de-2026.csv`.
5. **It reads nothing again:** the file has the numbers on the screen, at once. There is no button before the first ones arrive, nor after a failure; while another year loads, it is still the file of the year on the screen. A year without entries has the zeros of the table.
6. **Who may:** whoever opens the book.

## Layout

- **360 px:** instead of the table, a list of 12 rows with the month, "Saldo do mês" and "Acumulado". Each row is a button (`aria-expanded`) that opens the other seven values under it. The current month starts open. The open part follows "Mostrar" too, so its values add up to the closed row: with "Total", each value has "Efetivado:" under it only when that one is different; with "Só efetivado", there is only that one.
- **≥ md:** table inside its own `overflow-x-auto` container, focusable and named, with the month column fixed on the left.

## States

- **Loading:** chart block and 12 skeleton rows.
- **Opening balance:** the row says which one is in use, with the texts and the link of `phase-3-overview.md`.
- **Year with no entries:** the table shows zeros; the chart is replaced by "Sem lançamentos em {ano}."
- **Error:** "Não foi possível carregar o fluxo de caixa."
