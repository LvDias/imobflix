# Cobranças (`/financeiro/avisos`) and "Cobranças a vencer" on Início

Uses `phase-3-shared.md`.

## Purpose

Never miss a recurring bill, and record its payment in two taps.

## Page

`FinanceHeader` without period; `h1` "Cobranças"; description "Cobranças que se repetem e quando pagar cada uma." Button "Nova cobrança".

**Totals**, a `<dl>`: "Em atraso" with amount and "{N} cobranças"; and, only when there is any, "Em atraso em cobranças desativadas" with the text "Fora do total acima." The two are never added together. The late amount is the number of late due dates times the reference amount: "Calculado pelo valor de referência." With nothing late in either, only "Nada em atraso." is there.

Below them, and also when there is no charge: "O que você lançou como Aguardando não aparece aqui." † and the link "Ver gastos aguardando de dezembro" †, to Lançamentos with this month, Gasto and Aguardando. **Limit:** that list also has the purchases on a card whose invoice is not paid yet.

**Lists**, each with a heading and count; an empty one is not rendered:

1. "Atrasado", oldest first
2. "Avisar", next due first
3. "Em dia"
4. "Desativadas", with "Não geram avisos, mas continuam somando atraso. Para parar a soma, encerre a cobrança."
5. "Encerradas ({N})" †, closed by default: the title itself opens it, with an arrow. Each with the late amount it had: "Encerrada em 22/12/2026 · R$ 450,00 em atraso"

A charge whose person in charge lost access to the book shows `CircleAlert` "Sem responsável" and "Os avisos vão para o titular." (criterion 50). One with notices off shows `BellOff` "Sem aviso" and stays in the normal total.

**Row:** name, badge, reference amount, "Vence em 10/01/2027", frequency. Atrasado also shows "3 em atraso · R$ 450,00". Actions: "Registrar pagamento" (not on Encerrada) and the name, which opens the sheet. 360 px: button full width under the text; on Desativadas it is inside the sheet. The list goes up to 1279 px, because the table would scroll and hide the payment button. ≥ xl: table with "Cobrança", "Situação", "Próximo vencimento", "Em atraso", "Valor", actions.

## New or edit charge (sheet)

| Field | Label | Behavior |
|---|---|---|
| `name` | "Cobrança" | help: "Exemplos: aluguel, internet, anuidade do CRECI." |
| `amount` | "Valor de referência" | "Você confirma o valor certo em cada pagamento." |
| `frequency` | radio group "Frequência": Mensal, Anual | |
| `month` | "Mês" | only for Anual |
| `due_day` | "Dia do vencimento" | 1 to 31. From 29 on: "Nos meses mais curtos, vale o último dia." |
| `notice_day` | "Dia do aviso" | 1 to 31, required and with no default. Help: "A partir deste dia, ela aparece no Início." † When it is after the due day, also: "O aviso começa no mês anterior ao vencimento." |
| `category`, `subcategory` | "Categoria", "Subcategoria (opcional)" | expense categories only |
| `method` | "Forma" | as in entries; "Cartão de crédito" asks for the card |
| `responsible` | "Responsável" | members with access to the book; starts on the person |
| `paid_until` | "Pago até (opcional)" | date, starts empty. Help: "O último vencimento já pago. O atraso é contado a partir daqui. Se ficar vazio, a conta começa no próximo vencimento." |
| `notify` | checkbox "Avisar" | starts ticked. Help: "Um e-mail por dia ao responsável, do dia do aviso até o pagamento. O e-mail não mostra valores." |

Live line above the button: "Próximo vencimento: 10/01/2027. Aviso a partir de 05/01/2027." In a charge being created with overdue cycles: "Com esta data, a cobrança já começa com 2 em atraso." In a saved one with changes, "Ao salvar, próximo vencimento: …" †, because the top of the sheet still says what is saved.

**New:** two steps (`FormSteps`, as in `properties.md`, section 2): "A conta" † with "Cobrança", the amount and "Categoria"; "Vencimento e aviso" † with the frequency, the month, the two days, "Mais detalhes" and the live line. "Subcategoria", "Forma", the card, "Responsável", "Pago até" and "Avisar" wait in "Mais detalhes", whose line says what is filled: "Pix · Ana Exemplo · Avisar por e-mail" † ("Sem aviso", and "Pago até 10/10/2026" when filled). A closed line never has the name of a customer, an owner or a tenant; the responsible is somebody of the team, and may be there. The live line stays outside it. Below it, while "Pago até" is empty, the link-like button "Já pagou este vencimento? Informe em “Pago até”." † opens the group with the focus on the field.

**Saved:** every field waits in "Dados da cobrança" †, whose closed line says "Pago até 10/10/2026 · Mensal", or "Mudanças não salvas" †, and also which category, card or responsible is not there any more. In both, an error in a field opens its group and takes the focus to it. When the due day is changed to a later one and the month of "Pago até", already paid with the day before, would be due again, below the next due date: "Dezembro já foi pago com o dia 10. Para não pagar duas vezes, mude “Pago até” para 20/12/2026." † Also in a yearly charge, and not when it changes between monthly and yearly.

## Record a payment (sheet)

Title "Registrar pagamento de {cobrança}".

- "Vencimento de 10/11/2026", with "É o mais antigo em aberto." when there is more than one.
- "Valor pago" (starts at the reference amount) and "Data do pagamento" (today), with the help "O dia em que o dinheiro saiu da conta." †, except on a credit card.
- "Cria um gasto de R$ 150,00 em {categoria} e passa ao próximo vencimento." With credit card: "Cria um gasto aguardando no Cartão Azul e passa ao próximo vencimento."
- Below it, because the expense of the statement and this one would both count, and nothing warns: "Se este pagamento já entrou pela importação do extrato, não registre de novo: edite a cobrança e mude “Pago até” para 10/11/2026." †, with the due date of this payment. Below it, "Mudar “Pago até”" † opens the charge with the focus on that field: it fills nothing and saves nothing. Not on a credit card, whose purchases are not in the statement of the bank.
- Toast: "Pagamento registrado. Próximo vencimento: 10/12/2026." Still overdue: "Pagamento registrado. Ainda há 2 em atraso."

## In the sheet of a saved charge

In this order: what is due, the last payments, "Registrar pagamento", "Dados da cobrança", and what ends the charge. While the form has changes that are not saved, "Registrar pagamento", "Desfazer último pagamento", "Desativar" and "Encerrar" are not there, and in the place of the first: "Salve ou cancele as mudanças para registrar ou desfazer pagamentos, desativar ou encerrar."

**What was typed is never thrown away by an action.** With changes that are not saved:

- "Mudar “Pago até”", in the sheet of a payment, asks "Descartar o que você digitou?" first.
- An action that was already on its way does not close the sheet. If it worked, the usual notice says so. If it failed, a notice that stays until "Fechar" says why and "“Desativar” falhou. O que você digitou continua na tela." † (with the name of the action). When the answer was lost, it may have been done, so it says "Não deu para confirmar se “Desativar” foi feito. Confira em Cobranças antes de repetir. O que você digitou continua na tela." † The first two sentences are also what the sheet says when nothing was typed. On another page the notice is the same.
- The failure of an action, with its "Recarregar", leaves the sheet as soon as the person types, and does not come back.
- When the charge changed or is gone, saving would be refused, so in the place of the sentence above: "A cobrança mudou, e o que você digitou não pode mais ser salvo aqui. Copie o que precisar, feche e confira em Cobranças." † "Salvar" stays disabled, with that text as its description, and "Cancelar" still asks before it closes.
- A "Salvar" already pressed when the charge changed, or pressed after a lost answer that had been saved, is refused with "Recarregar", which asks "Descartar o que você digitou?" first (`phase-3-shared.md`).

- What is due: "Próximo vencimento: 10/10/2026" †, "3 em atraso · R$ 450,00" when there is any, and "Pago até 10/09/2026" or "Pago até: não informado" †.
- "Últimos pagamentos": the last one in sight and the other 4 in the line "Pagamentos anteriores" † (all in sight in an ended charge). When they cannot be read, it says so, and never that there is none. The last 5, with due date, payment date and amount, each linking to its entry. On the first: "Desfazer último pagamento": `ConfirmDialog` "Desfazer o último pagamento?", "O gasto de R$ 150,00 será excluído e a cobrança volta ao vencimento de 10/11/2026.", "Desfazer pagamento". When that expense is in a paid invoice (409): "Este gasto está em uma fatura paga. Desfaça o pagamento da fatura primeiro." with the link.
- "Desativar": `ConfirmDialog` "Desativar a cobrança?", "Você para de receber avisos, mas o atraso continua somando, em um total separado. Se ela acabou, use Encerrar.", "Desativar cobrança". A disabled one has "Reativar", with no confirmation.
- "Encerrar" (destructive): `ConfirmDialog` "Encerrar a cobrança?", "Ela para de somar hoje e sai dos totais. Há R$ 450,00 em atraso, que ficam só no histórico. Não dá para reabrir. Os pagamentos já registrados continuam." (without a late amount, the second sentence is left out), "Encerrar cobrança".

## States

- **Loading:** totals and 5 skeleton rows.
- **No charge:** icon `BellRing`, "Nenhuma cobrança cadastrada", "Cadastre as contas que se repetem e receba um aviso antes do vencimento.", button "Nova cobrança".
- **Nothing overdue:** the "Em atraso" total shows `R$ 0,00` and "Nada em atraso."
- **Someone else has just recorded the same payment (409):** "Este vencimento já foi pago. Confira os últimos pagamentos." and the sheet reloads: a second click must not pay the next cycle.
- **The charge changed since the sheet was opened (409):** nothing is recorded. "Estes dados foram alterados em outro lugar. Recarregue para ver a versão atual." with "Recarregar", which closes the sheet, and the last payments in sight.
- **The answer was lost, and "Registrar pagamento" is pressed again with the same amount and date:** it answers what was recorded, with the usual notice, and there is one expense.
- **Error:** "Não foi possível carregar as cobranças."

## "Cobranças a vencer" on Início (`/`)

First block of the page for those with `finance:access` and at least one book; for the others it is not rendered. `h2` "Cobranças a vencer".

- Up to 5 active charges with notices on, in Avisar or Atrasado, oldest due date first, from **all** the person's books: name, badge, amount, "Venceu em 10/12/2026" / "Vence hoje" / "Vence em 24/12/2026", and the book's name when the person sees more than one. Button "Registrar pagamento", the same sheet as above.
- Below, with one book: "Ver todas", or "Ver todas ({N})" with more than 5. With more than one book: one link for each book that has charges here, "{livro} ({n})", with the number of that book, so that the number is what the page shows.
- **Empty:** the block is not there. After the payment of the last one, the focus goes to the title of the page. For who has no other block, Início says "Nada para mostrar no Início agora." † and "As cobranças a vencer dos livros que você acessa aparecem aqui." †, true with a book and without one.
- **Loading:** nothing, and what comes after waits. **Error:** one line, "Não foi possível carregar as cobranças." with "Tentar novamente"; the rest of Início keeps working.
- 360 px: list with the button below each text. ≥ md: one line each, inside a `Card`.
- Início keeps its title; the "Disponível em breve" placeholder leaves the page. If Phase 2 has already put blocks there, this one comes after the follow-ups and what is late in the rentals (order in `phase-2-agenda.md`); if not, it is the only content.

## A charge that enters by itself, with `AUTO_CHARGES_ENABLED`

Rules: `../auto-charges.md`. Every text is † until the product owner reads it.

- **In the form,** the last field, after "Avisar" and with it in "Mais detalhes": checkbox "Lançar sozinha no dia do vencimento", starts empty. Help: "Entra em Lançamentos como Aguardando, com o valor de referência. Quando pagar, registre o pagamento aqui. Marque só se o valor for sempre o mesmo. O que venceu antes de hoje não entra." With "Cartão de crédito": "Entra em Lançamentos como Aguardando, na fatura do cartão, com o valor de referência, e a cobrança passa ao próximo vencimento. Marque só se o valor for sempre o mesmo. O que venceu antes de hoje não entra." The closed line of a new charge says "Entra sozinha" when it is ticked.
- **In the sheet of a saved charge,** after "Pago até": "O gasto deste vencimento já está em Lançamentos, como Aguardando." or, before the due day of a marked and active one, "No dia do vencimento, o gasto entra sozinho em Lançamentos."
- **In the payment,** when the expense of that due date is already there, in the place of "Cria um gasto…": "O gasto que já está em Aguardando passa a Efetivado, com este valor e esta data, e a cobrança passa ao próximo vencimento." When the charge is now on a card: "O gasto que já está em Aguardando passa para o Cartão Azul, com este valor e esta data, e a cobrança passa ao próximo vencimento." After the text about the import: "O gasto em Aguardando sai do livro."
- **In the form of a charge without "Pago até" and with an expense in Aguardando,** a change of the dates does not show "O próximo vencimento será contado a partir do dia do cadastro.", because it counts from the month of that expense.
- **"Encerrar"**, when something waits: "1 gasto desta cobrança que está em Aguardando sai do livro." or "2 gastos desta cobrança que estão em Aguardando saem do livro."
- **In Importar extrato,** the line that looks like a charge still Aguardando: "Parece a cobrança {nome}, de {data}, que ainda está em Aguardando. Se for, não importe esta linha: em Cobranças, toque em Registrar pagamento."
- Off, only what is about an expense that already entered stays: the two texts of the payment, the one of "Encerrar", the one of the import and "O gasto deste vencimento já está em Lançamentos, como Aguardando."
