# Asking to change who brought a customer (T5b, part 1)

Adds to `phase-4-customer-ownership.md` (T3), whose vocabulary, names and shared states apply here, and to `phase-2-contacts.md`. Source: `../accounts-and-team.md`, criteria 33 to 36.

**Only in an agency.** In an individual account nothing here is rendered or requested.

## Who sees what

| Block | The broker of the request | Owner, admin | Colleague in charge only |
|---|---|---|---|
| "Pedir mudança" in the record | yes | yes | no |
| Open request in the record | yes | yes | no: `open_request` comes `null` |
| Accept, refuse | `can_answer` | `can_answer` | no |
| Cancel | `can_cancel` | `can_cancel` | no |
| Page "Pedidos sobre quem trouxe" | their own | all | their own, usually none |
| Lines in the timeline | yes | yes | yes, never with the reason |

"The broker" is who brought the customer or, in a customer of the agency, the person in charge. They may be an admin. Buttons follow `can_answer` and `can_cancel`; the screen does not redo the rule.

## 1. Record, section "Atendimento"

Below "Quem trouxe" and "Responsável", one of these:

| Situation | What is there |
|---|---|
| No open request, and the reader is the broker, owner or admin | Button "Pedir mudança" (`outline`), accessible name "Pedir mudança de quem trouxe" |
| Customer of the agency with nobody in charge, reader is owner or admin | No button. "Para passar o cliente a alguém da equipe, escolha antes o responsável." |
| Open request | The notice below, and no "Pedir mudança" |
| Anyone else | Nothing |

"Trocar responsável" stays in the heading of the section. The two are not side by side: one changes at once, the other only asks.

### Notice of the open request

`Alert` (`role="note"`, `ArrowLeftRight` icon, neutral tone) with a heading `h3`.

| Part | Text |
|---|---|
| Heading | "Pedido para passar o cliente para a imobiliária" or "Pedido para passar o cliente para {nome}" |
| Who and when | "{nome} pediu em 23/12/2026." |
| Reason, only when there is one | "Motivo: {texto}", plain text, line breaks kept, wraps |
| `can_answer` | "Nada muda até você responder." Buttons "Aceitar" (default) and "Recusar" (`outline`) |
| `can_cancel` | "Esperando a resposta de {quem}. Nada muda até lá." Button "Cancelar pedido" (`outline`) |
| Neither (another admin) | "Esperando a resposta de {quem}. Nada muda até lá." |

{quem}: when the broker asked, "outro administrador ou do titular" ("Esperando a resposta de outro administrador ou do titular."); when the agency side asked, the broker's name.

**360 px:** text, then each button on its own full-width line, 44 px. **1280 px:** buttons side by side, at their own width.

## 2. Asking: sheet "Mudar quem trouxe"

`FormSheet`. The person does not choose the destination: it comes from who brought the customer today.

1. "Pedido: passar {cliente} para a imobiliária." or "Pedido: passar {cliente} para {nome}."
2. "Nada muda até a outra parte aceitar."
3. "Se o pedido for aceito:" and a `<ul>` with the consequences of section 3.
4. `Textarea` "Motivo (opcional)", up to 500 characters. Help: "Não escreva dados do cliente, como CPF, telefone ou renda. O titular, os administradores e o corretor do pedido leem o motivo, e ele sai na exportação dos dados do cliente."

- Button "Enviar pedido" / "Enviando…". An empty reason is valid, so the button works on an untouched form.
- Closing with a typed reason asks to discard, as in every `FormSheet`.
- Success: closes, the record is read again, focus on the heading of the notice, toast "Pedido enviado."

| Refusal | Behavior |
|---|---|
| 422 `reason` | on the field; what was typed stays. The same limit is checked before sending, with the shared text |
| 409 `refused` | form alert with the API message, such as "Já existe um pedido aberto para este cliente." or "Precisa de outro administrador para responder." The record is read again behind the sheet |
| 409 `conflict` | "O cliente mudou. Confira e tente de novo."; the record is read again behind the sheet and the reason stays |
| 403, 429, network, 404 | shared |

## 3. What changes if it is accepted

One shared function writes these for the asking sheet and for the accept dialog. "Você" when the reader is the broker; the name otherwise.

**To the agency**

| When | Text |
|---|---|
| The broker is **not** in charge (someone else is, or nobody) and is not owner or admin | "**Você deixa de ver este cliente na hora.** Outra pessoa é a responsável por ele. Você continua vendo os negócios de que cuida, mas perde os follow-ups sem negócio." / "**{nome} deixa de ver este cliente na hora,** porque não é responsável por ele. Continua vendo os negócios de que cuida, mas perde os follow-ups sem negócio." With nobody in charge, the second sentence is "Ninguém é responsável por ele." |
| The broker is in charge | "Você continua como responsável e continua vendo o cadastro." / "{nome} continua como responsável." |
| Always | "Os valores que você podia recuperar com “Voltar ao meu valor” são apagados." / "{nome} não pode mais voltar aos valores que tinha preenchido." |
| Always | "Se você sair da imobiliária, o cliente fica nela." / "Se {nome} sair da imobiliária, o cliente fica nela." |

**To the broker**

| Reader | Text |
|---|---|
| Broker | "Você passa a ser quem trouxe este cliente. Se sair da imobiliária, ele vai com você, pela regra que você aceitou." |
| Owner, admin | "{nome} passa a ser quem trouxe este cliente. Se sair da imobiliária, o cliente vai junto, pela regra da imobiliária." |
| Owner, admin | "Só {nome} vai poder remover o cliente e os negócios dele." |

- The sentence about losing access is always the first and the only one in semibold.
- While members load, the names are a skeleton and the action waits. If they fail: `MemberNamesFailure`, and the action is not available, because the person would not know who loses access.

## 4. Answering and cancelling

`ConfirmDialog`, with the consequences as its content.

| Action | Title | Content | Buttons |
|---|---|---|---|
| Accept | "Passar o cliente para a imobiliária?" / "Passar o cliente para {nome}?" | Section 3, then "Para voltar atrás, só com outro pedido aceito." | "Cancelar", "Aceitar pedido" |
| Refuse | "Recusar o pedido?" | "Quem trouxe o cliente continua como está. Outro pedido pode ser feito depois." | "Cancelar", "Recusar pedido" |
| Cancel | "Cancelar o pedido?" | "Quem trouxe o cliente continua como está." | "Voltar", "Cancelar pedido" |

Accepting reads the customer first: "Aceitar pedido" stays off until then, also while there is no network. When the customer cannot be read, the question closes and the alert says why.

None uses the destructive color: no customer is erased. Losing access is said in words.

- Accepting sends the `version` of the customer the dialog was about, never one read on the click. Opening the accept dialog reads the record again. If who is in charge changed, the text changes before the button is available; if it changes with the dialog open, it closes and the section says "O cliente mudou. Leia de novo antes de aceitar.", with focus.
- If the request goes away with a question open, the question closes and the section says "Este pedido não vale mais.", with focus and no cause.
- An answer that arrives after the person left the page is said in a notice that stays until closed; a refusal adds "A resposta de “{ação}” chegou depois que você saiu da página." A refusal and a lost answer also say "É de um cliente que você abriu antes. Veja qual em “Abrir ficha”.", with the buttons "Fechar" and "Abrir ficha".
- During the request: the buttons of the notice are `aria-disabled` and the one pressed says "Aceitando…", "Recusando…" or "Cancelando…".

**Success, and the person still sees the record:** it is read again, the notice leaves, focus on the heading "Atendimento". Toasts: "Pedido aceito.", "Pedido recusado.", "Pedido cancelado."

**Success, and the person no longer sees it** (only on accepting to the agency): go to `/clientes`, replacing the address, with the focus on the `h1` and a notice that stays until closed: "Pedido aceito. O cliente agora é da imobiliária, e você não vê mais o cadastro." What was cached of that customer is dropped. The page "Não encontramos este cliente" never shows in between.

**Whoever asked and loses access later** finds the record gone. In an agency, the text of the 404 becomes, for everyone and every cause: "Ele pode ter sido removido, unido a outro cadastro ou passado para outra pessoa."

| Refusal | Behavior, as a `FormAlert` in the section, with focus |
|---|---|
| 409 `refused`, "Este pedido não vale mais." | the API message; the record is read again and the notice leaves |
| 409 `refused`, repeated document (only who sees both records) | the API message; the request stays open. With `origin.repeated`, also "Ver cadastro repetido", as in "Trocar responsável" |
| 409 `conflict` | "O cliente mudou. Confira e tente de novo."; read again |
| 403 | shared; read again |
| 404 | the shared page of customer not found |
| 429 | shared; the notice stays |
| Network, 5xx: the answer was lost | read again; "Não deu para confirmar se o pedido foi recusado. Confira na ficha do cliente antes de repetir." † (or "aceito", "cancelado"). The same to who left the page. When the customer is not given any more after reading again, a notice that stays says "Não deu para confirmar se o pedido foi aceito. Você não vê mais o cadastro deste cliente." †, over the page that says it was not found |

### Never a hint of a repeated customer

When a broker accepts and the agency already has a customer with that document, the system cancels the request. To the broker it must look like any request the system cancelled:

- the same "Este pedido não vale mais.", with nothing added: no cause, no list of possible causes, no "fale com a imobiliária";
- the same words in the list and in the timeline for **every** cancellation without an author;
- this rule is for everyone's screen, also owner and admin, so that nobody forwards a different text.

## 5. Page "Pedidos sobre quem trouxe" (`/clientes/pedidos`)

**Purpose:** find what waits for an answer, and see how the others ended. Answering happens in the record, never here: only the record knows who is in charge, and so who loses access.

**How a person finds out**

1. **Início:** block "Pedidos para responder ({N})", first in the page, only when N is above zero. Up to 5 lines: customer, change, date. Action "Ver pedidos". While loading or failed it is not rendered: it must not push the day's work around.
2. **Clientes:** link-button "Pedidos" (`outline`) in the header, always there in an agency, "Pedidos ({N})" when someone waits for the reader, accessible name "Pedidos sobre quem trouxe, {N} para responder". Order: "Novo cliente", "Revisar quem trouxe ({N})", "Pedidos". On 360 px one under the other, full width.
3. **The record,** by the notice of section 1.

**Layout:** "← Clientes"; `h1` "Pedidos sobre quem trouxe"; description "Pedidos para mudar quem trouxe um cliente." Filter `NativeSelect` "Situação" (`?situacao=`): "Em aberto" (default), "Aceitos", "Recusados", "Cancelados", "Todos". API order, newest first, 20 per page, shared `Pagination`.

| Part | Content |
|---|---|
| Customer | name, underlined link to `/clientes/{id}#atendimento`. `contact_name: null`: "Cliente que você não atende mais", muted, **no link**, for every cause |
| Change | "De {nome} para a imobiliária" or "Da imobiliária para {nome}" |
| Asked | "{nome} pediu em 23/12/2026" |
| Reason | "Motivo: {texto}", plain text, whole. Nothing when there is none |
| Situation | see below |
| Action | `can_answer`: link-button "Responder", accessible name "Responder ao pedido de {cliente}", to the same address |

| Status | Text |
|---|---|
| `open`, `can_answer` | `CircleAlert` + "Esperando a sua resposta", warning tone |
| `open`, others | "Esperando {nome}" or "Esperando outro administrador ou o titular" |
| `accepted` | "Aceito por {nome} em 24/12/2026" |
| `refused` | "Recusado por {nome} em 24/12/2026" |
| `cancelled` with an author | "Cancelado por {nome} em 24/12/2026" |
| `cancelled` without an author | "Cancelado pelo sistema em 24/12/2026" |

**360 px:** `<ul>` of cards in the order of the first table, "Responder" full width. **1280 px:** `Table` with "Cliente" (reason below the name), "Mudança", "Pedido", "Situação" and the action. The switch is at `lg`, as in "Quem trouxe: revisar".

| State | Behavior |
|---|---|
| Loading | 6 rows |
| Empty, "Em aberto" | icon `ArrowLeftRight`, "Nenhum pedido em aberto", "Quando alguém pedir para mudar quem trouxe um cliente, o pedido aparece aqui.", button "Ver todos os pedidos" |
| Empty, another situation | "Nenhum pedido nesta situação", button "Ver todos os pedidos" |
| Empty, "Todos" | "Nenhum pedido ainda", "Para pedir, abra a ficha do cliente e use “Pedir mudança”, em Atendimento.", "Ver clientes" |
| Error | "Não foi possível carregar os pedidos." + "Tentar novamente" |
| Page past the end | goes to the last page that exists |
| 403, or individual account | shared "Acesso não permitido" |

## 6. Timeline of the customer

| Change | Text |
|---|---|
| `ownership_requested` | "Pedido para passar o cliente para a imobiliária" or "Pedido para passar o cliente para o responsável" |
| `ownership_answered` | the same sentence, then ": aceito", ": recusado" or ": cancelado" |

Without an author the line says "Sistema", as the timeline already does, for every cause. The reason never appears.

## 7. Other screens

- **"Trocar responsável"** with an open request to the broker: one more sentence in its status region, once the choice differs: "O pedido para passar o cliente para {nome} é cancelado."
- **Unir:** the 409 `refused` message in the form alert, as every refusal there. No button from it: the sheet may be about the other record.
- **Registering:** the help "Para mudar depois, a outra parte precisa aceitar." is now true and does not change.

## Space for part 2, notices to the broker

Nothing is rendered for it now. What this design leaves ready:

- The page of notices is `/clientes/avisos`. When it exists, both pages get the same two tabs, "Pedidos" and "Avisos", in the pattern of Agenda, under the `h1`.
- In Início, notices go right below "Pedidos para responder", never mixed: one asks for an answer, the other only informs.
- A notice about a request links to the record, as here.
- "Cliente que você não atende mais" and the rule of no hint of section 4 apply to notices too.

## Keyboard and screen readers

- Order in the section: "Trocar responsável", values, notice, its buttons.
- The accept dialog opens with the focus on "Cancelar", and its description includes the first consequence, so that losing access is spoken as soon as it arrives: the record is read again on opening, and the text is in a polite live region that is there before it.
- Esc closes dialogs without answering. Enter never accepts from outside the button.
- After an action removes its button, focus goes to the place named above, never to the page body.
- Changing "Situação" keeps the focus on the select; the total is spoken by a status region: "3 pedidos".
- Situation is text, never only color. At 320x256, the accept dialog scrolls and its buttons are reachable; names have up to 120 characters and wrap.

## Checks

- 360 and 1280 px, light and dark, axe: record with the notice in its three forms, asking sheet, accept dialog with and without loss of access, list in each situation, each empty state, both timeline lines. Names of 120 characters, reason of 500.
- The four rows of who asks and who answers, plus an admin who is the broker, another admin watching, and a colleague in charge.
- Accepting: with someone else in charge, with nobody in charge, being in charge, and being an admin.
- Repeated document: what the broker reads in the alert, list and timeline is the same, letter by letter, as in a request cancelled by a change of person in charge.
- Two answers at once; answering what was cancelled; a reason with HTML shown as text.
- Individual account: no block, no page, no new request.
- 320x256: asking sheet and accept dialog.
