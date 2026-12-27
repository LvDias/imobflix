# Customer ownership in an agency (T3)

Uses `phase-2-shared.md`; adds to `phase-2-contacts.md`, `phase-2-board.md`, `phase-2-deal.md`, `phase-2-privacy.md` and `phase-2-agenda.md`. Source: `../accounts-and-team.md`, criteria 20 to 30, 69, 71 and 76. API rules: `../../conventions/customers-ownership.md`.

**Only in an agency.** Every block below is rendered only when `getContact` answers `origin` or, outside the record, when the active account is an agency. In an individual account the screens, texts and requests stay as they are.

## Who sees what

| Block | Owner, admin | Who brought the customer | Person in charge only |
|---|---|---|---|
| "Atendimento": who brought, person in charge | yes | yes | yes |
| "Trocar responsável" | yes | no | no |
| "Voltar ao meu valor" | only on customers they brought | yes | no |
| "Cadastro repetido" | yes | no, not even that it exists | no |
| "Quem trouxe: revisar" | yes | no | no |
| "Unir com outro cadastro" | yes | yes, two customers they brought | no |
| Export, anonymize | yes | no | no |
| "Quem trouxe este cliente?" on registering | yes | every broker | every broker |

Buttons a person cannot use are not rendered. The way in through a deal (`access: "deal"`) never opens the record, so nothing here applies to it.

**Vocabulary.** "Quem trouxe" for the origin, never "dono" or "origem" (that is already the lead source). "Responsável" for the person in charge. "Da imobiliária" for a customer of the agency.

**Names.** The API sends member ids; names come from `useAllMembers`. The reader is "{nome} (você)". While members load: a skeleton on that line only. If they fail: "Não foi possível carregar os nomes." + "Tentar novamente", once per page, with the focus going to the title of the section; the lines say "Não carregado". In the pages of Clientes that are a list ("Avisos", "Pedidos sobre quem trouxe", "Pedidos para apagar dados", "Quem trouxe: revisar") it is under the list, so that it moves nothing when it arrives late, and only when an item has a name to show: in "Avisos" one may have none. An id that is not in the loaded list: "Pessoa que saiu da conta".

## 1. Record: who brought, person in charge

New `RecordSection` "Atendimento" (`#atendimento`), right after "Contato", also in "Ir para". Two `Value`s:

| Label | Content |
|---|---|
| "Quem trouxe" | "{nome}" or "Da imobiliária" |
| "Responsável" | "{nome}" or "Sem responsável" |

Action: "Trocar responsável" (`variant="outline"`), or "Escolher responsável" when there is nobody.

**360 px:** heading, then the button (44 px) on the same line when it fits, below it when not; values one under the other. **1280 px:** same place in the left column, values side by side, as in the other sections.

### Sheet "Trocar responsável"

`FormSheet` with `MemberPicker` (one), legend "Responsável", the current person selected, and "Sem responsável" as the last option. `MemberPicker` needs that extra option; nothing else in it changes.

Below the list, a `role="status"` region that follows the choice. Each sentence is its own paragraph:

| When | Text |
|---|---|
| Always, once the choice differs | "Quem trouxe o cliente não muda. Os negócios continuam com os responsáveis de cada um." |
| The person before loses access | "**{nome} deixa de ver este cliente.** Continua vendo os negócios de que cuida, mas perde os follow-ups sem negócio, que ficam sem responsável." |
| Another person is chosen | "{nome} passa a ver o cadastro." Not shown for owner, admin or who brought the customer: they already see it |

**The person before does not lose access,** and the second sentence does not appear, when there was nobody, when they brought the customer, or when they are owner or admin. Same exceptions as the merge sheet: one shared function.

- While members load: the picker's own loading rows; "Salvar" does nothing until they arrive. If they fail: the picker's own error. So the generic sentence of the merge sheet is not needed here.
- No second dialog: the change can be undone by choosing the person again.
- "Salvar" / "Salvando…". Without a change it closes and sends nothing.
- Success: closes, focus back on the button, toast "Responsável alterado." The customer and the follow-ups are read again.

| Refusal | Behavior |
|---|---|
| 409 `conflict` | shared text and "Recarregar" |
| 409 `refused` | form alert with the API message: "Esta pessoa já atende outro cadastro com este documento. Una os dois cadastros antes de trocar o responsável." Below it, inside the alert, "Ver cadastro repetido": closes the sheet without asking to discard, reads the customer again and moves focus to the notice of section 3 |
| 422 `assignee_id` | on the field, with the API message |
| 403, 429, network | shared, in the form alert |
| 404 | shared "Não encontramos este cliente" |

## 2. "Voltar ao meu valor"

For who brought the customer, one `Alert` (`role="note"`, `History` icon) per item of `origin.changed_by_others`, at the top of the section that has the data, before its values. It does not say who changed it: the API does not tell.

| Block | Section | Name in the text |
|---|---|---|
| `document` | Documentos pessoais | "o CPF" or "o CNPJ" |
| `rg` | Documentos pessoais | "o RG e o órgão emissor" |
| `address` | Endereço | "o endereço" |
| `birth_date` | Sobre a pessoa | "o nascimento" |
| `marital_status` | Sobre a pessoa | "o estado civil" |
| `profession` | Sobre a pessoa | "a profissão" |

- Text: "Outra pessoa alterou {dado} em 20/12/2026. Até 19/01/2027, você pode voltar ao valor que tinha preenchido." The second date is the change plus 30 days, in `America/Sao_Paulo`.
- Button "Voltar ao meu valor" (`outline`), accessible name "Voltar ao meu valor: {dado}".
- `document` and `rg` need `customer:document`. Without it, the notice is not rendered.
- Several in the same section: one `Alert`, a `<ul>` with text and button per item.

**360 px:** text, then a full-width button. **1280 px:** the same, with the button at its own width: the section is narrow in both.

**Confirmation.** `ConfirmDialog`, title "Voltar ao seu valor?", description "Vamos trocar {dado} pelo último valor que você preencheu. Não dá para mostrar esse valor antes, e o atual não fica guardado.", button "Voltar ao meu valor".

- During the request: button `aria-disabled`, "Voltando…".
- Success: read the customer again; a CPF or RG that was open goes back to masked. The notice leaves, focus goes to the section heading, toast "Seu valor voltou."

| Refusal | Behavior, as a `FormAlert` in the section, with focus |
|---|---|
| 409 `refused` | "Não há mais um valor seu guardado para este dado. Ele fica disponível por 30 dias." The customer is read again and the notice leaves |
| 409 `conflict` | "O cadastro mudou. Confira e tente de novo." The customer is read again; the notice stays if the value is still kept |
| 422 | the API message, such as "Este documento já está em outro cadastro." |
| No answer, or an error of the server | the customer is read. With another version and the value no longer kept: as done. If not: "Não deu para confirmar se o seu valor voltou. Confira este dado antes de repetir." † Limit: a value whose 30 days ended while somebody changed another field also counts as done |
| 403, 429, 404 | shared |

## 3. Repeated customers, for owner and admin

### Notice in the record: "Cadastro repetido"

When `origin.repeated` has items, an `Alert` (`role="note"`, `Users` icon) above the sections, in the place and layout of `DuplicateNotice`. It only looks at CPF or CNPJ.

- Heading `h2` "Cadastro repetido", `tabIndex={-1}`.
- "Este CPF também está em:" ("Este CNPJ" for a company), then a `<ul>`: name as an underlined link to the record, "Quem trouxe: {nome}" or "Da imobiliária", and "Responsável: {nome}" or "Sem responsável".
- **Same origin** (same `owner_id`, or both of the agency): button "Unir cadastros", accessible name with the customer's name. Opens `MergeSheet` with that person chosen.
- **Different origins:** no button. One sentence below the list: "Cadastros de origens diferentes não podem ser unidos. Cada um continua com quem trouxe."
- There is no "Não é repetido": the document is the same, and the API has no way to record it.
- An empty or missing list renders nothing. It comes with the record, so it has no loading or error of its own.

**360 px:** each item is name, origin, button, one under the other. **1280 px:** name and origin on the left, button on the right; full page width.

### Page "Quem trouxe: revisar" (`/clientes/revisar`)

**Purpose:** owner and admin check registrations marked "Eu trouxe", starting from those that look like a customer the agency already had.

**Way in:** in the header of Clientes, the link-button "Revisar quem trouxe ({N})" (`outline`), beside "Novo cliente", only when N is above zero. N is `meta.total`. While loading or failed, it is not rendered and nothing else on the page changes. On 360 px it goes below "Novo cliente", full width.

- "← Clientes"; `h1` "Quem trouxe: revisar"; description "Clientes que os corretores marcaram com “Eu trouxe”."
- Text above the list: "Marcar como revisado só tira o cliente desta lista. O cadastro e quem trouxe não mudam."
- Order of the API, newest first, 20 per page, shared `Pagination` (`?pagina=`).

| Part | Content |
|---|---|
| Customer | name, underlined link to the record |
| Who | "{nome} marcou “Eu trouxe” em 20/12/2026" |
| Mark, when `is_repeated` | `CircleAlert` + "Parece repetido", warning tone, then "A imobiliária já tinha um cliente com o mesmo documento ou WhatsApp." and the underlined link "Ver o cadastro anterior" (accessible name "Ver o cadastro anterior, parecido com {nome}") |
| Action | "Marcar como revisado" (`outline`), with the name in the accessible name. Without an answer the list is read again: "Não deu para confirmar se o cliente {nome} foi marcado como revisado. Veja a lista: se ele ainda estiver nela, marque de novo." † It leaves with the access. |

**360 px:** `<ul>` of cards in that order, full-width button. **1280 px:** `Table` with "Cliente", "Quem trouxe", "Registrado em", "Situação" and the action; without the mark, "Situação" says "Sem repetição". The switch is at `lg`; from 360 to 1023 px it is the list.

**No "Unir" here.** The two always have different origins, one of a broker and one of the agency, and the API refuses that merge.

**Reviewing:** no dialog, since nothing is lost. The body sends the `is_repeated` that was on screen. The row leaves, focus goes to the next one or, with none, to the `h1`; toast "Marcado como revisado." The list and N are read again. A row may come back marked, if it became repeated meanwhile: that is expected.

| State | Behavior |
|---|---|
| Loading | 6 rows |
| Empty | icon `ListChecks`, "Nada para revisar", "Os próximos clientes marcados com “Eu trouxe” aparecem aqui.", "Ver clientes" |
| Error | "Não foi possível carregar a lista." + "Tentar novamente" |
| Page past the end, after reviewing the last row | goes to the last page that exists |
| 404 on reviewing | the row leaves; toast "Este cliente não está mais na lista." |
| 403 on the page, also in an individual account | shared "Acesso não permitido" |
| 403, 429, network on reviewing | toast with the shared text; the row stays |

## 4. Merge

The notice about who loses access is in `phase-2-privacy.md`. Besides it:

**Different origins, known before asking.** The comparison already brings `origin` of the two. When `owner_id` differs, step 2 shows, in place of the result: "Estes cadastros têm origens diferentes e não podem ser unidos.", then "{nome A}: trazido por {pessoa}." and "{nome B}: da imobiliária.", and "Voltar". There is no "Unir cadastros".

**Refusals of the server.** Told apart by the code:

| 409 | Text |
|---|---|
| `conflict` | "Um dos cadastros mudou. Confira o resultado de novo.", as today |
| `refused` | the API message, in the form alert, with focus. It keeps the choice |

The messages: "Unir apagaria um dado preenchido por quem trouxe o cliente. Só essa pessoa pode unir estes cadastros."; "Não dá para unir estes cadastros. Fale com quem administra a conta."; and the one about different origins, only if the origin changed meanwhile.

**Coming from a refused change of person in charge** (section 1), the person who stays is the one of the record that stays. The notice says who loses access, so no extra text.

### A broker merging two customers they brought

- **Button:** "Unir com outro cadastro", in "Dados e privacidade", also for the reader who is `origin.owner_id` and has `customer:write` and `customer:document`. "Exportar dados" and "Anonimizar" stay with `customer:manage`. On a customer they only attend, the button is not rendered.
- **Step 1,** only for them, below "Escolha o outro cadastro de {nome}.": "Só dá para unir clientes que você trouxe." The search also brings customers they only attend; choosing one leads to the message of different origins in step 2.
- **Steps 2 and 3, refusals and the notice of who loses access:** the same.
- **"Este documento já está em outro cadastro: {nome}."**: "Unir cadastros" appears by the same rule.
- **"Há outros clientes com este WhatsApp",** in the deal, does not know who brought each one, so it has no button for a broker. In an agency, its last sentence becomes: "Se for a mesma pessoa e você trouxe os dois, abra um dos cadastros e use “Unir com outro cadastro”. Se não, fale com quem administra a conta." In an individual account it does not change.

## 5. Agenda: "Sem responsável"

- In an agency, the text becomes: "Estes follow-ups eram de quem saiu da conta ou deixou de ver o cliente ou o negócio." In an individual account it stays "Estes follow-ups eram de quem saiu da conta."
- The items say "Sem responsável": the API sends no one when the person no longer sees the customer or the deal.
- "Passar para…": the person chosen must see the customer or, when there is one, the deal. Otherwise 422 on `assignee_id`, on the field. In an agency, help under the legend: "Só quem já vê este cliente." or, with a deal, "Só quem já é responsável por este negócio, ou administra a conta."
- Everything else, including empty, loading, error and keyboard, stays as in `phase-2-agenda.md`.

## 6. Export limit

In an agency there are two limits per person, 10 per hour and 50 in 24 hours, and the answer does not say which one was reached. One text is true for both:

"Você chegou ao limite de exportações, de 10 por hora e 50 por dia. Tente de novo em {tempo}."

- {tempo} from `Retry-After`: up to 59 minutes, "12 minutos"; from 60 on, rounded up in hours, "1 hora", "5 horas". Without the header: "Tente de novo mais tarde."
- In the form alert, with focus, as today. The button stays available. In an individual account the text of 10 per hour does not change.
- No counter and no warning before the limit: the API does not send how many are left.

## 7. Registering: who brought the customer

A required `RadioField` in the four places that register a customer. Nothing is selected, ever: not by role, and not from the customer registered before.

- Legend "Quem trouxe este cliente?"
- Help: "Para mudar depois, a outra parte precisa aceitar."
- Error, also for 422 on `ownership`: "Diga quem trouxe este cliente."

| Reader | Options, in this order |
|---|---|
| Broker | "Eu trouxe" (`me`), "A imobiliária entregou" (`agency`) |
| Owner, admin | "Eu trouxe" (`me`), "A imobiliária" (`agency`) |

An owner or admin cannot choose a broker; there is no text about it.

| Where | Position | Notes |
|---|---|---|
| "Novo cliente" | after WhatsApp, before "Mais dados" | never inside "Mais dados" |
| Quick creation in the column | after WhatsApp, before the possible matches | one option per line. After "Adicionar" it clears with the other fields |
| "Novo negócio" and "Adicionar participante" | after WhatsApp, only while registering a new customer | goes away with "Buscar cliente cadastrado", and the choice is cleared |

- **"Usar este cadastro"** sends only the customer's id, without `ownership`: nothing is registered.
- Changing the option does not clear the possible matches: they do not depend on it.
- Submitting without it: the first field with an error gets the focus, in the order of the form; on this one, the first radio.
- The kind of the active account comes with the session, so the field is there from the first render. If the API refuses `ownership` because the account is individual, the message goes to the form alert.
- **360 px:** each option is a full-width 44 px line. **1280 px:** the same, inside the 480 px sheet or the column. In quick creation, "Adicionar" and "Cancelar" stay reachable by scrolling the column.

## 8. Giving a deal does not give the customer

In "Editar" of the deal's people (`PeopleForm`), a `role="status"` region below "Responsáveis". It appears when the choice **adds** someone whose role is broker, and leaves when that person is taken off.

- One: "{nome} vai ver este negócio, com o nome e o WhatsApp dos clientes. O cadastro completo não vai junto, a menos que {nome} já tenha acesso a ele."
- Several: "{nome} e {nome} vão ver este negócio, com o nome e o WhatsApp dos clientes. O cadastro completo não vai junto, a menos que já tenham acesso a ele."
- For owner and admin, one more sentence: "Para dar acesso, troque o responsável na ficha do cliente." It is not a link: leaving would lose what was chosen. The customers are already links in the deal, behind the sheet.
- It is information: it does not block "Salvar" and has no dialog. While members load there is no one to choose, so it needs no loading.

## 9. Who came in only through the deal

`access: "deal"` in a participant, and `restricted` in what is missing (criterion 21). The person reads the name and that something is missing, never what.

- Text, wherever what is missing appears (deal, participants, "Fechar negócio"): "Falta dado do cliente. Fale com quem o atende." For who left with the broker (`left_on`), whom nobody there can complete: "Este cliente saiu da imobiliária. Para fechar, remova-o do negócio em Participantes." † with "Ver participantes" †, which takes the focus there. From "Fechar negócio" it closes the sheet first, and asks before discarding what was typed; from the board it opens the deal at the participants. In Participantes itself: "Este cliente saiu da imobiliária. Para fechar, remova-o do negócio." †, without the button.
- **When who left is the main customer** (a deal closed in time and reopened): "O cliente principal saiu da imobiliária, e não dá para colocar outro no lugar dele. Para vender a outra pessoa, crie um negócio novo." †, in the three places and without the button: the API refuses a main customer of another origin (409). The sheet "Reabrir negócio" opened in the deal says before: "O cliente principal saiu da imobiliária. Depois de reabrir, pode não ser possível fechar este negócio de novo." † Known limit: from the board it does not say so, because the card does not tell who left.
- The name is text, not a link, in the participants and in every follow-up (`contact.access`): the record answers 404 to this person.
- "Fechar negócio" shows a block with the name and the text, without fields, and does not read the record. It counts as one item. Pressing the button takes the focus to it and reads the deal again: if a colleague already filled in the data, the block leaves, the focus goes to the button and what was typed stays.
- With `access: "full"`, or in an individual account, nothing changes.

**Follow-up without anyone in charge.** "Editar" shows "Sem responsável" already chosen and saves `assignee_id: null`, so the text or the date can change alone. A new follow-up always asks for the person.

## Keyboard and screen readers

- Order in the record: header, "Cadastro repetido", "Ir para", sections. The notice does not take the focus when the page opens.
- In the sheet of section 1, arrows change the radio and the status region speaks the consequence once, without moving focus.
- Esc closes the sheet; with another person chosen it asks to discard, as in every `FormSheet`.
- After an action that removes its own button, focus goes to the place named in each section, never to the page body.
- "Parece repetido" and who loses access are text, never only a color. Targets are 44 px below `md`.
- At 320 px wide no name is cut and nothing scrolls sideways; names have up to 120 characters and wrap.

## Limits

- The review list does not name the older customer: the API sends only the id.
- It brings every "Eu trouxe" not reviewed, newest first. If it grows, the API sorts the marked ones first; the screen never sorts only its own page.
- Emptying a protected data, or removing a file, of who brought the customer is refused with the API message, in the form alert or the toast.
- The broker finds out that a value changed on opening the record. Other notices come in T5.

## Checks

- 360 and 1280 px, light and dark, axe: record with each notice, sheet with and without loss of access, review list with and without mark, merge refused by origin, export at the limit.
- Each block with owner, admin, who brought, only in charge, and in an individual account: nothing of this file appears there, and no new request is made.
- Registering in the four places, with each role, without a choice, with a possible match used and refused; in an individual account the field and `ownership` are not there.
- A broker merging two of theirs, one of theirs with one they only attend, and without `customer:document`.
- 320x256: the sheet of section 1 keeps the focused field visible.

## The deal held because its broker left

Turned off: without a hold nothing changes. Rules in `../../conventions/customers-ownership.md`, "The end of a hold".

- **Board, list and deal:** badge "Retido até {data}", with a lock.
- **Deal:** neutral notice with the day, who left ("O corretor" without the name) and what happens after it, by `hold.deal_leaves` and `hold.customer_leaves`: both go to the broker, only the deal, only somebody of the deal (named by `leaving_contact_ids`), or nothing, when it is of the agency and there may be a commission.
- **Who already left with the broker** (`left_on`): the name without a link, and "O cadastro foi entregue ao corretor em {data}.".
- **Record of the customer:** the same day, who brought them and left, "Se o negócio não fechar até lá, o cliente é entregue ao corretor. Use os dados do cliente só para este negócio.". "Pedir mudança" is not offered.
- **Mark as lost, close, "Liberar":** each says what leaves before it is done, and sends only the confirmations of what it said (`confirms_customer_leaves`, `confirms_deal_leaves`, `confirms_property_leaves`). Closing never takes the deal, so it never sends the second. From the board, the sheet reads the deal first: the card has only the day.
- **"Liberar"** is in the notice of the deal, for `customer:manage` (owner and administrator). It asks first, unless nothing leaves.
- **Something else leaves (422 in a confirmation):** the page stays, reads the deal again and shows "O que sai da imobiliária mudou. Confira e confirme de novo." with the focus, above the new warning. What was typed stays, and nothing is sent without a new click.
- **What leaves changes in a read** with the sheet or the question of "Liberar" open: the same warning, focus and new click. The question closes.
- **Somebody of the broker who is not in the deal** (`hold.leaves_outside_deal`): "um cliente do corretor que não está neste negócio", after the names or alone. They may never have been in it.
- **A property of the broker leaves** (`hold.property_leaves`) †: losing, closing and "Liberar" say "Um imóvel do corretor também sai da imobiliária.", also when nobody else leaves; closing adds "O imóvel não volta." The notice of the deal says "Quando o negócio terminar, ou no fim do prazo, um imóvel do corretor também sai da imobiliária.", and what is said after it is done, "Um imóvel do corretor também saiu da imobiliária." Never which one: who ends the deal may be a colleague who does not see it. The document is replaced as when a customer leaves, because pages kept hidden may show the property.
- **A customer leaves:** as in anonymizing, the document is replaced, with the notice in the new page, and the other tabs are told by the ids of the customers and of the deal. Known limit: the API does not say the id of who is not in the deal, so another tab that shows only that person keeps them until it is read again.
- **Known limits of forgetting:** the other tabs are told only in the same browser. A colleague on another computer, and any page when the daily routine ends the hold, lose the data at the next read.
- **Description typed and not saved:** the page asks about it before the question of "Liberar" or the sheet opens. "Continuar editando" goes back to the text; "Descartar" goes on. What is typed while the request is on its way is lost, because the page cannot stay, and the notice says so.
- **Something typed in another tab** that showed who was delivered or anonymized: the document is replaced without asking, because staying would keep the data. The notice of the new page adds, only when something was typed, "O que você estava digitando ou enviando pode não ter sido salvo. Confira antes de repetir.", and then stays until it is closed. With the recovery codes on the screen it also says "Os códigos de recuperação saíram da tela. Se você não os guardou, desative e ative de novo para gerar outros." A merge still asks: nothing has to go.
- **Known limit:** a tab that showed Comissões, or the history of who joined or left a deal, is replaced at any delivery or anonymization, because there a name has no id.
- **Known limit of a merge:** when the read of the discarded record is still on its way as the merge is announced, the tab does not mark it. An anonymization that follows can leave the old name there until the person changes page.
- **The deal is gone (404)** after the page said that a customer leaves: taken as done, with "Não encontramos este negócio. Ele pode já ter saído da imobiliária." An earlier try may have been saved without an answer.
- **"Liberar" without an answer, or refused with 409:** the deal is read again. Gone, as above; there but no longer held, the same cleaning as when it works, and the page of the deal opens again with "Este negócio não está mais retido. Os dados que saíram não aparecem mais aqui." †, without who released it. Still held, or not read: "Não deu para confirmar se o negócio foi liberado. Confira em Negócios antes de repetir." †, and the cleaning is done at the first reading of the deal, while the document is open, that shows one of the two.
- **After the deal leaves:** back to the list. A deal that stays keeps its page, also when a customer was delivered.
- **Refused (409):** the text of the API, where the action was. "Novo negócio" stays, and says why it was refused.

## Before leaving: "O que vai e o que fica"

The block "Fica na imobiliária" of each customer opens, only when the API sends `agency_copy_days`, with "Fica na imobiliária, sem aparecer nas telas, e é apagado depois de {n} dias da saída do cliente, menos os dados que ficam guardados por causa de um negócio fechado e os textos e arquivos de negócios com outra pessoa." † Never "em {n} dias" nor a date: an open request or a file not checked keeps the copy for longer. Without the field, nothing about a term. In an account with Imóveis it goes on with "Os dados de quem está ligado a um imóvel ou a uma locação ficam guardados por mais tempo." †, always the same: the term skips the whole person, and the screen does not know who is in one.

**Who referred a customer** (`referral-and-reviews.md`) goes only when the person who leaves is the only one who wrote in it and the record of who referred goes too (criterion 18). The texts say the rule, never whether there is one. Only when the API sends `has_referrals`: with a customer that goes or is held, "O que não vai com você" says "Quem indicou um cliente só vai com você, com a observação e o motivo de não valer, se só você registrou e se quem indicou também for.", and "O que acontece" of who removes, "Quem indicou um cliente só vai para o corretor, com a observação e o motivo de não valer, se só ele registrou e se quem indicou também for."; the block of each customer says "Quem indicou o cliente, com a observação e o motivo de não valer, a não ser que só você tenha registrado e que essa pessoa também vá.".

**The properties** (slice f of P3) †, only the groups that have any; who captured none reads the page of before.

- **Summary:** one more line in each group: "130 imóveis", "1 imóvel" in the held ones, "2 imóveis em que você é captador" or, removing somebody, "2 imóveis sem captador".
- **Lists,** closed lines after the held deals and the customers ("The page", below): title, code, city; at most 100, the rented ones first, then "Mostrando 100 de 130."
  - "Imóveis que vão com você", or "Imóveis que saem da imobiliária": "Vão com fotos, arquivos, autorização e histórico de preços." In a rented one: "{código} tem uma locação em vigor. Por enquanto, ele não chega à sua conta (à conta do corretor). A imobiliária deixa de ver a locação." † [to confirm: whether the rental goes with the property]
  - "Imóveis que esperam": "Esperam porque um cliente ligado a eles está em um negócio retido. Vão com você (Saem da imobiliária) quando a retenção acabar. Até lá, ninguém pode mudar nada neles, e só o titular e os administradores os veem." In a rented one: "{código} tem uma locação em vigor. Por enquanto, ele não chega à sua conta (à conta do corretor), mesmo depois da retenção." † [to confirm: the same]
  - "Imóveis que ficam": "Os imóveis da imobiliária ficam nela, com arquivos e autorização." Then "Você deixa de ser o captador.", or, removing, "Ficam sem captador: depois, encontre estes imóveis em Imóveis, com o filtro “Sem captador”."
- **In sight, never in a closed line:** in "O que não vai com você" of who leaves, and in "O que acontece" of who removes: "As anotações internas dos imóveis ficam na imobiliária.", only when there are any. "1 imóvel removido não vai. Para levar, restaure antes de sair."; removing: "1 imóvel que {nome} removeu não sai. Só {nome} pode restaurar, e só antes da saída."
- **The sheet of the last step** counts them in sentences of their own: "Vão com você 3 imóveis. Esperam a retenção acabar 2 imóveis.", or "Saem da imobiliária 3 imóveis."

## Starting a departure: "Sair" and "Remover"

Only while `/me` says `departures_enabled`. Without it there is no way in and both addresses are "Página não encontrada".

- **Ways in:** Membros ends with "Sair da imobiliária" and "Ver o que acontece", for who is not the owner. "Gerenciar" has "Remover da imobiliária", a link to the page: it asks "Descartar a mudança?" † when the role was changed, and waits while it is saved.
- **The page** †: in sight, before the button: the summary with its numbers, "O que acontece" whole, "O que não vai com você" (removed properties, internal notes, removed customers, and "Negócios fechados ficam na imobiliária. Dos clientes que vão para você, você guarda só o imóvel e a data.", when a customer goes or is held, or a deal stays) and, for who removes, the customers with "Eu trouxe" without a review. Each list is a closed line, which reads nothing until it is opened: "Negócios retidos" ("2 negócios. Veja quais são e por que ficam."), "Clientes que vão com você" ("12 clientes. Veja o que vai e o que fica de cada um."), "Clientes que ficam" (only with a customer that stays: the deals that stay alone are in the summary, because they may be closed deals of customers that go), the properties, and "Negócios que você pode contestar" ("2 negócios. Você contesta depois de sair, na página da sua saída."). The numbers of the lines come from the preview, never from the list. No name in them. When something changed, no line opens by itself.
- **A rental in force** is always said in the closed line of the properties that go or wait: "1 com locação em vigor, que por enquanto não chega à sua conta." (removing, "que a imobiliária deixa de ver"). The API lists the first 100, the rented ones first. With more than that: "Há imóveis com locação em vigor, …", without a number, or "Nenhum com locação em vigor." †
- **The last step** is at the end of the page: "Sair da imobiliária" or "Remover {nome}". On a phone, "Ir para o fim da página" after the summary takes the focus to it. The sheet says what happens, with the numbers that were on the page when it was opened: "Você perde o acesso na hora. Vão com você 12 clientes e 8 negócios que você vê. Ficam retidos 2 negócios. Não dá para desfazer." † Who has no individual account, when the API gives a date, also reads "Você não tem conta individual: crie uma até o fim do dia 23/03/2027, ou os documentos e arquivos podem ser apagados." † Without the date, which is what the API gives today, and with a customer that goes or is held: "Você não tem conta individual: os seus clientes esperam até você criar uma." † With nothing on one side: "Vão com você 3 negócios que você vê, e nenhum cliente." †, "Vai com você 1 cliente, e nenhum negócio que você vê." †
- **Password**, and the code only after the API asks for it (422 on `code`): `/me` does not say who has the two steps on. A recovery code is accepted †. Neither goes to the still copy of a page that stopped (`data-not-kept`), and both are emptied on a refusal and on leaving the page.
- **The page changed** (409 `conflict`): the sheet closes, the page is read again, and the alert above the summary has the focus: "Algo mudou desde que você abriu esta página. Nada foi feito. Confira de novo antes de sair." When that read fails, it says so †. It never sends again by itself.
- **One request:** the sheet does not close while it is on its way, and the button of the page waits also after leaving the page and coming back.
- **Done:** who left goes to the page of the departure and every other tab drops the account. Who removed goes to the record of the departure, or only reads the notice when already on another page; the notice goes along while it is on the screen.
- **The customers who left with somebody:** the API does not say which. After a removal, also when its answer is lost, every other tab of who removed drops what it kept of customers and reads the page again; what was typed stays, and leaving that page opens a new document, because Next keeps earlier pages hidden. A sheet with text on any of them goes with it, and the new page says "O que você digitou não foi salvo.", or, when it was being sent, that it may not have been saved. This tab does the same when the person is already on another page, and, after a lost answer, when the sheet closes.
- **Known limits:** colleagues, and the same person on another computer, only see the change at the next read. When a read fails because of the network or of the server, what the page showed stays until the next one. Going back to the same page with another view or filter does not open a new document: it may show the old data until it is read again. When a page opens as a new document, only the sheets are looked at: what was typed in the page itself, and a question typed in the assistant with its sheet closed, are lost without a notice; a question of the assistant that was sent and not confirmed yet is said not to be saved.
- **The terms become required while the request is on its way:** the page waits for the answer and stays, with "Os Termos de uso mudaram." on top, until the person goes to another page. A page that opens the terms takes along the notice that is on the screen.
- **A lost answer:** "Não deu para confirmar se você saiu. Confira em Suas saídas antes de tentar de novo." †, or "…se {nome} saiu da imobiliária. Confira em Quem saiu…" †. For who leaves, this tab reads the session again, tells the others only when the account is gone (without a connection they would drop what was typed), and the page goes by itself when the account is gone.
- **An answer after the person went to another page:** a notice that stays says that it was not done, and why: "Você não saiu de {conta}. Senha incorreta.", "A remoção de {nome} não foi feita. …" †
- **404:** who leaves goes to "Suas saídas"; who removes goes back to Membros, "Esta pessoa já não faz parte da conta."

## The record of a departure

Rules in `../../conventions/customers-ownership.md`, "The record of a departure". Nothing here moves money.

- **The person:** `/configuracoes/seguranca/saidas` and `/{id}`, also without an active account. Segurança has the card "Suas saídas" only for who left an agency, or when that read fails (never on 404, nor with `departures_enabled` off). Turned off again, who already left still sees it: a term may be running.
  - Order: "Esperando você" (commissions to answer, each takes the focus to its deal), "Negócios retidos", the deals the agency ended in the 30 days before, the commission of the others.
  - "Aceitar" and "Não concordo" ask first. A lost answer reads the page again, and the deal says "Não deu para confirmar se a resposta foi enviada. Confira se ela aparece aqui antes de repetir." †, at once: the reading goes on behind it, and without network ends when that is back. A contest needs a reason (up to 500) and is sent once per deal; of an ended deal it also asks for a commission, in reais or as a share of the fee. A lost answer reads the page again behind the sheet, which keeps what was written and says "Não deu para confirmar se a contestação foi enviada. Confira o negócio antes de repetir." †.
  - **"Pedidos de clientes"** comes first, only when there is one, or when that read fails. Texts with † wait for Nanquim.
    - Waiting: "Responda até o fim do dia {answer_until}. Sem resposta, os dados são apagados quando nada mais obrigar a guardá-los." †, because a rental may still keep them. The day is always the one of the API. "Apagar dados" asks for the password, "Contestar" for a reason. Only one item (`block`, `document_kind`) is named in the title and in the question.
    - "Apagar dados" of the whole customer, when any property left with this person, says also: "Se esta pessoa é a única proprietária de um imóvel que ainda não chegou à sua conta, o imóvel, as fotos e os arquivos também são apagados. Se o imóvel tem outro dono, ele continua. São apagados só os dados desta pessoa, a autorização que só ela deu e os arquivos das locações em que ela está." †, and "Se houver locação em um destes imóveis, os dados podem ficar guardados por até 5 anos depois que ela acabar, e o imóvel espera até lá, mesmo que tenha outro dono." † (never a day: a rental in force has none) The same for every customer of that departure: the page does not know who is in a property. True for the copies only with the slice that takes the person out of them, which goes live together with the arrival.
    - Still in the agency (`is_held`, `was_removed`): the page says that the agency reads the answer †. With the written request attached, the warning comes before the reason; when it arrives meanwhile (409 `conflict`), the sheet stays, shows it with the focus and asks for a new click.
    - Arrived: no term. The whole customer is only erased in the record ("Abrir cadastro", in the individual account). For one item, "Já apaguei" † records the answer and erases nothing.
    - `contested_before`: "A contestação que você fez antes de sair não vale para a sua cópia. Responda de novo."
    - Correction: "Já resolvi" asks first †, because the name and the text leave the page for good.
    - Past the day and not answered yet: "O prazo terminou. Os dados são apagados quando nada mais obrigar a guardá-los." †, since the page does not know what still keeps them.
    - Over: answered, "Encerrado… Nada foi apagado por este pedido." † (`cancelled`), "Encerrado…, sem uma resposta sua. Os dados foram apagados." † (`expired`), "A imobiliária já apagou estes dados." † (`was_applied`). While a rental keeps the data, answered or not, no text says that it was erased †: "Você mandou apagar em {data}." or "Encerrado em {data}, sem uma resposta sua.", then with `kept_until` "Por causa de uma locação encerrada, os dados ficam guardados até {data} e depois são apagados. Eles não vão para a sua conta.", and with `waits_for_rental` "Por causa de uma locação em vigor, os dados só podem ser apagados depois que ela acabar. Eles não vão para a sua conta.", never with a day. After the answer: "Resposta enviada. Os dados ficam guardados até {data}." or "Resposta enviada. Os dados são apagados depois que a locação acabar." "Dados apagados." only when the answer says that nothing keeps them; without it, "Resposta enviada." The API no longer says who asked.
    - The top of the page says that the agency reads the answers about deals and commissions, and that each request says whether it reads that one †.
    - The customer arrives with the sheet open (409, or a new read): "Este cliente chegou à sua conta enquanto esta página estava aberta. Nada foi apagado." † with the focus, the password emptied and another click. Who arrived whole has only "Fechar". "done" always says the arrival that the page showed (`saw_arrival`).
    - "Suas saídas" counts the requests (`open_requests`) with the commissions, and says the nearest last day (`requests_until`) †.
    - Contesting after they recorded a request to erase the same customer (`has_own_erasure_request`), who is held or was removed: the sheet says first that the data may be erased all the same. For who left or arrived it says nothing of it, because a yes erases only the copy of the agency.
    - A lost answer: "Não deu para confirmar se a resposta foi enviada. Confira no pedido antes de tentar de novo.", and the request is read again.
    - Known limit: another tab keeps the first name and the initial of who was erased here until it reads again.
  - **"Seus clientes"** †, after the requests, only when there is one, and never with a name. The numbers come from the API.
    - Without an individual account of their own (helping in the one of somebody else is not one): "**{N} clientes esperam por você.** Crie a sua conta individual, que é grátis, para receber." and "Criar conta individual" (`/criar-conta?tipo=individual`). Only with `documents_until`: "Crie até o fim do dia {data}.", or "Para {n} deles, crie até o fim do dia {data}." when it is not the day of all, and what may be erased after it. Without it no text speaks of a term.
    - With the account: "Chegaram {n} de {N} clientes. Você pode sair desta página.", read again every 30 seconds while something can arrive, and "Abrir a conta individual". All of them: "Seus {N} clientes chegaram." and "Ver os clientes que chegaram", which changes to that account and opens the ones to check. The status region speaks only at the end.
    - `is_late`: "Alguns clientes ou imóveis estão demorando para chegar. Estamos tentando de novo e você não precisa fazer nada."
  - **"Seus imóveis"** †, only when there is one: the same, without any date, and "Criar conta individual" only where "Seus clientes" does not have it. Then the code of each: "chegou", "ainda não chegou" or "espera um negócio retido terminar". Never the title: one that disappears would tell that the agency erased the data. "Ainda não chegou" is also for one that never will, for the same reason. "Chegou como {código novo}", with the link, only while the individual account is the one on the screen. While one is missing: "Um imóvel chega depois dos clientes ligados a ele. As fotos chegam depois do imóvel, uma a uma. Um imóvel com locação em vigor ainda não chega à sua conta. Por enquanto, não há nada que você possa fazer aqui." [to confirm: never when it arrives]
  - **Início** †, first block, for who has `departures_enabled`: "Clientes de {imobiliária}". Without the account, how many customers and properties wait, the day of the documents and "Criar conta individual". With it, "Seus clientes estão chegando: {n} de {N}. Isso pode levar algumas horas. Você não precisa fazer nada e já pode usar a conta." (one: "Seu cliente está chegando.") and "Ver saída", until the last customer: a property may wait for months, and is only in the page of the departure.
  - **Início, before that block** †, while a request that erases has a term (`requests_until`): "Pedido de um cliente de {imobiliária}", "Um cliente pediu para apagar dados. **Responda até o fim do dia {data}. Sem resposta, os dados são apagados quando nada mais obrigar a guardá-los.**" and "Ver pedido". Without a name and without how many have the term, which the API does not say.
  - **"Negócios retidos"** says always, also when only customers of the agency are in them †: "Estes negócios ficam retidos até terminarem ou até o prazo de cada um. Depois disso, só os clientes que você trouxe vão para a sua conta. Os clientes da imobiliária ficam com ela."
  - **A held deal without a customer**, to who removes: "Cliente que saiu da imobiliária ou sem cliente informado." † The API does not tell one from the other.
  - **The delivery is paused** (`is_delivery_paused`: departures on, and the copy off, as after a restore) †. In this page, when a customer still waits, a deal is held, or a term to answer runs (`requests_until`), because only there silence erases: "A entrega está parada no momento. Se um cliente pedir para apagar os dados dele, o prazo para você responder continua valendo: sem resposta, os dados desse cliente são apagados quando nada mais obrigar a guardá-los." With only a property waiting: "A entrega está parada no momento." In "Negócios retidos", and under the day of the holds in the two summaries, of who leaves and of who removes: "Enquanto a entrega está parada, a retenção não termina pelo prazo." To who removes, also: "Mas o negócio só pode ser fechado até o último dia." †, because the agency cannot close it after that day. The summary of who leaves, in "O que acontece quando você sair": "A entrega está parada no momento: os seus clientes e imóveis saem da imobiliária, mas ainda não chegam à sua conta." No text promises an arrival meanwhile: `is_late` says nothing, the invitations to create the account lose "para receber", "Seus imóveis" loses where, how and in which order they arrive and keeps the sentence of the rental, Início says "Chegaram {n} de {N} clientes. Você já pode usar a conta.", and the page is read again every 5 minutes, not 30 seconds, while it says so: it goes back to normal by itself. Never that what waits is safe: after a restore a file may be missing, and a request without an answer still erases.
  - Never why a hold ended, nor by whom. A deal they could not open has no property.
- **The agency:** `/configuracoes/membros/saidas` and `/{id}`, for `customer:manage`, from "Quem saiu" in Membros, which is there only when somebody left. Each deal is in one group, in this order: "Esperam por você" †, right after the title and before the customers, the properties and "Sem responsável", only when there is any (a contest without an answer, or a deal that is not held and has no commission, or one that the broker did not agree with: `in_agency.waits_for_agency` says which), "Negócios retidos", then the others of the agency and the ones that left with the broker, each a closed line with how many, and how many are "sem responsável" †. A held deal without a commission stays with the held ones, which are open. A deal answered in this visit may go to a closed group: the group opens, with the answer or the refusal and the focus. An answer that is lost is not a refusal: the page is read again, and the deal says "Não deu para confirmar se a resposta foi enviada. Confira se ela aparece aqui antes de repetir." † (without connection, "Verifique sua conexão e confira…"), above what was recorded, if it was. When the page cannot be read again after the answer, the deal and the focus stay where they were until it is. In "Quem saiu", the row of the departure says "Esperam por você: {N}" †, only above zero. "Alterar comissão" goes away after one is accepted. The sheet shows the commission it replaces (`replaces_id`). When another person changed it, the save is refused, the sheet stays with what was typed, the warning says the new value, and the next save replaces that one, unless it was accepted. When the new one cannot be read, the old one is not shown, and there is a new try. When the answer to a save is lost, the commission is read again in the same way, and the warning says first "Não deu para confirmar se a comissão foi registrada. Confira o negócio antes de repetir." †: the next save replaces the one that is there, so there are never two. Without network it is not read, and the sheet says so, with the new try.
  - **"Imóveis"** †: "Imóveis que {nome} captou como corretor:", by code, "saiu da imobiliária" or "espera um negócio retido terminar". Always below them: "Quando um imóvel sai da imobiliária, ele some das telas. Os dados dele ficam guardados até a cópia para o corretor ser feita e o prazo da imobiliária acabar." † [to confirm by legal]. Never which one is missing, that a copy was made or that a property arrived: the page is the same in every case. For `property:manage`, always, "Ver imóveis sem captador" (`/imoveis?captador=ninguem&situacao=todas`).
  - "Liberar" is in the page of the deal, which has what the confirmation needs; here there is a link to it.
  - **A yes that waits** (`waits_for_property_copy`) †, without the name of the broker, who may be another one than the broker of the request: before it, "Se você concordar, os dados não são apagados na hora: antes, um imóvel que saiu com um corretor precisa ser copiado para ele. Pode demorar se o imóvel tiver uma locação em vigor."; after it, "Pedido aceito. Os dados são apagados depois que a cópia for feita." When it changes with the sheet open, the password is emptied and another click is asked for.
  - **"Procurar cliente que saiu"**, in "Quem saiu" only when somebody left, one closed line after the list: "Quando a própria pessoa pedir para corrigir ou apagar os dados dela." † Closing it empties the fields and what was found. A search of Clientes removidos that found nobody leads to it, already open (`#procurar`). The number goes in the body, never in the address nor in the cache, and the field and what was found are emptied on leaving the page. The still copy of a page that stopped does not have it either (`data-not-kept`, also in the search of Clientes removidos).
    - "Nome de quem está pedindo" is required when the number may be a WhatsApp, which two people may share. The API decides (422 on `name`) and the screen shows its message. The name is emptied together with the number.
    - Nobody, another name and two records are the same text, which sends to the broker who took care of the person.
    - Under the number: "Prefira o CPF ou CNPJ: mais de uma pessoa pode usar o mesmo WhatsApp." † In the sheet to erase after a search that may be by WhatsApp: "Mais de uma pessoa pode usar este número. Procure antes pelo CPF ou CNPJ. Se não aparecer, confirme com quem pediu o nome completo e o corretor que atendia: apagar a pessoa errada não tem volta." † The page shows no name, only the broker and the day, so the broker has to be checked too.
    - Found: "Os dados foram para {corretor} em {data}." and nothing else. Never whether the customer arrived or waits: the API does not say it, and the result depends only on what was asked, never on the customer: for a correction, "Pedido registrado. O corretor responde na página da saída dele." †; for an erasure, "Pedido registrado. A cópia da imobiliária não depende da resposta do corretor: ele responde só sobre a cópia dele." † Both are also true when the e-mail goes out later or the request is repeated.
    - "Corrigir dados" asks what to correct; "Apagar dados" says "Ao registrar, a cópia que ficou na imobiliária é apagada, sem esperar a resposta do corretor. Se um negócio fechado, uma locação ou a cópia de um imóvel ainda precisar destes dados, eles ficam guardados por enquanto e são apagados depois. Não dá para desfazer. O corretor recebe o mesmo pedido e responde só sobre a cópia dele." †, asks for the password, and its button is "Registrar e apagar" †. With the area of properties off, only the closed deal is named. What still needs the data keeps the whole copy, not a part of it. It never says "na hora", because the routine also erases later when the package was not checked yet, and the agency is not told which. Below, the same lists about properties as in "Pedir para apagar", read when the sheet needs them, and nothing when none leaves. Only the ids on the screen are sent. 409 `conflict`: "O que será apagado mudou. Confira a lista e confirme de novo.", with the focus, the password empty and another click. Until they are read there is no password and no button: "Não foi possível carregar o que será apagado." and "Tentar novamente" †.
    - A lost answer: "Não deu para confirmar se o pedido foi registrado." and how to go on. Correction: "Pode enviar de novo com as mesmas palavras: o pedido não se repete." Erasure: "Procure de novo com os mesmos dados: se o cliente não aparecer, o pedido foi registrado." †
  - **"Registrar pedido de um cliente"**, at the end of the page of who left: the same search and sheet, without a password, because it only tells the agency.
    - Found: the short name that this person knew. Otherwise "Nenhum cliente seu tem este número."
    - "Apagar dados" says before sending, never for "Corrigir dados": "Assim que você registrar, mesmo que a imobiliária recuse, o que ainda falta chegar à sua conta dos negócios deste cliente vai sem as anotações e sem os arquivos que não dizem de qual cliente são, porque podem ter dados dele. Não dá para desfazer." † The same for every customer: it does not tell whether the agency still has them.
    - Always the same end: "Pedido enviado à imobiliária. Este pedido é só para a imobiliária. Se os dados deste cliente vierem para a sua conta, apague lá também." The page never shows what the agency answered.
    - 409: the text of the API, and the requests of the page are read again.
  - **"Esperam a sua conferência"** †, first in "Quem saiu", only when there is one and only for owner and admin of an agency: who left, has to be erased, and waits because more would leave of the properties than was confirmed. "Estes clientes pediram para apagar os dados. Depois do pedido, mudou a lista do que será apagado nos imóveis. Enquanto ninguém conferir, nada é apagado." †
    - Each one: "Apagar os dados de {cliente}" †, or "de um cliente" † when the agency has no copy any more, then "Saiu com {corretor} em {data}." †, "O cadastro dele já foi apagado, porque o prazo acabou." † without the name, and "Conferir". The notice `erasure_items` leads here; no id goes in the address.
    - The sheet is "Conferir o que será apagado", as in Pedidos para apagar dados, and always says the broker and the day, so that nobody confirms the wrong person: "Pedido para apagar os dados de {cliente}, que saiu com {corretor} em {data}. Desde a última confirmação, mudou a lista do que será apagado nos imóveis." † Effect: "Ao confirmar, a cópia que ficou na imobiliária é apagada em seguida, menos os dados que ficam guardados por causa de um negócio fechado." †, or "O cadastro deste cliente já foi apagado, porque o prazo acabou. Ao confirmar, os dados dele são apagados também nos imóveis e nas autorizações para anunciar. O imóvel que é só dele perde os dados, as fotos e os arquivos." †, then "Os dados que foram com {corretor} não mudam. Não dá para desfazer." †
    - Confirmed: the row goes away and the focus goes to the title of the list, or of the page after the last one. Somebody else confirmed meanwhile: "Este cliente não espera mais a sua conferência." † and "Fechar". The page of who left tells nothing of it.
  - **"Esperam a cópia de um imóvel"** †, after it and only when there is one (`waits_for_property_copy` of the same answer): requests recorded after the customer left, which wait for the copy of a property. One closed line, "{N} clientes. Você não precisa fazer nada." †; open: "Um imóvel que saiu com um corretor ainda não foi copiado para ele. Os dados destes clientes são apagados depois disso. Pode demorar se o imóvel tiver uma locação em vigor. Você não precisa fazer nada.", then each one as above, without a button and never which property.
  - **"Pedidos de clientes"**, below them in "Quem saiu" and only when there is one: what who left recorded, for who has `customer:manage`. "Atrasado" comes from the API (`is_late`, from the 10th day).
    - Correction: "Já resolvi". Erasure: "Apagar dados" with the password, or "Recusar" with a reason.
    - Who left: only the copy of the agency. Who is held: everything, without a term to contest. Held, the sheet says that it can be cancelled in Pedidos para apagar dados until it is applied. Who had been removed: no "Apagar dados", a link to Clientes removidos instead; with a request already open, which has no button there, "Já existe um pedido aberto para este cliente. Acompanhe em Pedidos para apagar dados."
    - With Imóveis on in the account, the yes about who left (with the copy still there) and about who is held also says: "O cliente sai também dos imóveis e das autorizações. O imóvel que é só dele perde os dados, as fotos e os arquivos, e a autorização que só ele deu é apagada." † With Imóveis off, nothing about them.
    - Who left and whose copy the term already erased (`is_copy_erased`), in the list: "O cadastro deste cliente já foi apagado, porque o prazo acabou. Se você concordar, a pessoa sai também dos imóveis e das autorizações." † The sheet of the yes adds: "O imóvel que é só dela perde os dados, as fotos e os arquivos, e a autorização que só ela deu é apagada. Se um negócio fechado ainda guarda os dados, isso acontece no fim do prazo dele. Os dados que foram com {corretor} não mudam. Não dá para desfazer." † The sheet of the no: "Nada é apagado por este pedido, e a pessoa continua nos imóveis e nas autorizações. Não dá para desfazer." † No link to the record, and the yes sends `saw_held` false, with the password. When the term ends with the sheet open: "O prazo acabou enquanto esta página estava aberta: o cadastro deste cliente foi apagado, e a sua resposta não foi registrada. Leia de novo o que será apagado." †, with the focus, the password empty and another click. The notice of the reminder leads to this list. The page of who left does not change.
    - A yes says whether the page showed the customer as held (`saw_held`). When the hold ended meanwhile (409 `conflict`, or a new read), nothing is erased: the sheet says that it changed †, with the focus, shows what would be erased now, empties the password and asks for another click.
    - The yes also shows the same lists about properties as in "Pedir para apagar", read when the sheet needs them, and nothing when none leaves. Only the ids on the screen are sent. 409 `conflict`: "O que será apagado mudou. Confira a lista e confirme de novo.", with the focus, the password empty and another click. Until they are read there is no password and no button: "Não foi possível carregar o que será apagado." and "Tentar novamente" †. When the place of the customer changed too, only its text shows, because it asks to read everything again.
    - A request that is over while its sheet is open: "Este pedido não está mais aberto." and only "Fechar".
    - The answer takes the request out of the list, with the focus on the title of the section, or of the page after the last one †.
  - **A request to erase that was open when the customer left** (`is_only_agency_copy`), in Pedidos para apagar dados: no term, no link to the customer, "Este pedido apaga só a cópia que ficou na imobiliária" †. A no about a closed deal says "A cópia que ficou na imobiliária é apagada em seguida. Não dá para desfazer." †, unless another deal keeps the data.
- **Refused (409):** the text of the API with the focus, and the page is read again. In a sheet, what was typed stays.
- **No reason:** "O texto não foi guardado, porque os dados de um cliente deste negócio foram apagados.", to both. Known limit: this tells that somebody of the deal had their data erased, without saying who.
- **Another commission** recorded while the question of the answer is open: the question closes, with "A comissão mudou. Confira e responda de novo." in focus.
- **Not here yet:** the block of Início, customers on the way, what went and what stayed, the requests that this person records, and the version of the accepted rule, which the API does not bring.
