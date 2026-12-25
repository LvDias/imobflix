# Resumo (`/financeiro`)

Uses `phase-3-shared.md`.

## Purpose

Answer first "how much did I receive this month, how much is missing, and what is left over?", then "how did this month go, and the year?" as a statement the broker can check line by line, like the spreadsheet did.

## Content, in order

1. `FinanceHeader` with month and year; `h1` "Resumo". Actions: "Novo lançamento" (primary), "Importar extrato" and "Mais ações", the same as in `phase-3-entries.md`. The first and the last are links that open Lançamentos with the sheet already open.
2. **Commissions to review**, a neutral note outside the block of the summary: "1 comissão a revisar ainda não entra em nenhum livro." or "{N} comissões a revisar ainda não entram em nenhum livro.", with "Revisar comissões" → `/financeiro/comissoes`. Only in a PJ book, or when the person sees none, and only when there is something to review. It uses the count the menu has already read; while that loads or if it fails, nothing shows.
3. **Income card**, a `<dl>`: "Recebido em dezembro de 2026" (settled income, `situacao=efetivado`) and "Ainda a receber em dezembro de 2026" (counted minus settled, `situacao=aguardando`), both links with `grupo=receita`, without a sign, named "Recebido em dezembro de 2026, R$ 12.100,00, ver lançamentos". Then "Sobrou em dezembro de 2026" †, or "Faltou em dezembro de 2026" † when it is negative, without a sign: the Efetivado number of "Saldo do mês", not of "Resultado", which does not take out investments and withdrawals yet. It links to the settled entries of the month. Under the three: "O que sobrou é o Saldo do mês só com o que já foi efetivado: as entradas menos as saídas. Não é o saldo do banco: a compra no cartão só conta quando a fatura é paga." † With "Faltou", it starts with "O que faltou é o Saldo do mês só com o que já foi efetivado: as saídas passaram das entradas." † When the month has expenses in Aguardando, a link to them: "Gastos aguardando: R$ 300,00" †. Below a border, "Ver tudo o que falta receber em 2026 (R$ 9.000,00)", with `mes=todos`, only when the year has something to receive. From January to March, in the current year, also "Ver se ficou algo a receber ou a pagar em 2026" †, to the entries in Aguardando of the whole year before, of every group: on January 1 what was left waiting in December leaves every number of this page, and many still wait for it some weeks later. It has no amount, and does not say that there is something, because the page does not read the other year. Not shown in a book that never had an entry.
Below the card, "Em detalhe" †: the blocks 4 to 7 are closed rows (`RecordRows`) that say their result, with "Abrir tudo". What was opened stays open when the month changes and when the person comes back from the entries.

| Closed row | What it says |
|---|---|
| "Dezembro de 2026" | "Saldo com o que está aguardando: R$ 8.900,00" †, or "Saldo: R$ 8.900,00" † when no line of the statement has anything waiting, and not only when the two balances are the same: R$ 1.000,00 to come in and R$ 1.000,00 to go out add up to nothing. The card above has only what was settled, so the row says why its number is another |
| "Gastos por categoria" | "Maior: Aluguel, R$ 2.000,00" †, or "Nenhum gasto neste mês" |
| "Ano de 2026" | the same as the month, with the balance of the year |
| "Receitas e gastos por mês" | "2026". The year and the drawing are read only when it opens |

Open, each starts with "O total soma o que já foi efetivado e o que está aguardando.", because the Painel adds up only what was settled.

4. **Statement "Dezembro de 2026"**: the lines add up from top to bottom. Investimentos, Resgates, Aportes and Retiradas with zero in both columns have no line: "Sem movimento: Resgates, Aportes." † below.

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

   Each line has Total and Efetivado. **Every number is a link to the entries that form it** (criterion 28), in the same period: group lines filter by `grupo`; Resultado by `grupo=receita,gasto`; Saldo do mês has no group; the Efetivado number adds `situacao=efetivado` and the Total number `situacao=contados` (all but Cancelado). "Saldo acumulado" links to Fluxo de caixa. Links look like links on hover and focus, have at least 24 px of height and are named "Gastos, total, menos R$ 3.200,00, ver lançamentos". The help of a line is text inside the open row, not a tooltip.
5. **Statement "Ano de 2026"**: the same lines for January to December. "Saldo inicial" is a line above "Saldo acumulado", and the last line is "Saldo no fim do ano". Its links use `mes=todos`.
6. **Chart "Receitas e gastos por mês"**, the last row: grouped bars, 12 months of the year. The open month has its label in bold.
7. **"Gastos por categoria"** of the month, the row after the month: `<ol>`, largest first: category, amount, share of the month's expenses, and a bar in `chart-2`. The first 8, then "Outras ({N})". It is already text, so it has no table button. Each links to the entries of that category; what was settled of it is there.

**Opening balance in use** (criterion 15), under the "Saldo inicial" line of the year, with the link "Alterar" → `/financeiro/ajustes?secao=saldo-inicial`: typed, "Informado por você."; carried, "Veio do saldo de dezembro de 2025."; none, "Sem saldo anterior: a conta parte de zero." This last one, with "Alterar", is also under the "Saldo acumulado" of the month, for who opens only the month.

## Layout

- **360 px:** one column in the order above. In the income card, label above and amount below; side by side from md. Statement as a `<dl>`: label left, total right, Efetivado under it. Chart 200 px high, months as J F M…, tooltip on tap.
- **≥ lg:** the same rows. The statements and the categories take up to 768 px, so that a number stays near its name.

## States

- **Loading:** the income card, at its height with the link of the year, one block for the rows.
- **Empty month:** the statement shows zeros (the accumulated balance still matters). In the categories: "Nenhum gasto neste mês."
- **Empty book (no entry ever):** above the rows, "Este livro ainda está vazio", "Registre o primeiro lançamento ou importe o extrato do banco, em OFX ou CSV.", buttons "Novo lançamento" and "Importar extrato". The chart is not rendered.
- **Error:** per block: "Não foi possível carregar o resumo." The row of the chart stays.

## Screen readers

From md each statement is a `<table>` with `<caption>` (the period) and row headers. On the phone the value is read "Gastos, menos R$ 3.200,00, efetivado menos R$ 2.900,00".
