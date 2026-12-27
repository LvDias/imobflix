# Open card (`/negocios/{id}`)

Uses `phase-2-shared.md`. Criteria 18, 34 to 40, 45, 48, 49, 57, 59.

## Purpose

Everything about one deal, on a page of its own (not a modal: it has an address, works with "Voltar" on the phone and fits 360 px).

## Layout

- **360 px:** one column, in the order below. Below the header, "Ir para" (`native-select`) jumps to a section.
- **≥ lg:** two columns: main (`1fr`) with what is missing, next action and comments; side (320 px, 400 px from 1280 px on) with the closed rows.
- Order: header, "Propostas" (only with `PROPOSALS_ENABLED`), "Falta para fechar", "Próxima ação", "Comentários e histórico", "Abrir tudo", then "Imóvel e valores", "Participantes", "Checklist", "Arquivos", "Contratos e autorizações" † (only with `CONTRACT_TEMPLATES_ENABLED`, see `contract-templates.md`), and "Descrição", "Responsáveis e data", "Dados do interesse", "Remoção do negócio" †.
- "Falta para fechar", "Próxima ação" and "Comentários e histórico" are open blocks. The rest are closed rows with "Abrir tudo"/"Fechar tudo".
- DOM order is the same at every width, and focus follows it.

**Closed rows.** Each says what it has, never a name of a customer, the fee or the text: "Imóvel e valores" the value or "Sem valor"; "Participantes" how many people; "Checklist" "2 de 5"; "Arquivos" the count; "Responsáveis e data" the due date; "Dados do interesse" how many were received; "Descrição" "Com texto" or "Sem descrição". Warnings on the closed row: "Imóvel não está mais disponível para você", "Falta dado", "Dado restrito", "Entregue ao corretor", "Atrasado", "Texto não salvo" † and the file on its way or refused. A failed save of the description, the question about discarding it, a participant added from "Falta para fechar" and `#participantes` open their row. A still copy of the screen opens only the row with typed text. Without `customer:document` there is no row of files. The warnings at the top (closed, held, repeated, refresh failure) stay outside the rows.

## Header

- Link "← Negócios" (returns to the board or list as it was).
- `h1`: main customer's name; under it, the property or "Imóvel não informado".
- WhatsApp of the main customer, with "Escrever no WhatsApp" (new tab) and "Ligar" †, by the same rule as in "Participantes": nothing for who left with a broker, was erased, or whose number the reader does not see.
- Stage as `Badge`, highlights as on the board, `LabelBadge` list with "Editar etiquetas".
- Actions: "Mover para" (same sheet as the board, with Fechado and Perdido) and, for an open deal, "Fechar negócio" (`deal:close` only). In a closed deal: "Reabrir". In a lost one: "Mover para" with the open stages.
- "Pode ser repetido", when marked: `Alert` "Há outros clientes com este WhatsApp. Veja se é a mesma pessoa." with the matches as links, "Não é repetido" (removes the mark) and, for owner and admin, "Unir cadastros" (`phase-2-privacy.md`). For the others: "Se for a mesma pessoa, peça ao titular da conta para unir os cadastros." In an agency the last sentence is another one (`phase-4-customer-ownership.md`).

## Sections

### Propostas, with `PROPOSALS_ENABLED`

`../proposals.md`. The first block, always open. Every text here is new † and waits for Luan.

- **Action** "Registrar proposta". Sheet of the same name: "Quem fez a proposta?" ("Comprador" / "Proprietário", none chosen: "Diga quem fez a proposta."), "Valor da proposta em reais" ("Informe o valor da proposta."), "Condições (opcional)" ("Por exemplo: entrada, financiamento, o que fica no imóvel."), "Prazo para resposta (opcional)". Below: "É só uma anotação sua. O Imobflix não envia nada a ninguém.". Toast "Proposta registrada.".
- **Row:** "Proposta do comprador: R$ 480.000,00" or "Contraproposta do proprietário: …"; the state and the deadline, "Aberta. Prazo: até 10/01/2027", "Prazo vencido em 10/01/2027", "Aceita", "Recusada", "Retirada", "Teve contraproposta"; who registered it and the day; the conditions.
- **On an open one:** "Registrar resposta", and "Editar" ("Editar proposta", toast "Proposta salva.") and "Remover" for who may. A deadline before the day of the proposal: "O prazo não pode ser antes do dia da proposta.".
- **"Registrar resposta":** "O que aconteceu?" with "Foi aceita", "Foi recusada", "Quem fez desistiu", "Teve contraproposta" ("Diga o que aconteceu com a proposta."). The last one opens the amount, the conditions and the deadline below. Toast "Resposta registrada.".
- **On an answered one:** "Desfazer resposta", in a `ConfirmDialog`: "Desfazer esta resposta?", "A proposta volta a ficar aberta. O histórico guarda o que foi feito.". Toast "A proposta voltou a ficar aberta.". While its counter-offer is there, no button, and "Para desfazer a resposta, remova a contraproposta antes.".
- **On the accepted one,** while the deal is not closed and its amount is another: "O valor do negócio continua o mesmo: nada muda sozinho." and "Usar este valor no negócio". Toast "Valor do negócio atualizado.".
- **Order:** accepted, open, expired. The rest behind "Ver as outras (N)" / "Esconder as outras". Empty: "Nenhuma proposta registrada.". With more than 100: "Só as propostas mais novas aparecem aqui. As outras estão no histórico.".
- **Remover:** "Remover esta proposta?", "Ela sai da linha do tempo. Não dá para desfazer.". Toast "Proposta removida.".
- **Changed elsewhere:** in a sheet, as every form; in a button, "Esta proposta mudou em outro lugar. A página já mostra a versão atual.".
- **In the timeline:** the same title and state. It is changed only in this block. An answer reads "Proposta de R$ 480.000,00: aceita" ("recusada", "retirada", "voltou a ficar aberta"), and "Proposta respondida" when only its kind came with a broker who left.

### Falta para fechar (C39, C41)

List grouped by person, then by deal: "Ana Souza: CPF, RG, endereço", "Negócio: valor de venda, título do imóvel". Each item is a link or button to the field that solves it. Honorários appear only with `deal:close`.

- Before Documentação: collapsed, "Faltam 5 itens para fechar" (`aria-expanded`). From Documentação on, or always if that stage was removed: open, with a `warning` left border and the icon `ListTodo`.
- Before Documentação, above the button and always in sight, while data of who buys is missing: "Para fechar, você vai precisar do CPF, do RG e do endereço de quem compra. Peça quando a proposta for aceita." †. Only what is missing is named; "CPF ou CNPJ" † when somebody without a document may be a company. Not for a participant whose data the reader may not know.
- Complete: `CircleCheck` "Tudo pronto para fechar.". Closed or lost deal: not rendered.
- To someone without `customer:document`, CPF and RG are listed with "Peça a quem tem acesso aos documentos.", with no link.

### Próxima ação

Open follow-ups, earliest first, as `FollowUpItem`, and "Novo follow-up" (`phase-2-agenda.md`). Empty: "Nenhuma próxima ação." + the button. With `VISITS_ENABLED`, also "Marcar visita", with the property of the deal already filled (`../visits.md`).

### Responsáveis e data

- "Responsáveis": names, "Editar" opens `MemberPicker`. None: "Sem responsável". In an agency, adding a broker says that the record does not go along (`phase-4-customer-ownership.md`).
- "Prazo": `DateField`, "Sem prazo" when empty, "Atrasado" when past.

### Imóvel e valores

"Título do imóvel", "Empreendimento", "Planta", "Uso" ("Residencial" / "Comercial"), "Tipo", "Valor" and, only with `deal:close`, "Honorários" (amount and percentage together: "R$ 9.100,00 (2,6%)"; the pair of fields is in `phase-2-closing.md`). One "Editar" for all. Only what is filled is a row; the rest is one line at the end, "Não informado: planta, uso, honorários." †, and with nothing at all "Nada informado.".

Help of the title, wherever it is typed (here, "Novo negócio" and "Fechar negócio"): "Exemplo: Apartamento de 3 quartos, Setor Bueno. Não escreva nome de pessoa: este texto também aparece no Financeiro." † In a deal with a development, "Escreva o número da unidade na descrição, não no título." † takes the place of the example. The title is kept in the deal and in the description of the commission after a customer is erased. **Limit:** it only asks; nothing looks for a name in what was typed.

For a closed deal, also "Data de fechamento" and "Prazo total: 84 dias" (first contact to closing). With the first contact after the closing, as in a sale registered late, there is no "Prazo total".

### Participantes

- `<ul>`: name (link to the record), role, WhatsApp, and what is missing: "Falta: CPF, endereço". The main customer has the `Badge` "Principal".
- Under each number, "Escrever no WhatsApp" (new tab) and "Ligar" †, with the name of the person in the accessible name, also in a closed deal. The number of the main customer and its two buttons are at the top of the page, and not again here. Not for who left with a broker, was erased, or whose number the reader does not see.
- "Adicionar participante" (`FormSheet`): `ContactSearch`, or a new customer with name and WhatsApp (`PossibleMatches` included); radios for the role. Someone already in the deal shows "Já participa" and cannot be picked. When the registration of the new customer fails, the next "Salvar" looks for a repeated one again, also after "cadastrar mesmo assim"; after a lost answer, with the sentence of "Novo cliente" (`phase-2-contacts.md`).
- Each row: "Mais ações" † (`aria-expanded`), which opens "Alterar papel" and "Remover do negócio" below it. With one participant only, "Alterar papel" is there without it. The removal asks first, in a `ConfirmDialog`: "Remover {nome} deste negócio?", "O cadastro do cliente continua."; for who left with a broker or was erased, "Só este negócio muda." †. The last participant has no "Remover": "O negócio precisa de pelo menos uma pessoa.".
- When the main customer changes, polite: "{nome} agora é o cliente principal.".
- 20 in the same role: "Este papel já tem o máximo de pessoas.".

### Dados do interesse

One block per interest, newest first: "Quer" ("Comprar" / "Vender"), "Origem", "Campanha", "Imóvel de interesse", "Entrada disponível", "Parcela desejada", "Mensagem", "Recebido em". UTM fields behind "Dados da campanha" †. Empty fields are left out here. "Editar" for those created by a person; one that came from the site shows its data as received, with only "Origem" locked as "Site". `external_reference`, when filled: "Referência importada".

**"Ligar imóvel"**, under the text of "Imóvel de interesse", is there while "Ligar a um imóvel" is (`properties.md`, section 5): open deal, nothing linked, and a reader who sees properties. It opens the same sheet with that text already in the search, which looks for it at once. The person chooses: nothing is linked alone. The text came from a visitor, so it goes to the search without phone, e-mail, CPF and CNPJ (`withoutPersonalData`, beside the rule of A26): neither the address of the page nor the one of the request gets them. With nothing left, the search opens empty. The interest keeps the text as it was received. **Limit:** a name of a person in the text still goes. What the person types keeps the rule of the search. Once linked, the button leaves and the focus goes to "Imóvel e valores". Closed without linking, it returns to the button. For screen readers the name of the button goes on with "do interesse recebido em {data}" †, since a deal may have more than one interest.

### Descrição

- With text typed and not saved, leaving by a link, closing or reloading the tab asks first, as in the profile (`useLeaveGuard`).

Plain text with line breaks. "Editar" turns into a textarea in place, with "Salvar" and "Cancelar". Empty: "Sem descrição." + "Adicionar".

### Checklist

- Heading "Checklist" with "3 de 7". No progress bar.
- Each item: checkbox with its text as label; buttons "Editar {item}", "Subir {item}", "Descer {item}", "Remover {item}". At 360 px the four sit behind "Opções de {item}", which opens them below the item. No dragging.
- "Novo item": input + "Adicionar"; Enter adds and keeps the focus. At 50: "A lista chegou a 50 itens.", input hidden.
- Ticking saves at once and goes back on failure. Moving announces "{item}, posição 2 de 7.". Removing has no confirmation; the toast has "Desfazer", which adds the item again in its place.
- **Without an answer** (none, or an error of the server): the list is read again and a notice stays until "Fechar", also on other pages. Adding: "Não deu para confirmar se o item foi adicionado. Confira o checklist do negócio antes de repetir." † (without connection, "Verifique sua conexão e confira…"); what was typed stays. After "Desfazer": "Não deu para confirmar se o item “{item}” voltou. Confira o checklist do negócio." † Ticking, renaming, moving and removing: "Não deu para confirmar se a mudança em “{item}” foi feita. Confira o checklist do negócio antes de repetir." † These notices leave when the access changes, and when the API refuses a customer or a deal that was open (404 or 403), because an item is what somebody wrote. Every notice with data leaves then, also one about something else. A tick or a new name that the list read again already has was made: nothing is said. Each notice is of one action on one item, and only an answer to the same one takes it away; for a new item, the next one that is added. A removed item that the list read again no longer has was removed: "Item removido.", with "Desfazer".

### Comentários e histórico

At first the comment field, "Registrar contato" and the last three contacts registered by hand, each only its type and day ("Nenhum contato registrado ainda." † when there is none). "Ver tudo" † shows the whole history in place, with the filter "Mostrar", and "Ver só os últimos" † goes back. An address with a filter starts open.

- "Escreva um comentário" (textarea) + "Comentar", always visible at the top. After a lost answer: "Não deu para confirmar se foi salvo. Toque de novo em Comentar, sem mudar nada: não vai repetir." †, and without any answer "… Verifique sua conexão e toque de novo em…" †. Button "Registrar contato" opens the shared "Registrar" sheet for calls, visits and proposals.
- Below, the `Timeline`, with "Mostrar": "Tudo" (default), "Comentários e contatos", "Mudanças". Radios from md; below it a `native-select`, so that the history is not three rows further down.

### Arquivos (only with `customer:document`)

As in `phase-2-contacts.md`, for the deal. With a file already there, the sending waits behind "Enviar arquivo" †, which moves the focus to its first field; open, it does not close again, so that a sending on its way and its refusal stay in sight. When sending: "De quem é?" with "Do negócio" and each participant. Also "Link do contrato": `type="url"`, only `https`: "Use um link que comece com https://". Saved, it opens in a new tab with `rel="noopener noreferrer"`.

### Remoção do negócio

Last on the page, for open and lost deals. `ConfirmDialog`: "Remover este negócio?", "O cartão sai do quadro, com o histórico, o checklist e os arquivos dele. Não dá para desfazer. Os clientes continuam cadastrados.", "Remover negócio". Then back to the board, toast "Negócio removido.". On a closed deal, in place of the button: "Para remover, reabra o negócio antes."

**Lost answer** (none, or an error of the server) of removing the deal or a participant, of "Desligar", or of "Não é repetido": the deal is read again, and "Não deu para confirmar se a mudança foi feita. Confira o negócio antes de repetir." † (removing: "se o negócio foi removido"). A deal that is gone after its removal: the notice of `phase-2-shared.md` for a 404 on "Remover", and back to the board.

## Closed deal

`Alert` under the header: "Negócio fechado em 22/12/2026. Imóvel, valores e participantes estão bloqueados." with "Reabrir" (`deal:close`). Those sections lose "Editar"; comments, checklist, follow-ups, labels and files keep working. A 409 for a lock, from a page left open, reloads the deal and shows the alert.

## States

- **Loading:** skeleton of the header and four blocks. **404:** shared.
- **A participant left the deal, was anonymized or was merged while the app kept the page behind:** on the first reading after coming back, the open sheets of the deal close, and a notice that stays says "Um participante deste negócio mudou. Confira antes de continuar.", with no name. When a sheet had something typed that was not being sent: "Um participante deste negócio mudou. O que você digitou não foi salvo. Confira antes de continuar."
  - From the board, the same for closing, losing, reopening and moving: for the last three, when the card is of another customer or its customer was anonymized. If the card is out of that reading, the deal itself is read, and if it is not given any more: "Este negócio não está mais disponível." (†, new text). While that reading of the deal is still trying, a later one of the board may be the one that closes the sheet, with the page in sight.
  - The comment stays. A description being edited stays too, unless it was erased along with the participant.
  - It never happens for participants changed on this page, nor for a reading with the page in sight. Anonymizing or merging from this same tab and coming back does close them.
  - Limit: it is for a page that the app left behind, not for a tab of the browser in the background.
- **Error:** the main request failing takes the page's error state, "Não foi possível carregar este negócio."; timeline, follow-ups and files fail on their own.
- **Saving:** only the section being saved is busy. **409:** shared pattern, only in that section.
- The page refreshes when the window gets the focus back, never over an open form.

## Keyboard and screen readers

Sections are `<section aria-labelledby>` with `h2`. "Ir para" moves focus to the heading of the section. After a section saves, focus returns to its "Editar". Adding a participant focuses the new row.

## A rental deal (`docs/product/rent-funnel.md`)

- "Fechar negócio" reads "Marcar como alugado" †, and the notice of a closed deal, "Negócio marcado como alugado em {data}." †.
- No "Falta para fechar", no link with a property or development, and no fees. The value is "Aluguel por mês" †.
- The roles are "Inquilino", "Outro inquilino" and "Proprietário" †; the proposal is "do inquilino" †; "Quer" says "Alugar" or "Colocar para alugar" †.
- "Mover para" has only the stages of Locação.
