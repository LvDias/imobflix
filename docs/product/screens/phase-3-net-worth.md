# Patrimônio (`/financeiro/patrimonio`)

Uses `phase-3-shared.md`.

## Purpose

Show what the person or company owns, minus what it owes, today.

## Content

`FinanceHeader` without period; `h1` "Patrimônio"; description "Situação de hoje."

1. **Statement** (`Statement`, one value column):

| Line | Sign | Link |
|---|---|---|
| "Bens" | + | the list below |
| "Investimentos acumulados" | + | the label is plain text, and "Ver os de 2026" † beside it opens the entries of the Investimento and Resgate groups (`grupo=investimento,resgate&situacao=efetivado&mes=todos&ano=2026`): the current year, and in January the year before. The number adds up every year and the list shows one, so the link says which |
| "Dívidas de cartão" | − | `/financeiro/dividas` |
| "Empréstimos" | − | `/financeiro/dividas` |
| **"Patrimônio líquido"** | | bold, top border |

   Help, always on sight: "Não entram o saldo das contas bancárias nem as faturas de cartão em aberto." † Folded behind "Como os investimentos são contados" †, which says "O investido menos o resgatado." † while closed: "Os investimentos são o que você investiu menos o que resgatou, efetivado até hoje neste livro. Rendimentos não entram." The accumulated of each risk never goes below zero, before the risks are added up (criterion 95). Negative: minus and `text-destructive`, with "Suas dívidas são maiores que seus bens e investimentos."
2. **`h2` "Bens"**, button "Novo bem". List, highest value first: name, type, value, "Avaliado em 10/12/2026". ≥ md: table.

**Sheet:** "Nome do bem", "Tipo" (Imóvel, Veículo, Equipamento, Outro), "Valor estimado", "Data da avaliação", "Observação (opcional)". Help on the value: "Quanto você acha que vale hoje." If the asset has a loan: "Cadastre o financiamento em Dívidas. Aqui entra o valor cheio do bem." "Excluir bem": `ConfirmDialog` "Excluir o bem?", "Ele sai do patrimônio. Os lançamentos não mudam.", "Excluir bem".

These assets are the person's own. They have nothing to do with the listings in Imóveis; the page says "Bens da empresa ou seus, não os imóveis que você anuncia."

## Layout

360 px: statement, then list. ≥ lg: statement on the left, `max-w-md`; list on the right.

## States

- **Loading:** 5 lines and 3 rows.
- **No assets:** the statement still shows; in the list: icon `Landmark`, "Nenhum bem cadastrado", "Inclua imóveis, veículos e equipamentos para calcular o patrimônio.", button "Novo bem".
- **Error:** "Não foi possível carregar o patrimônio." / "Não foi possível carregar os bens."
