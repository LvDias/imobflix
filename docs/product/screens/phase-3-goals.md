# Metas (`/financeiro/metas`)

Uses `phase-3-shared.md`.

## Purpose

Compare each category's spending with its monthly limit, and see how many months of expenses are kept in reserve.

## Monthly goals

`FinanceHeader` with month; `h1` "Metas"; `h2` "Metas do mês"; button "Definir meta".

- **Summary:** "Gasto nas categorias com meta: R$ 4.200,00 de R$ 5.000,00."
- **List**, in the order Estourou, Atenção, Dentro da meta, then by the highest percentage. Each: category, "Restam R$ 160,00" or "R$ 120,00 acima da meta" in evidence, the badge only of Estourou and Atenção, `Meter` and "R$ 840,00 de R$ 1.000,00". Screen readers also hear "84,0%", which the bar draws. What was settled is in Lançamentos. The status comes from the total, which includes Aguardando; the help under the summary says so: "O que está aguardando já conta."
- Exactly 100% is Atenção with "Restam R$ 0,00".
- The category links to its entries of the month. "Editar" opens the sheet.
- **"Sem meta":** categories with spending in the month and no goal, closed behind "Ver gastos sem meta ({N})", each with "Definir meta".

**Sheet "Definir meta":** "Categoria" (expense categories without a goal; fixed text when editing) and "Limite por mês". Help: "Vale a partir de dezembro de 2026, até você mudar. Os meses anteriores não mudam." (the month open on the page). Editing has "Remover meta": `ConfirmDialog` "Remover a meta?", "A categoria deixa de ser acompanhada a partir de dezembro de 2026. Os gastos continuam registrados.", "Remover meta".

## Reserve

`h2` "Reserva". It does not follow the month chosen above: "Situação de hoje."

- "R$ 18.000,00 guardados", `Meter`, "Meta: R$ 30.000,00, o equivalente a 6 meses de gastos." and "Hoje cobre 3 meses e meio" (rounded down to half a month; under half a month, "Hoje cobre menos de meio mês").
- "Faltam R$ 12.000,00" or `CircleCheck` "Meta atingida".
- How it is counted, closed behind "Como esta conta é feita" †: "Conta os investimentos de baixo risco, menos os resgates, efetivados até hoje. Gasto médio usado: R$ 5.000,00 por mês, dos últimos 12 meses completos." ("dos {N} meses completos deste livro" in a newer book). The amount saved never shows below zero (criterion 95).
- "Alterar meta": sheet with "Meses de gastos" (number, 1 to 60; starts at 6).
- **No complete month yet** (criterion 55): "Ainda não dá para calcular a meta. Ela aparece depois do primeiro mês completo de gastos." with the amount saved and no bar.
- **Nothing saved:** `R$ 0,00` and "Nada guardado em investimentos de baixo risco hoje. Lance um para ele contar na reserva." The same text serves who never invested and who redeemed everything.

## Layout

360 px: one column, goals then reserve. ≥ lg: goals take two thirds, reserve is a card on the right.

## States

- **Loading:** 5 skeleton rows and the card.
- **No goals:** icon `Target`, "Nenhuma meta definida", "Escolha uma categoria de gasto e um limite por mês.", button "Definir meta".
- **Error:** "Não foi possível carregar as metas." / "Não foi possível carregar a reserva."
