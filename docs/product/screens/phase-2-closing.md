# Closing, losing and reopening a deal

Uses `phase-2-shared.md`. Criteria 39, 41 to 48, 75. Opened from the board (drop or "Mover para"), the list and the open card; the same component in all of them.

All are a `FormSheet`: at 360 px it takes the full height. Until the main button is pressed **the deal does not change**. Cancelling returns the card to its place, focus included.

## Fechar negócio

Title: "Fechar negócio de {cliente}".

### 1. Dados do fechamento

| Field | Label | Notes |
|---|---|---|
| property title | "Título do imóvel" | filled if known; the help of `phase-2-deal.md` |
| sale value | "Valor de venda" | `MoneyField`, starts with the deal's value. In a deal with a floor plan, the price of today under it (`developments.md`, 4). Zero or empty: "Informe o valor de venda." |
| fee | "Honorários em reais" and "Honorários em %" | below |
| close date | "Data de fechamento" | today by default; closed again by who reopened it, in the same visit, the date of the closing that was undone, with "Esta data veio do fechamento anterior. Troque se mudou." † (kept only in memory, for up to an hour, and forgotten when the deal closes); future: "A data não pode ser futura." |

**Honorários, two linked fields** in a `<fieldset>`:

- Typing in one calculates the other on blur. The calculated one shows "Calculado" under it and can be typed over; the last one typed rules. The line of "Calculado" is always reserved, so nothing moves when the field is left.
- Changing the sale value recalculates the one that was **not** typed, shows "Recalculado" under it and says so to screen readers, politely: "Honorários recalculados: R$ 9.100,00.".
- Empty by default, with no suggested rate. Help: "Use o que foi combinado. Se não houver honorários, informe zero.".
- Percentage: up to 4 decimals, comma: "Use até 4 casas decimais, como 2,6." Above the sale value: "Os honorários não podem passar do valor de venda." Empty: "Informe os honorários ou zero."
- **What was agreed in the authorization** (`../properties.md`, F1 to F8; only with `AUTHORIZATION_FEE_HINT_ENABLED`): under the two fields, "Honorários na autorização: 5%" † and the button "Usar 5%" †. For sale and rent, "Honorários na autorização, para venda e locação: 5%" †. Pressing it fills both, keeps the focus on it and says to screen readers "Honorários da autorização preenchidos." †. The line stays, so nothing moves.
- The calculation is done on integers (cents and ten-thousandths of a point), rounded half up, with the cases of C42 as tests. The values the API returns win.

### 2. Falta para fechar

Only when something is missing. "Complete os dados de quem compra:", then one block per person, with **only the missing fields** of that person: CPF or CNPJ, RG and issuer, address. The person does not leave the sheet or lose what they typed above.

- "Salvar dados de {nome}" saves on that person's record, with its version; it is independent of the closing and stays saved if the closing is cancelled. A line says so: "Estes dados vão para o cadastro do cliente.". Another says that the deal can wait: "Ainda não tem tudo? Volte quando tiver: o negócio continua aberto." †.
- When saved, the block becomes `CircleCheck` "{nome}: dados completos", and focus goes to the next block or to "Fechar negócio".
- Typed but not saved when "Fechar negócio" is pressed: above that person's button, in the style of a field error and tied to the button, "Salve os dados de {nome} para fechar o negócio.". Focus goes to the button. It goes away on save.
- A person who buys is not given by the API any more: "Este cliente não está mais disponível." (†, new text) in its place, with nothing to press. If their data was typed, a notice that stays says "O que você digitou não foi salvo.".
- The deal is not given by the API any more, with the sheet open from the board or the list: the sheet closes, and a notice that stays says "Este negócio não está mais disponível.", with "O que você digitou não foi salvo." when something was typed. The same in "Marcar como perdido" of a held deal. On the page of the deal, the page itself does it.
- CPF already registered to someone else: on the field, "Este CPF já está em outro cadastro: {nome}." with "Usar {nome} neste negócio", which swaps the participant.
- No buyer: "Este negócio não tem comprador." with "Adicionar comprador" (`ContactSearch` in the same sheet).
- Sellers and the contract are never listed.

### 3. Confirm

- "Fechar negócio" / "Fechando…". Pressing with items missing does not send: focus goes to the first one, and the form alert says "Faltam 3 itens para fechar.".
- Under the button: "O valor, os honorários e os participantes ficam bloqueados. Dá para reabrir depois, informando o motivo.".
- Success: card in Fechado and toast "Negócio fechado.". With a fee above zero, for who has `finance:manage`: "Negócio fechado. A comissão vai para o Financeiro, em Comissões, para você revisar.", for 10 seconds, with "Ver comissões", which opens the list and reads it again.
- **422 with a list** (something changed meanwhile): section 2 redraws with the API's list. **409:** "Este negócio mudou em outro lugar." † + "Recarregar". A repeated click sends nothing. If the sheet was discarded while sending, a toast: "O negócio não foi fechado: ele mudou em outro lugar antes." (or "não foi marcado como perdido", "não foi reaberto").
- **No answer,** in closing, losing and reopening: the deal is read again, for 10 seconds at most. As asked (closed with the same title, date, value and fee; lost for the same reason; open in the stage chosen), it is the usual success, and nothing says by whom. Otherwise the sheet stays, with what was typed: "Não deu para confirmar se o negócio foi fechado. Confira o negócio antes de repetir." † (or "foi marcado como perdido", "foi reaberto"; without connection, "Verifique sua conexão e confira…"). Repeating never ends it twice. When that sheet closes, the page behind is read again, and not before: under the open form it would take what was typed. A 409 after a lost answer is compared in the same way, and one that arrives with the sheet closed never says that it was not done. A deal that the API does not give any more, when data was to leave with the ending, is said as when the ending itself gets that 404. **Limit:** the text of "Outro" and the reason to reopen are not in the deal, so they are not compared.

### Without `deal:close`

"Fechado" does not accept the card and is absent from "Mover para". If the person drops on it anyway, or the API answers 403: toast "Só quem cuida do fechamento pode fechar negócios. Peça ao titular da conta.", and the card goes back. The text does not mention honorários.

## Marcar como perdido

Title "Marcar negócio de {cliente} como perdido". Radios "Por que não deu certo?": "Preço", "Crédito não aprovado", "Comprou com outra pessoa", "Desistiu", "Sem resposta", "Outro". None selected: "Escolha um motivo." "Outro" shows "Conte o que aconteceu", required.

Button "Marcar como perdido". Text: "O negócio sai das etapas abertas. Você pode voltar com ele quando quiser.". Toast: "Negócio marcado como perdido.". Going back to an open stage asks nothing.

## Reabrir negócio (`deal:close`)

Title "Reabrir negócio de {cliente}". "Motivo" (textarea, required: "Conte por que está reabrindo."), "Voltar para a etapa" (`native-select` of the open stages; from a drop, the column it was dropped on; otherwise the last one before Fechado). Text: "O fechamento de 22/12/2026 deixa de valer. Para concluir, será preciso fechar de novo. Ao fechar, confira a data: ela pode vir com o dia de hoje." †. Only for who has `finance:access`: "Se a comissão já entrou, ela continua no livro. Confira em Comissões antes de confirmar a nova." † It never says whether there is one, nor how much.

Button "Reabrir negócio". Toast "Negócio reaberto.". The reason enters the history.

## States

- **Loading** (checking what is missing): skeleton of section 2; the fields above already work, and "Fechar negócio" waits. **Error:** "Não foi possível verificar o que falta." + "Tentar novamente".
- **Network failure on confirm:** form alert with the shared text; the sheet stays. Trying again is safe.
- Empty: not applicable.

## Keyboard and screen readers

- Opening from a keyboard drop ends the drag first: "Solto em Fechado. Confirme os dados para concluir.". Focus goes to the title.
- The two fee fields are linked by a description: "Preencha um; o outro é calculado.".
- Enter in a field of section 2 saves that person, never the closing: each block is its own `<form>`, beside the main one and not inside it.
- **Coming back to a page that the app left behind** with "Fechar negócio" open, or "Marcar como perdido" of a held deal: what was read and typed is there, and the button says "Verificando…" until the deal is read again. Data of who buys waits in the same way for the record of that person.
  - Another version, in "Fechar negócio": "Este negócio mudou enquanto você estava em outra página. O que você digitou continua aqui; os outros campos mostram os valores novos. Confira antes de continuar." (†, new text). In "Marcar como perdido", or when only a request to erase appeared: "Este negócio mudou enquanto você estava em outra página. Confira antes de continuar." (†, new text). The notice takes the focus, and only a new click sends, with the version just read.
  - What leaves changed: the warning of phase 4. When both happen, both are on screen and only that warning takes the focus.
  - It could not be read: "Não foi possível atualizar os dados. Tente de novo para continuar." (†, new text) with "Tentar novamente", or "Sem conexão. Dá para enviar quando a internet voltar." The sheet is not sent before that. Including a buyer or an owner goes at once, with the version read before, and answers 409 if it changed.
  - Somebody ended the deal meanwhile: the sheet closes, as in "Recarregar", with "O que você digitou não foi salvo." when something was typed.
  - Coming back while it is still being sent: a participant that left or a deal that is no longer available closes the sheet only if the sending fails. When it works, only its own notice shows.
  - Coming back while it is still being sent, and the sending fails: the same notices of another version and of what leaves show without the focus, which stays on the failure, and a screen reader hears them after it. A deal that somebody else ended closes the sheet.
  - Data of who buys goes with the version just read only when the record still lacks everything that is sent and has the same issuer of the RG and, when the address is asked, the same address in every part. **Limit:** otherwise it goes with the version read before, and the API answers 409, because what was typed could take the place of something newer.
  - Losing a deal that is not held does not read nor wait: it sends the version of the opening.
  - Another version read with the page in sight, as when the window gets the focus back, does not go with the click: the version is the one that the person saw, and the API answers 409.
  - **Known limits:** when the API saved the ending but answered 500, the sheet closes saying "Este negócio mudou em outro lugar.", and not that it was this very ending. Nothing is lost.
- Closing the sheet returns focus to the card, or to the button that opened it.

## A rental deal (`docs/product/rent-funnel.md`)

- "Marcar negócio de {cliente} como alugado" †, with one field, "Alugado em" †, and the text "Isto só marca o negócio. A locação não é registrada na ficha do imóvel, e nenhuma comissão vai para o Financeiro." †. Button "Marcar como alugado" †, toast "Negócio marcado como alugado." †. The warnings of erasure and of who leaves are the ones of a sale.
- Among the reasons of a loss, "Alugou com outra pessoa" †.
- Reopening offers only the stages of Locação, and says nothing of commissions.
