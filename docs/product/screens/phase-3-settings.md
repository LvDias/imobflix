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

A section has the link "← Ajustes" and, except for Livros, the book picker. At ≥ lg the rows become a list on the left (240 px) and the section opens on the right.

## Books and access

- **Row:** name, "Empresa (PJ)" / "Pessoal (PF)", and, for the Titular, "Só você" or "Você e mais 2 pessoas". Others see only the books they have, with no management buttons.
- **"Criar livro"** (Titular only; `&novo=1` opens it). Sheet: under the title, "Um livro reúne os lançamentos da empresa ou os pessoais. Você pode ter mais de um."; radio group "Tipo" (no preselection; Empresa (PJ): "Para o dinheiro do trabalho. As comissões dos seus negócios só entram aqui, mesmo que você trabalhe sem empresa aberta."; Pessoal (PF): "Para as contas da casa e da família."), "Nome do livro" (starts as "Empresa" or "Pessoal"), and "Categorias sugeridas": checkboxes by group, all ticked, closed behind "Ver as {N} categorias". The type cannot change later, and says so: "Não dá para mudar o tipo depois." Text: "Você pode mudar as categorias quando quiser. Só você verá este livro até liberar o acesso." Toast "Livro criado.", then its Resumo. From Comissões (`&novo=comissoes`) "Empresa (PJ)" starts chosen and can be changed; a book of this kind goes back to Comissões.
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

## Removing

Accounts, cards, categories and subcategories: "Excluir", with `ConfirmDialog` "Excluir {nome}?".

- Never used: "Ele sai das listas."
- Already used: "Os lançamentos antigos continuam com {nome}, que não aparece mais para novos lançamentos."
- Card with entries Aguardando (409): "Este cartão tem lançamentos aguardando. Registre o pagamento das faturas antes de excluir."

## Finance records in Auditoria

`/configuracoes/auditoria` (`audit-list.md`) keeps its layout. Finance records reach only the Titular (criterion 8); an administrator gets a list and a total without them, and no message about it, since a "hidden records" note would itself reveal activity.

Labels for the "Entidade" column: Livro, Acesso ao livro, Conta bancária, Cartão, Categoria, Subcategoria, Saldo inicial, Lançamento, Transferência, Pagamento de fatura, Cobrança, Meta, Meta de reserva, Dívida de cartão, Empréstimo, Bem, Importação de extrato, Comissão.

## States

- **Loading:** 5 skeleton rows per section.
- **Empty:** "Nenhuma conta bancária", "Cadastre a conta do seu banco. Depois, você pode importar o extrato dela, em OFX ou CSV.", "Nova conta bancária" (with an account, "Importar extrato", an `outline` link, is beside it; full width, one under the other, below md) / "Nenhum cartão", "Cadastre um cartão para acompanhar faturas e limite.", "Novo cartão" / "Nenhum saldo inicial informado."
- **Not the Titular on `&novo=1`:** the sheet does not open; the section shows normally.
- **Error:** "Não foi possível carregar os ajustes."
