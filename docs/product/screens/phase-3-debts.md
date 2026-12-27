# Dívidas (`/financeiro/dividas`)

Uses `phase-3-shared.md`.

## Purpose

Show what is owed, which card debt to clear first and how much an extra payment saves.

`FinanceHeader` without period; `h1` "Dívidas". First line: "Total em dívidas: R$ 42.300,00", with "Cartões R$ 6.300,00 · Empréstimos R$ 36.000,00".

## Card debts

`h2` "Dívidas de cartão". Text: "Saldos de cartão que ficaram para trás e geram juros. As faturas em dia ficam em Cartões." Button "Nova dívida".

**Simulator**, below the list, so what is owed is read first:

- In sight: the result or the current pace (next item). Below it, the closed line "E se você pagar mais por mês?" † (`Fold`), saying "Simule um pagamento extra. Nada é salvo." † or, with an extra, "Com R$ 300,00 a mais por mês" †. It holds the field, "Simular" and the rule of where the extra goes, and it starts open when the address brings a valid `?extra=`. Closing it keeps the result and what was typed.
- "Pagamento extra por mês" (`MoneyField`, optional) and the button "Simular". It never saves anything: "É só uma simulação." The value goes in the URL (`?extra=` in cents).
- Result, announced politely: "Pagando R$ 300,00 a mais por mês, você quita em 14 meses em vez de 26 e economiza R$ 1.830,00 em juros." Without an extra: "No ritmo atual, você quita tudo em 26 meses e paga R$ 3.900,00 de juros." With one, below the result: "A lista acima mostra o ritmo atual, sem o extra." †
- Text: "O extra vai primeiro para a maior taxa. Quando uma dívida acaba, o valor dela passa para a próxima."

**List** in payment order, highest rate first (on a tie, the lowest balance), as an `<ol>` with the number in sight: name, "Saldo R$ 4.000,00", "Taxa 12,5% ao mês", "Pagamento R$ 600,00 por mês", "Quita em 11 meses (novembro de 2027)", "Juros até o fim: R$ 2.100,00". The first has the badge "Pague esta primeiro".

- **Payment does not cover the interest:** `CircleAlert` in `destructive`, "Não quita com o pagamento atual." in place of term and interest. It covers both a payment smaller than the interest and a plan longer than 600 months. The totals then say "Uma das dívidas não quita com o pagamento atual." and show no term.
- 360 px: stacked. ≥ md: table "Ordem", "Dívida", "Saldo", "Taxa ao mês", "Pagamento", "Quita em", "Juros".

**Sheet:** "Nome da dívida", "Cartão (opcional)", "Saldo devedor", "Taxa de juros ao mês (%)" (0 is accepted), "Pagamento por mês". Help on the balance: "Atualize quando receber a fatura. O sistema não calcula os juros do mês sozinho." Always visible under the section heading: "Ao pagar, lance como gasto só os juros e atualize o saldo aqui. As compras já foram contadas quando você as lançou." "Excluir dívida": `ConfirmDialog` "Excluir a dívida?", "Ela sai do total e do patrimônio. Os lançamentos não mudam.", "Excluir dívida".

## Loans

`h2` "Empréstimos e financiamentos". Button "Novo empréstimo".

**Each:** name, "Saldo devedor R$ 36.000,00", "Próxima: 10/01/2027 · R$ 1.200,00" † and "Registrar parcela paga". How many were paid, the total and the rate are in the sheet that the name opens. Help once under the heading: "Com taxa, o saldo é o valor de hoje das parcelas que faltam; o banco pode cobrar outro para quitar. Sem taxa, é a soma delas."

**Sheet:** "Nome", "Valor da parcela", "Total de parcelas", "Parcelas já pagas" (starts at 0), "Vencimento da próxima parcela", "Taxa de juros ao mês (%) (opcional)". More paid than total: "Não pode passar do total de parcelas." When the date is the last day of a month with fewer than 31 days, "Dia do vencimento" appears below it, required: "Dia 28" to "Dia 31", from the day typed on, with nothing chosen in a new loan and the saved day in an existing one. Help: "É o dia nos outros meses. Nos mais curtos, vale o último dia." Error: "Escolha o dia do vencimento." A new date that no longer fits the day goes back to "Escolha", and a hidden field sends nothing. A new loan has two steps (`FormSteps`, as in `properties.md`, section 2): "O empréstimo" † with the name, the installment and the rate, "Parcelas e vencimento" † with the rest. An existing one is in one page, without steps.

**"Registrar parcela paga"** (sheet): "Parcela 13 de 48", "Valor pago" (starts at the installment), "Data do pagamento" (help "O dia em que o dinheiro saiu da conta." †), "Categoria" (expense; starts on "Amortização" when it exists). Text: "Cria um gasto e reduz o saldo devedor." and "Se esta parcela já entrou pela importação do extrato, não registre de novo: edite o empréstimo, mude “Parcelas já pagas” para 13 e atualize “Vencimento da próxima parcela”." † (the last one has no next due date to update). Toast "Parcela registrada. Faltam 35." The last one: "Parcela registrada. Empréstimo quitado." "Desfazer última parcela" follows the same pattern as in Cobranças, last one first. If someone else has just recorded the same one (409): "Esta parcela já foi registrada." and the sheet reloads. **Known limit:** only the number is compared. With the installment of the loan changed meanwhile in another place, the amount on the sheet is the one recorded.

With changes that are not saved, "Desfazer última parcela" is not there, and "Salve ou cancele as mudanças para desfazer uma parcela registrada." takes its place. What is typed while the undoing is on its way is kept as in the sheet of a charge (`phase-3-charges.md`, "What was typed is never thrown away by an action"), with "O empréstimo mudou, e o que você digitou não pode mais ser salvo aqui. Copie o que precisar, feche e confira em Dívidas." †

Paid-off loans go under "Quitados ({N})", closed by default.

## States

- **Loading:** total, 3 skeleton rows per section.
- **No card debt:** "Nenhuma dívida de cartão." and the simulator is not rendered. **No loan:** "Nenhum empréstimo." Each with its button. With neither, the total shows `R$ 0,00`.
- **Simulation error:** in place of the result, shared network copy; the list stays.
- **Error:** per section: "Não foi possível carregar as dívidas." / "…os empréstimos."
