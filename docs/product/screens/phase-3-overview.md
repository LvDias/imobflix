# Resumo (`/financeiro`)

Uses `phase-3-shared.md`.

## Purpose

Answer "how did this month go, and the year?" as a statement the broker can check line by line, like the spreadsheet did.

## Content, in order

1. `FinanceHeader` with month and year; `h1` "Resumo". Actions: "Novo lançamento" (primary), "Importar extrato" and "Mais ações", the same as in `phase-3-entries.md`. The first and the last are links that open Lançamentos with the sheet already open.
2. **Statement "Dezembro de 2026"** (`Statement`): the lines add up from top to bottom.

| Line | Note |
|---|---|
| "Receitas" | + |
| "Gastos" | − |
| **"Resultado"** | bold, top border. Help: "Receitas menos gastos." |
| "Investimentos" | − |
| "Resgates" | + |
| "Aportes" | + |
| "Retiradas" | − |
| **"Saldo do mês"** | bold, top border. Help: "Resultado, menos investimentos e retiradas, mais resgates e aportes." |
| "Saldo acumulado" | bold. Help: "Saldo inicial de 2026 mais o saldo de cada mês até aqui." |

   Each line has Total and Efetivado. **Every number is a link to the entries that form it** (criterion 28), in the same period: group lines filter by `grupo`; Resultado by `grupo=receita,gasto`; Saldo do mês has no group; the Efetivado number adds `situacao=efetivado` and the Total number `situacao=contados` (all but Cancelado). "Saldo acumulado" links to Fluxo de caixa. Links look like links on hover and focus, have at least 24 px of height and are named "Gastos, total, menos R$ 3.200,00, ver lançamentos". The help is visible text, not a tooltip.
3. **Statement "Ano de 2026"**: the same lines for January to December. "Saldo inicial" is a line above "Saldo acumulado", and the last line is "Saldo no fim do ano". Its links use `mes=todos`.
4. **Chart "Receitas e gastos por mês"**: grouped bars, 12 months of the year. The open month has its label in bold.
5. **"Gastos por categoria"** of the month: `<ol>`, largest first: category, amount, share of the month's expenses, and a bar in `chart-2`. The first 8, then "Outras ({N})". It is already text, so it has no table button. Each links to the entries of that category.

**Opening balance in use** (criterion 15), under the "Saldo inicial" line of the year, with the link "Alterar" → `/financeiro/ajustes?secao=saldo-inicial`: typed, "Informado por você."; carried, "Veio do saldo de dezembro de 2025."; none, "Sem saldo anterior: a conta parte de zero."

## Layout

- **360 px:** one column in the order above. Statement as a `<dl>`: label left, total right, Efetivado under it. Chart 200 px high, months as J F M…, tooltip on tap.
- **≥ lg:** month and year statements side by side; chart and categories side by side below.

## States

- **Loading:** 9 skeleton lines per statement, chart block, 5 category lines.
- **Empty month:** the statement shows zeros (the accumulated balance still matters). In place of the categories: "Nenhum gasto neste mês."
- **Empty book (no entry ever):** above the statement, "Este livro ainda está vazio", "Registre o primeiro lançamento ou importe o extrato do banco, em OFX ou CSV.", buttons "Novo lançamento" and "Importar extrato". The chart is not rendered.
- **Error:** per block: "Não foi possível carregar o resumo."

## Screen readers

From md each statement is a `<table>` with `<caption>` (the period) and row headers. On the phone the value is read "Gastos, menos R$ 3.200,00, efetivado menos R$ 2.900,00".
