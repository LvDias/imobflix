# Cartões (`/financeiro/cartoes`)

Uses `phase-3-shared.md`. Cards are created and edited in Ajustes (`phase-3-settings.md`).

## Purpose

Know how much of the limit is taken, what each invoice adds up to, and record its payment without counting the expense twice.

## Cards

`FinanceHeader` without period; `h1` "Cartões"; link "Gerenciar cartões" → Ajustes.

One `Card` per credit card, 1 column at 360 px, 2 from md:

- Name (`h2`).
- Invoice to pay first: status badge, total, "Fecha em 05/01/2027 · Vence em 12/01/2027", button "Ver faturas".
- Below a line, the limit: "Disponível R$ 4.800,00 de R$ 8.000,00" †, without a bar, which would fill the other way. Over it: `CircleAlert`, "Limite ultrapassado" and "Disponível −R$ 350,00 de R$ 8.000,00".

Above the cards: "O disponível já desconta tudo o que ainda não foi pago, inclusive parcelas futuras." †

"Ver faturas" → `?cartao={id}&fatura=2027-01`.

## Invoice

Same route, below a link "← Todos os cartões". `h2`: "Cartão Azul · Fatura de janeiro de 2027" (the month is the due date's).

- Buttons "Fatura anterior" / "Próxima fatura".
- Status badge, total, "Fecha em 05/01/2027", "Vence em 12/01/2027". Paid: "Paga em 11/01/2027 pela conta Banco Exemplo."
- **Entries** of the invoice, as in `phase-3-entries.md`, with the purchase date, category and "2 de 12". Cancelled ones show struck through, with their badge, and are not in the total. The others have a badge only in an invoice paid in part, "Aguardando" on what is still to pay: otherwise the badge of the invoice says it for all. From md, "Parcela" and "Situação" are columns only when some purchase has them. Opening one uses the entry sheet.
- Each entry can be moved to the invoice before or after, in its sheet (`phase-3-entries.md`).
- "Lançar no cartão", next to the heading "Lançamentos" and under the text of an invoice without entries, comes after the amount and the days. It opens Lançamentos, filtered by the card, with the new entry sheet open and the card chosen. While the list is filtered by a card, "Novo lançamento" starts on it too.

### Pay (Fechada or Atrasada)

Button "Registrar pagamento". Sheet "Registrar pagamento da fatura":

- "Total da fatura": text, not a field. "O pagamento é sempre do valor total. Pagou menos? Registre aqui e cadastre o que ficou em Dívidas."
- "Conta bancária" (those of the book) and "Data do pagamento" (today).
- Text: "Os {N} lançamentos desta fatura passam para Efetivado. Nenhum gasto novo é criado, porque eles já estão nos seus gastos."
- Below it, because the expense of the statement and the purchases would both count, and the API does not check it: "Se este pagamento já entrou pela importação do extrato, mude antes o lançamento importado para Cancelado, em Lançamentos, para não contar duas vezes." † Cancelled and never removed: the next statement would offer its line again.
- Button "Registrar pagamento". Toast: "Fatura paga. {N} lançamentos efetivados."

An **Aberta** invoice has no payment button: "Você pode registrar o pagamento depois do fechamento, em 05/01/2027." An invoice with total zero has none either.

**Something entered a paid invoice later** (criterion 41): it is pending again, Fechada or Atrasada, with "R$ 90,00 a pagar de R$ 1.340,00. O restante já foi pago." The payment covers only what is pending: "O 1 lançamento que falta passa para Efetivado."

### Undo (Paga)

"Desfazer pagamento" (`variant="link"`). `ConfirmDialog` "Desfazer o pagamento?", "Os {N} lançamentos deste pagamento voltam para Aguardando e a fatura fica pendente de novo.", "Desfazer pagamento". Toast "Pagamento desfeito."

## States

- **No card:** icon `CreditCard`, "Nenhum cartão neste livro", "Cadastre um cartão para acompanhar o limite e as faturas.", button "Cadastrar cartão" → Ajustes.
- **Invoice with no entries:** "Nenhuma compra nesta fatura. Lance as compras em Lançar no cartão. Depois do fechamento, o botão Registrar pagamento aparece aqui. Se você já importou o pagamento como Gasto, não lance as compras de novo." † "Depois do fechamento…" is there only while the invoice is open: one that closed without purchases has no `status` and never gets the button.
- **No bank account when paying:** "Cadastre uma conta bancária para registrar o pagamento." with a link to Ajustes; the button is not rendered.
- **An entry was added while the payment sheet was open:** 409: "A fatura mudou. O total agora é R$ 1.250,00. Confira antes de registrar." The sheet stays open with the new total.
- **Error:** "Não foi possível carregar os cartões." / "Não foi possível carregar a fatura."

## Screen readers

Changing the invoice moves the focus to its `h2`. The limit is read as the two sentences, not the bar.
