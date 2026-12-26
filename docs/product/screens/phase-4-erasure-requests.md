# Asking to erase the customer of a broker (T5c)

Changes `phase-2-privacy.md` (Anonimizar) and adds to `phase-4-ownership-requests.md` and `phase-4-owner-notices.md`. Source: `../accounts-and-team.md`, criterion 36.

**Only in an agency, only for a customer that somebody else brought.** Individual account, customers of the agency and customers the reader brought: "Anonimizar" as today, at once.

## Rules of every text

- **Before the term: "Nada é apagado antes de {data}". After it: "Não dá para desfazer."** Both appear before asking, before contesting and before attaching.
- **Dates come from the API,** `dd/mm/aaaa`, written "até o fim do dia {data}", because the last day counts whole. No number of days anywhere: not in a text, a test name or a comment. No countdown.
- Buttons follow `can_contest`, `can_attach`, `can_cancel` and `can_open_document`. The screen does not work out who may do what, nor whether a term is over.
- "The broker" is `broker_id`, who brought the customer when the request was made. {nome} is the broker's name; {o que} is the item (below).

| Target | {o que} |
|---|---|
| whole customer | "todos os dados do cliente" |
| `document` · `rg` · `address` | "CPF ou CNPJ" · "RG" · "endereço" |
| `birth_date` · `marital_status` · `profession` | "nascimento" · "estado civil" · "profissão" |
| file | "um arquivo", or its kind: "um arquivo (Comprovante de renda)" |

## Who sees what

| | Owner, admin | The broker of the request | Colleagues |
|---|---|---|---|
| The request, its dates and situation | all | only theirs | nothing |
| Both reasons | while they see the customer | while they see the customer | no |
| That the document was attached, when and by whom | yes | yes | no |
| Opening the document | yes, audited | **never** | no |
| Acts | ask, attach, cancel | contest | — |

An admin who is the broker of the request acts only as the broker.

## 1. Where the request starts

| Place | Change |
|---|---|
| Record, "Exportar dados" / "Anonimizar" | When someone else brought the customer, "Anonimizar" gives its place to **"Pedir para apagar"** (`outline`, `text-destructive`). Known from `origin`; if the page is old, the 409 `refused` of "Anonimizar" shows the API message and the button "Pedir para apagar", which opens the sheet |
| Section of the record, on emptying a block of the broker | the refusal that exists today, and below it, for owner and admin, "Pedir para apagar {o que}" |
| "Remover" a file of the broker, in the record or in a deal | the same |

With an open request for the same item, the button is not there: the notice of section 3 is.

- If something else was changed in the section, the button asks first: "Descartar as outras mudanças?", "Descartar e pedir", "Continuar editando".
- While the page does not know who reads, neither button is there. If the members fail to load, "Anonimizar" is: the API refuses it when somebody else brought the customer, and the sheet then offers the request.

## 2. Asking: sheet "Pedir para apagar dados"

`FormSheet`, destructive.

1. "Use quando a própria pessoa pediu para apagar os dados dela."
2. What will be erased. Whole customer: the lists "Apaga de vez" and "Continua" and the deals with other people, the same as in "Anonimizar". One item: "Apaga de vez: {o que} de {cliente}. O resto do cadastro continua."
3. `Alert`, neutral:
   - "**Nada é apagado agora.** {nome}, que trouxe o cliente, recebe um aviso e pode contestar até o fim do dia {data}."
   - "Se não houver contestação, os dados são apagados depois dessa data. **Não dá para desfazer.**" With a file chosen, since contesting no longer stops it: "Com o pedido escrito, os dados são apagados depois dessa data, mesmo se houver contestação. **Não dá para desfazer.**"
   - "Até lá, o cadastro não pode ser unido nem removido."
   - Without the date (a customer that is no longer of a broker): "…e tem um prazo para contestar. A data aparece assim que você enviar." and "…são apagados depois do prazo."
4. `Textarea` "Motivo", required, up to 500. Help: "{nome} lê o motivo. Não escreva CPF, telefone ou renda do cliente. O motivo também sai na exportação dos dados do cliente." Error: "Diga por que os dados serão apagados."
5. File "Pedido escrito da pessoa (opcional)". Help: "PDF, JPG, PNG ou WebP, até 20 MB. {nome} sabe que você anexou, mas não abre o arquivo. Depois de enviado, não dá para trocar." The same chooser and errors of customer files, without "Tipo do documento". Chosen: name, size and "Tirar arquivo".
6. "Senha atual" (`PasswordField`).

- Button "Enviar pedido" / "Enviando…". The name is not typed: the password confirms.
- Leaving the page and coming back keeps only the reason: the file and the password are emptied, with no error on them. The term and what is erased are read again, and until then the button says "Verificando…". If they changed, "Mudou o prazo ou o que será apagado. Confira antes de enviar." (†, new text) takes the focus; for a single item, only the term counts. If they cannot be read, "Não foi possível conferir o prazo deste pedido." (†, new text) with "Tentar novamente", and nothing is sent. Without network there is no button to try again: "Sem conexão. Dá para enviar quando a internet voltar." (†, new text).
- **What leaves of the properties is confirmed (whole customer, agency only):** the lists come from `GET /contacts/{id}/erasure-items`, and the request sends the ids of the properties without another owner, removed ones too, of the authorizations to erase and of the files of rentals, as they are on the screen, never of a reading made behind it. A single item reads and sends none.
- When the preview is refused, on the way back or with the page in sight, the form goes away: "Não encontramos este cliente", or "Acesso não permitido" with "Você não tem permissão para fazer este pedido." (†, new text) and nothing to try again. If something was typed: "O que você digitou não foi salvo."
- **Limit in "Clientes removidos":** the limit of 1 hour of the pages left behind does not count for this sheet. The name and the reason stay in the hidden page until the reading answers.
- **When an earlier request of this customer ended without the document,** the file is required from the start: no "(opcional)", and the help begins "O pedido anterior terminou sem apagar, então este precisa do documento." Known from the list with `contact_id`: a request that was contested and is `fallen` or `cancelled`, for any item.
- Success: closes, the requests are read again, focus on the heading of the new notice, toast "Pedido enviado. Nada foi apagado ainda."

| Refusal | Behavior |
|---|---|
| 422 `reason`, `current_password`, `file` | on the field, with focus. The password is emptied, the rest stays |
| 422 `target` | form alert |
| 429 | form alert, shared text; what was typed stays |
| 200 with `closed_on` and `allowed_on` | the form gives way to: "Nada foi pedido", "Este cliente participou de um negócio fechado em {closed_on}. Precisamos guardar estes dados até {allowed_on}.", "Entendi". With `of_rental`: "Esta pessoa estava em uma locação encerrada em {closed_on}." † in place of the first sentence |
| 409 `conflict`, whole customer | nothing was asked. The lists are read again and the notice takes the focus: "O que será apagado mudou. Confira a lista e confirme de novo." † The password is emptied, the reason and the file stay, and nothing is sent without another click. If the new list does not load: "O que será apagado mudou. Não foi possível carregar a lista nova: digite a senha e tente de novo." † |
| 409 `refused`, needs the document | API message on the file, which becomes required, with focus. The reason stays |
| 409 `refused`, others | API message; requests and record are read again behind the sheet |
| 403, 404, network | shared. After a lost answer: "Não deu para confirmar se o pedido foi enviado. Confira na ficha antes de tentar de novo.", in a notice if the sheet was discarded meanwhile. Contesting and attaching say the same of theirs, in that notice |

**The answer arrives on another page:** each notice of this sheet, also "Pedido enviado", stays until it is closed and gains "É de um cliente que você abriu antes. Veja qual em “Abrir ficha”.", with the buttons "Fechar" and "Abrir ficha". For a removed customer, who has no record: "É de um cliente removido que você abriu antes.", with "Fechar" only. It never says the name. Limits: discarding the sheet of a customer and opening the one of another at the same address (Clientes removidos, or a deal with two customers) does not say whose notice it is; and "Abrir ficha" with the sheet of another customer filled in loses the reason typed there, as leaving the page already does.

## 3. The notice in the record

One per open request, at the top of the record, below the name and above the first section, so that a term is not missed. For owner, admin and the broker. `Alert` (`role="note"`), icon `CalendarClock`, `h2` "Pedido para apagar {o que}". Warning tone only when the reader can contest or attach and there is a term; neutral otherwise.

First line, always: "{quem pediu} pediu em 23/12/2026." Then the situation below, so that a long reason never pushes the date and the button away. Last, "Motivo: {texto}", plain text, whole, line breaks kept.

| Situation | Broker | Owner, admin |
|---|---|---|
| **A.** Waiting for the contest | "**Você pode contestar até o fim do dia {contest_until}.** Nada é apagado antes disso. Se não contestar, os dados são apagados depois dessa data, e não dá para desfazer." | "{nome} pode contestar até o fim do dia {contest_until}. Nada é apagado antes disso. Sem contestação, os dados são apagados depois dessa data." |
| **B.** The same, with the document attached | the same, then "O pedido escrito da pessoa já foi anexado por {quem} em {data}. Com ele, os dados são apagados mesmo se você contestar." | the same, then "Pedido escrito anexado por {quem} em {data}. Os dados são apagados depois dessa data, mesmo com contestação." |
| **C.** Contested, no document | "Você contestou em {data}. A imobiliária pode anexar o pedido escrito da pessoa até o fim do dia {attach_until}. Se não anexar, nada é apagado." | "{nome} contestou em {data}. **Anexe o pedido escrito da pessoa até o fim do dia {attach_until}, ou cancele.** Sem o documento, o pedido termina e nada é apagado." |
| **D.** Contested, with the document, term to contest still running | "Você contestou em {data}. O pedido escrito foi anexado por {quem} em {data}. Os dados são apagados depois de {contest_until}, e não dá para desfazer." | the same, with "{nome} contestou" |
| **E.** Kept by a closed deal (`retained_until`) | "Um negócio fechado guarda estes dados. Eles só podem ser apagados a partir de {retained_until}." | the same |
| **F.** Open, with the term over and nothing left to do | "O prazo terminou. Os dados serão apagados em breve." | the same |

- **The question about a deal closed after the request,** for who has `property:read`: "Um negócio foi fechado depois do pedido, e o cliente participou dele ou era proprietário do imóvel. A conta guarda os dados por causa disso?" †, because the customer may be only the owner. For who does not, it stays "Um negócio foi fechado com o cliente depois do pedido."
- **Kept by a rental** (`kept_by`, only for the owner and the admins): `ended_rental` is E with "Uma locação encerrada guarda estes dados." †; `rental_in_force` comes also before the term is over, with no date: "Uma locação em vigor guarda estes dados. Nada é apagado enquanto ela durar." † before the situation, which then keeps who may do what and until when, and leaves out every sentence that says that the data is erased. The same sentence takes the place of what an attachment or a "Não" does, and goes after what a contest does.
- **To everybody else**, the broker who brought the customer too, whose `kept_by` is always null, also for a closed deal: E is "A conta ainda precisa guardar estes dados. Eles só podem ser apagados a partir de {retained_until}." †, and F is "O prazo terminou. Os dados são apagados quando nada mais obrigar a guardá-los." †. The sentence of the copy of the agency never ends with ", em breve", to the owner and the admins either: the request may wait for the copy of a property that went with the broker.
- **Waits for the copy of a property that left** (`waits_for_property_copy`, only for the owner and the admins) †: "Este pedido espera. Um imóvel que saiu com um corretor ainda não foi copiado para ele. Os dados são apagados depois disso. Pode demorar se o imóvel tiver uma locação em vigor.", and "Você não precisa fazer nada." when nothing is asked of the reader. It comes before the situation, which leaves out every sentence that says when the data is erased. Without the name of the broker: it may be another one than the broker of the customer. E and a rental in force say it by themselves, and it is not there.
- E comes before the others. F: open, no `can_contest`, and `contest_until` before today, with either no contest or the document attached. If `attach_until` is over without the document: "O prazo para anexar terminou. O pedido vai ser encerrado, e nada será apagado."
- "Motivo da contestação: {texto}" after "Motivo".
- To the broker, in A: "Se você concorda, não precisa fazer nada. Você continua atendendo o cliente normalmente."

| Button | When | |
|---|---|---|
| "Contestar" (default) | `can_contest` | section 4 |
| "Anexar pedido escrito" (default in C, `outline` in A) | `can_attach` | section 5 |
| "Abrir pedido escrito" (`outline`) | `can_open_document` | new tab, as customer files. Beside it: "Cada abertura fica registrada." |
| "Cancelar pedido" (`outline`) | `can_cancel` | section 6 |

**360 px:** text, then each button on its own full-width line, 44 px. **1280 px:** buttons side by side.

**While loading** nothing is rendered in this place. **If it fails:** "Não foi possível verificar se há pedidos para apagar dados deste cliente." + "Tentar novamente". It must not fail in silence: a term may be running.

"Remover cliente" and "Unir com outro cadastro" stay; the 409 `refused` shows the API message, as today.

## 4. Contesting: sheet "Contestar o pedido"

1. "Pedido: apagar {o que} de {cliente}." Whole customer: "Pedido: apagar todos os dados do cliente, {cliente}."
2. Without the document: "Depois da contestação, a imobiliária tem um prazo para anexar o pedido escrito da pessoa. **Se anexar, os dados são apagados.** Se não anexar, nada é apagado."
   With it (B): "**O pedido escrito da pessoa já foi anexado. A sua contestação fica registrada, mas não impede que os dados sejam apagados** depois de {contest_until}."
   This one is an `Alert` in the warning tone, right above the field, and part of the description of "Enviar contestação". Opening the sheet, and the one that answers about a closed deal, reads the request again before the button is available, also waiting for the network when there is none; if the document arrives with the sheet open and the page learns of it, the text changes, is announced, and what was typed stays.
3. "Não dá para retirar nem mudar a contestação."
4. `Textarea` "Motivo da contestação", required, up to 500. Help: "O titular e os administradores leem o motivo. Não escreva CPF, telefone ou renda do cliente. O motivo também sai na exportação dos dados do cliente." Error when empty: "Diga por que você contesta."

Button "Enviar contestação" / "Enviando…". Success: closes, read again, focus on the heading of the notice, toast "Contestação enviada."

**The document arrived between the reading and the click** (409 `conflict`): the sheet stays open with what was typed, text 2 becomes the one of B, with focus, and "Enviar contestação" has to be pressed again.

409 `refused` (term over, already contested, no longer open): the sheet stays open with the API message and what was typed, to copy, and the request is read again behind it.

## 5. Attaching: sheet "Anexar pedido escrito"

1. "Anexe o documento em que {cliente} pede para apagar os dados."
2. In C, with `contest_until` before today: "**Ao anexar, os dados são apagados em seguida. Não dá para desfazer.**" Otherwise: "Nada é apagado antes de {contest_until}. Depois dessa data, os dados são apagados, mesmo com contestação. **Não dá para desfazer.**"
3. The file, as in section 2, required.
4. "Senha atual", only in the first case of 2 (`attach_needs_password`). Emptied after every refusal; the file stays. 422 `current_password` on the field; 429 as in section 2.

Button "Anexar" / "Enviando… {N}%", destructive in the first case of 2. Success: focus on the heading of the notice, toast "Pedido escrito anexado." Errors of the file on the field; 409 `refused` as in section 4.

## 6. Cancelling

`ConfirmDialog` "Cancelar o pedido?": "Nada será apagado. Para apagar depois, é preciso fazer outro pedido, com um novo prazo." Buttons "Voltar", "Cancelar pedido" / "Cancelando…". Not destructive. Success: the notice leaves, focus on the name of the customer (`h1`), toast "Pedido cancelado. Nada foi apagado." Without an answer (none, or an error of the server), it says so only when the list of cancelled requests has it, cancelled by a person: the system also cancels, when the customer was erased another way. If not, a notice that stays: "Não deu para confirmar se o pedido de {dia} para apagar dados foi cancelado. Confira em Pedidos para apagar dados antes de repetir." † Never the name: the data may already have been erased. Limit: two requests of the same day have the same sentence.

## 7. Page "Pedidos para apagar dados" (`/clientes/apagamentos`)

**Purpose:** find what has a term running, and see how the others ended. The buttons of section 3 are here too: the broker may have to contest without seeing the customer any more.

**How a person finds out:** the e-mail (section 9); the block in Início; the notice in the record; the notices of section 8; a third tab. No fourth button in the header of Clientes.

- **Início:** block "Pedidos para apagar dados ({N})", **first of the page**, only for what the reader can still contest, or has to attach after a contest. Up to 5: {o que}, customer (no link when removed or gone with a broker, and "Responder" / "Conferir" then go to this page: the record does not open; without a name, "Cliente que saiu da imobiliária" for who left), "Contestar até {data}" or "Anexar até {data}", earliest date first. "Ver pedidos". Not rendered while loading or failed.
- **Tabs** of `/clientes/pedidos` and `/clientes/avisos`: "Pedidos", "Avisos", "Apagar dados", each with its number. The row wraps (`flex-wrap`): with two-digit numbers it does not fit in 360 px.

**Layout:** "← Clientes"; `h1`; description "Pedidos feitos em nome do cliente. Nada é apagado antes do prazo de cada um."; tabs; `NativeSelect` "Situação" (`?situacao=`): "Em aberto" (default), "Dados apagados", "Cancelados", "Encerrados sem documento", "Todos". 20 per page, `Pagination`, API order.

A `<ul>` in one `Card` at every width, as in "Avisos"; at 1280 px the buttons go to the right of the text. Each item: `h2` "Apagar {o que}"; the customer (underlined link to the record, or plain text with `is_contact_removed`, also in Início; `contact_name: null`: nothing in applied whole-customer requests, else "Cliente que você não atende mais", muted, no link); the texts of section 3; the buttons.

| Status | Text |
|---|---|
| `open` | section 3 |
| `applied` | "Dados apagados em {closed_at}." |
| `cancelled` | "Cancelado em {closed_at}. Nada foi apagado." "Cancelado por {nome} em…" when the API sends who; without it, no "Sistema", because it may also be a customer the reader no longer sees |
| `fallen` | "Encerrado em {closed_at}, porque o pedido escrito não foi anexado até {attach_until}. Nada foi apagado." |

All of them have an icon and text, never only color: `CalendarClock`, `CircleCheck`, `CircleX`, `FileX`.

Both reasons are null when the reader does not see the customer: the line is not there. With `can_contest` and no name: "Você não atende mais este cliente, mas foi quem trouxe. Ainda pode contestar."

| State | Behavior |
|---|---|
| Loading | 6 rows |
| Empty, "Em aberto" | icon `CalendarClock`, "Nenhum pedido em aberto", "Quando a imobiliária pedir para apagar dados de um cliente trazido por um corretor, o pedido aparece aqui.", "Ver todos os pedidos" |
| Empty, another | "Nenhum pedido nesta situação", "Ver todos os pedidos". "Todos": "Nenhum pedido ainda", "Ver clientes" |
| Error | "Não foi possível carregar os pedidos." + "Tentar novamente" |
| 403, individual account | shared "Acesso não permitido" |

## 8. The seven new notices

| `kind` | Sentence |
|---|---|
| `erasure_requested` | "Pedido para apagar dados do cliente" |
| `erasure_contested` | "Pedido para apagar dados do cliente: contestado" |
| `erasure_attached` | "Pedido escrito anexado ao pedido para apagar dados" |
| `erasure_cancelled` | "Pedido para apagar dados do cliente: cancelado" |
| `erasure_applied` | "Dados do cliente apagados" |
| `erasure_fallen` | "Pedido para apagar dados do cliente: encerrado sem o documento" |
| `erasure_term_ending` | "O prazo para anexar o pedido escrito está acabando" |

- Each of them has the link "Ver pedido", to `/clientes/apagamentos` (`?situacao=` of the kind). The date is there, not in the notice.
- `actor_id: null`: "Sistema". `erasure_applied` with `about: null`: no line of customer, because the record may no longer exist.
- Owner and admin now receive notices of customers they did not bring. The description of the page becomes "O que outras pessoas fizeram em clientes que você trouxe e em pedidos de que você participa."

## 8.1 What leaves changed after the request (agency only)

- **When:** at the end of the term more would leave of the properties than what was confirmed, so nothing was erased (`items_waiting_since`). The API sends it only to who can answer; the others read nothing about it.
- **In the request** (record and page), `h3`: "O que será apagado de {cliente} mudou. Confira para continuar.", without the name when it does not come. Below: "Enquanto ninguém conferir, nada é apagado. Espera desde {data}, há {n} dias." and "Conferir". "Atrasado" with `is_late`, except while a closed deal waits for its answer too: one of the two is late, and the API does not say which. "Os dados serão apagados em breve." never shows while it waits.
- **Início:** with the questions, before any term, with "Conferir".
- **Notice `erasure_items`:** "O que será apagado mudou. Confira para continuar.", "Enquanto ninguém conferir, nada é apagado." † and "Ver pedido". For a customer who left with a broker (`waits_in_departures`): the name without a link, or "Cliente que saiu com um corretor" † when none comes, and only "Ver em Quem saiu" †, which leads to the list there, because that request is in no other one. Already confirmed and without a name: only "Ver pedido". No code nor address of a property.
- **Sheet "Conferir o que será apagado"** †: "Pedido para apagar todos os dados do cliente, {cliente}, feito em {data}. Desde então, mudou a lista do que será apagado nos imóveis." †, the same lists about properties as in "Pedir para apagar" (none: "Hoje, nenhum imóvel, autorização ou arquivo de locação sai junto." †) and "Senha atual". Effect, read by the button: "Ao confirmar, todos os dados do cliente são apagados em seguida. Não dá para desfazer." †, and the button is "Confirmar e apagar". With a closed deal to answer: "Falta também responder sobre o negócio fechado. Até lá, nada é apagado." †, and "Confirmar".
- **Sending** takes the ids that are on the screen. 409 `conflict`, or another list read meanwhile: the same notice, focus, empty password and new click as when asking. 409 `refused`: the message of the API and "Fechar". 403: "Você não pode mais responder a este pedido." 404: "Não encontramos este cliente." Lost answer: "Não deu para confirmar se a conferência foi registrada. Confira no pedido antes de tentar de novo." †
- **Success:** "Confirmado. Os dados são apagados em seguida." † or "Confirmado. Nada foi apagado ainda." †; focus on the heading of the request.

## 9. E-mail to the broker

- **Subject:** "Conteste até {dd/mm}: dados de um cliente" †
- **Body:** "Na conta {conta}, pediram para apagar dados de um cliente que você trouxe." / "Você pode contestar até o fim do dia {contest_until}. Se não contestar, os dados são apagados depois dessa data, quando nada mais obrigar a guardá-los, e não dá para desfazer." † / "Veja em:" {site}/clientes/apagamentos?conta={id} / "Responder a este e-mail não vale como contestação. Responda só pelo link." †, because an answer reaches the support / "O Imobflix nunca pede sua senha ou código por e-mail."
- **With the date.** It is fixed when the request is made, and two requests for the same customer on the same day have the same one, so one e-mail is right for both.
- **Straight to the page of requests,** not to the notices: a term is running. The question of the account before opening is the one that `/clientes/avisos` already has; the path enters the same list.
- Not sent when there is no request of that customer still open.

**Daily e-mail:** it now also reaches owner and admin about these requests. "Na conta {conta}, há avisos novos sobre clientes que você trouxe ou sobre pedidos para mudar quem trouxe um cliente ou apagar dados dele." Subject and the rest do not change.

## Keyboard and screen readers

- Order in the notice: heading, text, "Contestar" or "Anexar pedido escrito", "Abrir pedido escrito", "Cancelar pedido".
- Sheets open at the title. The text about what is erased and when is the description of the final button (`aria-describedby`), so it is read before sending. "Cancelar o pedido?" opens on "Voltar".
- Enter in "Senha atual" sends the form, as in every form; Esc asks before discarding a reason or a file.
- After an action removes its button, focus goes to the heading named above, never to the page body.
- Changing "Situação" keeps the focus and a status region says the total.
- 320x256: the sheets scroll whole, with the footer in the flow. Names of 120 characters and reasons of 500 wrap.

## Checks

- 360 and 1280 px, light and dark, axe: record with each situation A to F, as broker and as admin; the three sheets; the dialog; the page in each situation and empty; Início; the seven notices; three tabs with two-digit numbers.
- No number of days in any text: change the two constants in the mock and only dates change. Turn of the year.
- The whole request, one block and one file; an earlier request without the document; the 200 with two dates; wrong password; 429.
- Contesting on the last day, and with the term over while the sheet is open: what was written can still be copied.
- An admin who is the broker sees "Contestar" and none of the others. A colleague sees nothing. The broker never sees "Abrir pedido escrito".
- Reasons with HTML shown as text. Individual account: no page, block, tab or new request.
