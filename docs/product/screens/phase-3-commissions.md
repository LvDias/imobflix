# Comissões (`/financeiro/comissoes`)

Uses `phase-3-shared.md`. The commission is the broker's own fee, created when a deal reaches Fechado.

## Purpose

Turn a closed sale into money to receive, after the person checks amount, dates and book.

`h1` "Comissões"; description "Vendas fechadas que ainda precisam entrar no financeiro." No book picker: a commission has no book until it is confirmed. Four lists, chosen by links with `aria-current` (`?ver=`): "A revisar ({N})", "Pendências ({N})", "Confirmadas", "Encerradas". Below md they are a native select, "Mostrar".

**Who sees it** (criteria 80 and 83): only people who can open a PJ book. The others do not get the item in the navigation; by address, "Você precisa ter acesso a um livro da empresa para ver as comissões. Fale com o titular da conta." With no PJ book at all, the Titular sees the waiting commissions with "As comissões entram num livro do tipo Empresa (PJ), mesmo que você trabalhe sem empresa aberta e receba no CPF. Ele separa o dinheiro do trabalho." † and "Criar livro" (`/financeiro/ajustes?secao=livros&novo=comissoes`), which opens with "Empresa (PJ)" chosen and, once created, comes back here; "Revisar" is not rendered.

## To review

- Text: "Ficam fora de todos os totais até você confirmar."
- **Row:** the deal name, "Fechado em 20/12/2026", fee amount, and "2,6% de R$ 350.000,00". Buttons "Revisar" and "Descartar". No phone, document or other customer data shows here.
- **Deal name:** "{imóvel} · {comprador}". The buyer only for those who can see customers; the property alone when there is no buyer to show; with neither, "Negócio fechado em 22/12/2026". It is a link only when the page of the deal opens for the person (`can_open`): not without Negócios, for a deal they do not see, or for one that was removed or left the agency.

**Sheet "Revisar comissão":**

| Field | Behavior |
|---|---|
| "Livro" | only the PJ books the person sees; plain text when there is one |
| "Valor da comissão" | from the deal; may change. If it does: "O valor no negócio continua R$ 8.000,00." |
| "Categoria" | income categories of the book; starts on "Vendas diretas" when it exists |
| "Receber em" + "vezes" | 1 to 120 |
| "Data" / "Data da 1ª parcela" | starts today |

- From 2 installments on, an editable list: "Parcela 1", date and amount of each, prefilled monthly with the extra cents in the first. Changing an amount does not change the others: "Soma das parcelas: R$ 7.900,00. Faltam R$ 100,00." (or "Passou R$ 100,00."). On confirming with a difference, a `ConfirmDialog` that is not destructive: "Confirmar com diferença?", "As parcelas somam R$ 7.900,00 e a comissão é de R$ 8.000,00. Só as parcelas entram no financeiro.", "Rever parcelas" / "Confirmar assim". "Dividir igualmente" starts over.
- **The money may already be in the book** (409 `similar_income`): nothing was saved, and what was typed stays. It is a question, not a failure, with the focus, above the fields: "Este dinheiro já está no livro?" †, "O livro {nome} já tem uma receita parecida: {descrição}, R$ 8.000,00, em 10/12/2026." †, or, when it is still Aguardando (`status` `pending`), "…, aguardando, prevista para 10/12/2026." † (more than one: "O livro {nome} já tem 3 receitas parecidas. A mais próxima: …" †), "A comissão ainda não foi confirmada. Se for o mesmo dinheiro, ele contaria duas vezes." †
  - "É outro dinheiro" † confirms again with `similar_income_id`, the id that the person saw, and with `accepts_difference` when the difference was already accepted. Another id in the answer asks again.
  - "É esta comissão" † sends nothing: "Para não contar duas vezes" †, "Em Lançamentos, mude a situação desta receita para Cancelado.", "Volte aqui, ponha a data 10/12/2026 na parcela que já entrou e confirme a comissão.", "Em Lançamentos, toque em Marcar como efetivado nessa parcela. Se usa contas, escolha a conta no lançamento." †: the installment is born without an account, the date goes in the form because settling suggests the date of the installment, and the steps leave with the sheet. Still Aguardando, only two steps: "Em Lançamentos, mude a situação desta receita para Cancelado.", "Volte aqui e confirme a comissão." † Cancelled and never removed: the next statement would offer the line of an imported income again. With the link "Ver receitas do mês". The form and the steps are still there on the way back, for up to 1 hour.
  - "Voltar à pergunta" † goes from the steps to the question. The last answer counts: after "É outro dinheiro" failed and "É esta comissão" was chosen, the sending no longer says that it is other money. The text of each one is the description of its group.
  - Confirmed after "É esta comissão", with an income that had come in, the toast is "Comissão confirmada. Agora, em Lançamentos, toque em Marcar como efetivado na parcela de R$ 8.000,00, com a data 10/12/2026." † The amount is the one of the installment, and the day is there only when the person put the day of the income in it. Neither comes from the income.
  - The income is a reading of the book: it leaves the memory with the sheet, with another book in the form, with the lost book or access and with the account. If the book in the form was changed before the answer, nothing of the income is kept or shown: the open sheet says the neutral text below. Who already left the sheet reads only "A comissão não foi confirmada: o livro já tem uma receita parecida. Revise a comissão para conferir." †
- "Cria {N} receitas aguardando no livro {nome}. Quando receber, em Lançamentos, toque em Marcar como efetivado." †
- Button "Confirmar comissão". Toast "Comissão confirmada. Quando receber, em Lançamentos, toque em Marcar como efetivado." †, with "Ver lançamentos".

**"Descartar":** `ConfirmDialog` "Descartar a comissão?", "Ela não entra no financeiro. O negócio não muda. Você pode restaurar em Encerradas.", "Descartar comissão".

## Pending issues

A deal reopened **after some of the commission was already received, or with an installment linked to a transfer** (criterion 84). Nothing is changed by itself. `issue_reason` says which: `received`, `transfer` or `passed_on`.

- Row: `CircleAlert` "Negócio reaberto depois do recebimento", deal name, "Já recebido: R$ 4.000,00" and "Ainda aguardando: R$ 4.000,00". Text: "Nada foi alterado. Decida o que fazer com os lançamentos e marque como resolvida."
- With `transfer`, nothing was received, so "Já recebido" is not shown: `CircleAlert` "Negócio reaberto com parcela ligada a uma transferência", deal name, "Ainda aguardando: R$ 8.000,00". Text: "Nada foi alterado, porque uma parcela está ligada a uma transferência. Desfaça a ligação, decida o que fazer com os lançamentos e marque como resolvida." Never the name, the amount or the book of the other side.
- With `passed_on`, nothing was received and the partner already was paid: "Negócio reaberto depois do repasse ao parceiro" †.
- "Ver lançamentos" opens the entries of this commission, where each can be cancelled or changed.
- "Marcar como resolvida": `ConfirmDialog` (not destructive) "Marcar como resolvida?", "Os lançamentos ficam como estão agora.", "Marcar como resolvida". Toast "Pendência resolvida."
- The same deal closed again shows a new commission in A revisar, even while this one is pending: "Este negócio foi reaberto, e a comissão de antes ainda está no livro. Confira em Lançamentos e confirme aqui só o que falta receber." †, on the card and again in the sheet "Revisar comissão". It goes on after "Marcar como resolvida", while a settled entry of that commission, received or passed on to the partner, is in the book: so it points to Lançamentos, and not to Pendências.

## Confirmed

Newest first, paginated: deal, amount, book, "1 de 3 recebidas", link to its entries. When something was received and it does not add up, with what still waits, to the amount confirmed (a tax, a split, a cancelled installment), "Recebido: R$ 2.500,00" † below the amount. An installment that is only late is not a difference. Those in books the person cannot see are not listed.

## Partner

In Confirmadas and in Pendências, for a sale made with another broker (`../partner-share.md`).

- **Row:** "Parceiro: {nome}, CRECI-{UF} {número}" †, "A repassar, previsto para 30/12/2026" † or "Repassado em 22/12/2026" †, and in the amounts "Parte do parceiro: R$ 4.000,00" † and "Sua parte: R$ 6.000,00" †. When what was received does not add up to the amount confirmed, as in "Recebido" above, also "“Sua parte” é sobre o valor confirmado, não sobre o recebido." †
- **Buttons:** without a partner, "Dividir com parceiro" †. While it is to be passed on, "Marcar como repassado" † and "Mudar parceiro" †. After it, only "Desfazer repasse" †. In Encerradas, a reopened one with a partner has only "Tirar parceiro" †.
- **Sheet "Dividir com parceiro":** "Só para corretor com CRECI, e só quando você recebe a comissão inteira. Se o parceiro recebe direto do cliente, não registre aqui." † To register, two steps (`FormSteps`, as in `properties.md`, section 2): "Quem é o parceiro" † with the name and the CRECI, "A parte do parceiro" † with the rest. "Mudar parceiro" has everything in one page, without steps.

| Field | Behavior |
|---|---|
| "Nome do parceiro" † | up to 120 |
| "Número do CRECI" and "Estado do CRECI" † | both are needed |
| "Parte do parceiro em" † | "Porcentagem" or "Valor em reais"; the field below changes with it |
| "Parte do parceiro em %" † or "Parte do parceiro em reais" † | up to 4 decimal places; never above the commission |
| "Repassar em" † | starts today |
| "Categoria do gasto" † | expense categories; starts on "Pessoas" when it exists |

  Below the share, "Comissão", "Parte do parceiro" and "Sua parte" follow what is typed. At the end: "A parte do parceiro entra como um gasto a repassar no livro {nome}. Se você já lançou este gasto, cancele aquele lançamento antes, para não contar duas vezes." † Button "Salvar parceiro" †, toast "Parte do parceiro registrada." †
- **"Tirar parceiro":** `ConfirmDialog` "Tirar o parceiro desta comissão?" †, "O gasto do repasse sai do livro, e o nome e o CRECI do parceiro são apagados." †, toast "Parceiro retirado." †
- **Sheet "Marcar como repassado":** "O sistema só registra. Quem paga o parceiro é você." †, "Data do repasse" † ("O dia em que o dinheiro saiu da sua conta." †), and "Conta (opcional)" † only when the book has accounts. Toast "Repasse registrado." †
- **"Desfazer repasse":** `ConfirmDialog` "Desfazer o repasse?" †, "O valor volta para A repassar. O dinheiro que você já pagou não muda." †, toast "Repasse desfeito." †, with the focus in the row. The day planned before is back.

## Closed

"Encerradas" has the ones that will bring nothing in, with the reason as a badge:

| Reason | Text | Action |
|---|---|---|
| "Descartada" | "Descartada em 23/12/2026." | "Restaurar" → back to A revisar, toast "Comissão de volta em A revisar." |
| "Negócio reaberto" | "O negócio foi reaberto em 23/12/2026." With entries created and none received, plus "Os lançamentos passaram para Cancelado." | with a partner, "Tirar parceiro" |

## Layout

360 px: cards, buttons full width. ≥ md: table. Installments in the sheet: date and amount on one line at both sizes, the amount a little wider. Below 360 px, one above the other, as "Receber em" and its date.

## States

- **Loading:** 3 skeleton rows.
- **Nothing to review:** icon `BadgeDollarSign`, "Nenhuma comissão para revisar", "Quando um negócio com honorários for fechado, a comissão aparece aqui em alguns segundos."
- **No issue:** "Nenhuma pendência." **None confirmed:** "Nenhuma comissão confirmada."
- **Already reviewed by someone else (409):** "Esta comissão já foi revisada." and the list reloads.
- **Confirmed again by the same person with another amount or book (200):** a warning, "Esta comissão já estava confirmada, com R$ 8.000,00 no livro Empresa. Vale o que já estava gravado." With another number of installments: "Esta comissão já estava confirmada, com outra divisão em parcelas, no livro Empresa. Vale o que já estava gravado: confira em Lançamentos." † **Known limit:** when only the dates, the amount of each installment or the category differ, the screen says only "Comissão confirmada.", because the answer does not bring them. The count leaves out the cancelled ones: with one cancelled between the lost answer and the next try, the screen speaks of another division when there was none. The first confirmation stays and nothing is saved twice.
- **The deal was reopened meanwhile (409):** "O negócio foi reaberto, e esta comissão não pode mais ser revisada." and the list reloads.
- **Error:** "Não foi possível carregar as comissões."
