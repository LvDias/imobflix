# Ajustes do financeiro (`/financeiro/ajustes`)

Uses `phase-3-shared.md`.

## Purpose

Set up books, who sees each one, bank accounts, cards, categories and the opening balance. Rarely opened, so it lives inside "Mais".

`h1` "Ajustes do financeiro". Sections in the URL (`?secao=`). Without it: a list of rows like Configurações, icon, name, description:

| Row | `secao` | Description |
|---|---|---|
| "Livros e acesso" | `livros` | "Seus livros e quem pode ver cada um." |
| "Contas bancárias" | `contas` | "De onde sai e onde entra o dinheiro." |
| "Cartões" | `cartoes` | "Limite, fechamento e vencimento." |
| "Categorias" | `categorias` | "Como você organiza receitas e gastos." |
| "Saldo inicial" | `saldo-inicial` | "Quanto havia no começo de cada ano." |

With `ACCOUNT_BALANCES_ENABLED`, after "Contas bancárias": "Saldo das contas" †, `saldo-das-contas`, "Quanto há em cada conta, e se bate com o banco." †

A section has the link "← Ajustes" and, except for Livros, the book picker. At ≥ lg the rows become a list on the left (240 px) and the section opens on the right.

## Books and access

- **Row:** name, "Empresa (PJ)" / "Pessoal (PF)", and, for the Titular, "Só você" or "Você e mais 2 pessoas". Others see only the books they have, with no management buttons.
- **"Criar livro"** (Titular only; `&novo=1` opens it). Sheet: under the title, "É onde você anota o que entra e o que sai. Você pode ter um da empresa e um pessoal."; radio group "Tipo" (no preselection; Empresa (PJ): "Para o dinheiro do trabalho. As comissões dos seus negócios só entram aqui, mesmo que você trabalhe sem empresa aberta."; Pessoal (PF): "Para as contas da casa e da família."), "Nome do livro" (starts as "Empresa" or "Pessoal"), and "Categorias sugeridas": checkboxes by group, all ticked, closed behind "Categorias ({N})" †. The type cannot change later, and says so: "Não dá para mudar o tipo depois." Text: "Você pode mudar as categorias quando quiser. Só você verá este livro até liberar o acesso." Toast "Livro criado.", then its Resumo. From Comissões (`&novo=comissoes`) "Empresa (PJ)" starts chosen and can be changed; a book of this kind goes back to Comissões.
- **"Gerenciar"** (Titular only). Sheet: "Nome do livro" and the fieldset "Quem pode ver e lançar neste livro": one checkbox per member who has finance access, with name and role. Text: "Quem tem acesso pode ler, criar, alterar e excluir lançamentos." The Titular is fixed text, "Você (sempre tem acesso)". A member without finance access is not listed: "Não encontrou alguém? Libere o financeiro em Membros." with a link.
  - Personal book with someone being ticked: "Este é um livro pessoal. A pessoa verá seus gastos, dívidas e patrimônio."
  - One button, "Salvar". Toast "Livro atualizado."
- **"Excluir livro"** (after a border): `ConfirmDialog` "Excluir {nome}?", "O livro sai da lista para todos, e não dá para desfazer. Só um livro vazio pode ser excluído.", "Excluir livro". Only an empty book can go (criterion 14); otherwise (409): "Este livro já tem registros e não pode ser excluído."

## Bank accounts

Row: name, bank. Sheet: "Nome da conta bancária", "Banco (opcional)", "Últimos 4 dígitos (opcional)". Help: "Só os 4 últimos, para você reconhecer a conta. Nunca pedimos o número inteiro." More than 4 digits: "Informe só os 4 últimos dígitos." Repeated name: "Já existe uma conta bancária com este nome."

## Cards

Row: name, limit, closing and due days. Sheet: "Nome do cartão", "Limite", "Dia do fechamento", "Dia do vencimento" (1 to 31). "Últimos 4 dígitos (opcional)", with the same help and error as the accounts. Help on the name: "Use um apelido, como Cartão Azul." Changing the days: "Vale para as próximas faturas. As já fechadas não mudam."

## Categories

- One block per group (Receita, Gasto, Investimento, Resgate, Aporte, Retirada), each with its categories and the subcategories under them. `h2` "Subcategorias para todas as categorias" at the end.
- "Nova categoria": "Nome", "Grupo". "Nova subcategoria": "Nome", "Categoria" with the option "Todas as categorias".
- In the Investimento and Resgate groups, the field "Risco" (Alto, Médio, Baixo). Investimento: "Os de baixo risco formam a sua reserva." Resgate: "Use o mesmo risco do investimento. O resgate diminui o total desse risco."
- In a category with entries, group and risk are text, not fields: "Esta categoria tem lançamentos. O grupo e o risco não mudam, porque alterariam os totais passados."
- Repeated name, ignoring case: "Já existe uma categoria com este nome."
- 360 px: groups closed behind buttons with `aria-expanded` and the count; Gasto starts open. ≥ md: all open.

## Opening balance

One row per year: amount and "Informado por você" or "Veio do saldo de dezembro de 2025" (calculated, criterion 15), with "Alterar"; plus "Informar saldo de outro ano". A typed one has "Voltar ao calculado". Sheet: "Ano", "Valor" and the radio group "O saldo era" with "Positivo" / "Negativo" (the amount itself is always positive). Text: "Quanto havia somando todas as contas bancárias deste livro em 1º de janeiro." Text under the list: "Sem um valor informado, vale o saldo de dezembro do ano anterior."

## Balance of each account, with `ACCOUNT_BALANCES_ENABLED`

Criteria in `../account-balances.md`. All the texts of this part are new †. Resumo has the link "Ver o saldo das contas" above "Em detalhe".

- **On top:** "Começa no saldo do banco que você informar e soma o que foi efetivado em cada conta depois. É diferente do Saldo acumulado, que é o resultado do livro inteiro." Button "Movimentar entre contas", only with two accounts or more.
- **Row per account:** name; "R$ 1.234,56 hoje", under it "Banco em 10/01/2026: R$ 1.000,00"; or "Informe o saldo para começar."; buttons "Informar saldo" and, with a typed balance, "Conferir saldo".
- **Changed behind the balance:** "2 lançamentos, faturas ou movimentações até 10/01/2026 foram feitos ou mudados depois que você informou o saldo. Eles não entram na conta. Se algum aconteceu depois de você olhar o banco, informe o saldo de novo."
- **Sheet "Saldo de {conta}":** "Dia" (starts today), "Saldo no banco no fim do dia, em reais", radio group "O saldo está" with "Positivo" / "Negativo". Toast "Saldo salvo." A day already typed: "O saldo deste dia já foi informado. Use Alterar na lista.", or, when it is older than the 12 of the list, "Este dia já tem outro saldo informado. Escolha outro dia."
- **"Saldos informados"**, folded in the row of the account, with "Último em 10/01/2026": the 12 newest, each with "Alterar", which opens the same fields with the day fixed and "Excluir": "Excluir o saldo de 10/01/2026?", "A conta volta ao saldo informado antes deste, se houver um." Toast "Saldo excluído."
- **Sheet "Conferir {conta}":** the same fields and "Conferir". The result, focused: "Bate com o banco.", or "O banco tem R$ 50,00 a mais que o Imobflix." / "a menos"; then the lines "Saldo em {dia}", "Entrou", "Saiu", "Faturas pagas", "Recebido de outra conta sua", "Enviado para outra conta sua", "Pelo Imobflix", "Pelo banco"; then "O que pode explicar", with each entry linked to its month in Lançamentos and its reason: "Efetivado sem conta bancária", "Ainda aguardando", "Pode estar repetido, ou não ter saído no banco", "Feito ou mudado depois do saldo informado", "Excluído depois do saldo informado" (without a link), and "Mesmo valor da diferença" when it is so. More than 50: "Mostrando 50 de 73 lançamentos." None: "Nenhum lançamento explica sozinho." Always, with a difference: "Pode faltar um lançamento, ou uma movimentação entre as suas contas. O Imobflix não cria nada por conta própria." Last, "Usar o saldo do banco", which saves it as a typed balance: "O novo saldo passa a valer a partir deste dia. A diferença continua sem explicação.", or, with a newer balance typed, "O saldo de hoje não muda: ele começa no que você informou em 10/01/2026. A diferença continua sem explicação."
- **Sheet "Movimentar entre contas":** "Sai de", "Entra em", "Dia", "Valor em reais". "Não é receita nem gasto: só muda o dinheiro de lugar." "Se os extratos das duas contas já foram importados com este valor, não registre de novo." † The same account twice: "Escolha duas contas diferentes." Toast "Movimentação salva." With a day that the typed balance of one of the two has already: "Movimentação salva. O saldo de {conta} não muda, porque o que você informou já conta este dia."
- **"Entre as suas contas":** the movements, newest first, 20 per page, "Conta A para Conta B", day and amount, with "Excluir": "Excluir esta movimentação?", "O saldo de cada conta só muda se o dia dela for depois do último saldo que você informou. Nenhum lançamento é alterado." Toast "Movimentação excluída."
- **No account:** "Nenhuma conta bancária", with a link to "Contas bancárias".
- **Error:** "Não foi possível carregar os saldos."

## Removing

Accounts, cards, categories and subcategories: "Excluir", with `ConfirmDialog` "Excluir {nome}?".

- Never used: "Ele sai das listas."
- Already used: "Os lançamentos antigos continuam com {nome}, que não aparece mais para novos lançamentos."
- Card with entries Aguardando (409): "Este cartão tem lançamentos aguardando. Registre o pagamento das faturas antes de excluir."

## Finance records in Auditoria

`/configuracoes/auditoria` (`audit-list.md`) keeps its layout. Finance records reach only the Titular (criterion 8); an administrator gets a list and a total without them, and no message about it, since a "hidden records" note would itself reveal activity.

Labels for the "Entidade" column: Livro, Acesso ao livro, Conta bancária, Cartão, Categoria, Subcategoria, Saldo inicial, Lançamento, Transferência, Pagamento de fatura, Cobrança, Meta, Meta de reserva, Dívida de cartão, Empréstimo, Bem, Importação de extrato, Comissão, Saldo de conta †, Movimentação entre contas †.

## States

- **Loading:** 5 skeleton rows per section.
- **Empty:** "Nenhuma conta bancária", "Cadastre a conta do seu banco. Depois, você pode importar o extrato dela, em OFX ou CSV.", "Nova conta bancária" (with an account, "Importar extrato", an `outline` link, is beside it; full width, one under the other, below md) / "Nenhum cartão", "Cadastre um cartão para acompanhar faturas e limite.", "Novo cartão" / "Nenhum saldo inicial informado."
- **Not the Titular on `&novo=1`:** the sheet does not open; the section shows normally.
- **Error:** "Não foi possível carregar os ajustes."
