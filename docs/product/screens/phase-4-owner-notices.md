# Notices to who brought the customer

Adds to `phase-4-ownership-requests.md` and to `app-shell.md`. Source: `../accounts-and-team.md`, criteria 36 and 71.

**Only in an agency.** Each person reads only their own notices, the owner too. Nobody is told of what they did. In an individual account nothing here is rendered or requested.

A notice informs; a request asks for an answer. The two never share a list or a number.

## 1. Ways in

| Where | What |
|---|---|
| **Início** | Block "Avisos novos ({N})", right below "Pedidos para responder", only when N is above zero. Only the title, with the number, and "Ver avisos": they tell what already happened, and what is of today is below. Above it, **"Esperam por você em Quem saiu ({N})"** †, with "Ver em Quem saiu": the requests of customers of who left, what waits to be confirmed and the deals under "Esperam por você" in the page of each departure (`deals_to_answer`), from `waiting_in_departures`. It does not depend on the new notices: it stays with all of them seen, and goes away when the last one is answered. Not there with zero, nor for who cannot answer (`null`). While loading or failed neither is rendered |
| **Clientes** | Link-button "Avisos" (`outline`), "Avisos ({N})" with unseen ones, after "Pedidos". Accessible name "Avisos sobre os seus clientes, {N} novos" ("1 novo") |
| **Tabs** | The pages of requests and notices get, under the `h1`, `nav` "Pedidos e avisos" with "Pedidos ({N})" and "Avisos ({N})", in the pattern of Agenda. Each is a page with its own address and `h1` |
| **E-mail** | `/clientes/avisos?conta={id}` |

**Separate buttons, not one with the sum:** a new request is also a notice, and a sum would count it twice.

**360 px, header of Clientes:** "Novo cliente", then "Revisar quem trouxe ({N})" when there is one, each on its own line; "Pedidos" and "Avisos" share the last line, half each. At 320 px they go one under the other if the text does not fit.

**From the e-mail,** the question about another account works as in `/financeiro/avisos`. After "Ficar na conta atual", with an individual account active, go to Início.

## 2. Page "Avisos sobre os seus clientes" (`/clientes/avisos`)

"← Clientes"; `h1`; description "O que outras pessoas fizeram em clientes que você trouxe e em pedidos de que você participa."; the tabs; the list. API order, newest first, 20 per page, shared `Pagination`. No filter: what is new comes first and is marked.

One `<ul>` in a `Card` with `divide-y`, in every width. Not a table: the kinds have different data.

| Part | Content |
|---|---|
| Title | the sentence of section 3, semibold. When not seen, `Badge` "Novo" before it |
| Customer | `contact_name`, underlined link; plain text with `is_contact_removed`, also in Início. `about: null`: "Cliente que você não atende mais", muted, **no link**, for every cause. No field, deal or previous value: only what happened, who and when |
| Deal, in the `deal_*` kinds | `DealLink`. `deal: null` with `about`: "Negócio que você não acompanha mais", muted, no link. With `about: null`, nothing |
| `left_deal` | "Você não é mais responsável por este negócio." Also with `about: null` |
| Previous values | section 4 |
| Who and when | "{nome} · 23/12/2026 14:32", muted. Who left: "Pessoa que saiu da conta". `actor_id: null`, only in a request that another change cancelled: "Sistema", the same for every cause |

The link of the customer goes to `/clientes/{id}`; to `#atendimento` in `contact_assigned` and in the `request_*` kinds.

**1280 px:** the same, with customer and deal on one line. **360 px:** one under the other; links with a 44 px target.

## 3. Sentences

The same names of fields and, where the kind exists there, the same sentences of the timeline.

| `kind` | Title |
|---|---|
| `contact_edited` | "Cadastro alterado: {campos}" |
| `contact_merged` | "Outro cadastro unido a este" |
| `contact_assigned` | "Responsável pelo cliente alterado" |
| `contact_exported` | "Dados do cliente exportados" |
| `deal_edited` | "Negócio alterado: {campos}" |
| `deal_moved` | "Negócio mudou de etapa" |
| `deal_closed` | "Negócio fechado" |
| `deal_lost` | "Negócio perdido" |
| `deal_reopened` | "Negócio reaberto" |
| `request_opened` | "Pedido para mudar quem trouxe o cliente" |
| `request_accepted` | "Pedido para mudar quem trouxe o cliente: aceito" |
| `request_refused` | "Pedido para mudar quem trouxe o cliente: recusado" |
| `request_cancelled` | "Pedido para mudar quem trouxe o cliente: cancelado" |
| `customer_request` † | "Pedido de cliente registrado por um corretor que saiu", with "Ver pedidos de clientes" in the place of the customer |

† Text to be read. The link opens "Quem saiu", where the requests are.

- {campos}: names separated by commas, in the order of the API. An unknown name is left out; with none left, the sentence ends before the colon. With `about: null` there are no fields, so the same short form.
- The seven kinds of the requests to erase are in `phase-4-erasure-requests.md`, section 8.
- An unknown `kind`: "Mudança em um cliente seu". The page does not break when the backend is newer.

**Names of the fields**

| Customer | | Deal | |
|---|---|---|---|
| `contact_type` | tipo | `value_cents` | valor |
| `name` | nome | `due_on` | prazo |
| `whatsapp` | WhatsApp | `property_title` | título do imóvel |
| `email` | e-mail | `development` | empreendimento |
| `document` | CPF ou CNPJ | `floor_plan` | planta |
| `rg`, `rg_issuer` | RG, órgão emissor | `property_use` | uso do imóvel |
| `birth_date` | nascimento | `property_type` | tipo do imóvel |
| `marital_status` | estado civil | `description` | descrição |
| `profession` | profissão | `contract_url` | link do contrato |
| `address` | endereço | `fee` | honorários |
| `profiles` | perfis | `assignees` | responsáveis |
| `notes` | anotações | `parties` | participantes |
| `source` | origem | | |
| `legal_basis` | base legal | | |
| `first_contact_on` | primeiro contato | | |
| `external_reference` | referência importada | | |

## 4. Previous values

Only who brought the customer receives them: the API never sends them in the notices about requests, whose broker may not be who brought. The screen shows them only when `previous` has at least one. A `<dl>` inside the item, only with what came:

- In an edit: "Nome anterior", "WhatsApp anterior", "E-mail anterior".
- In `contact_merged`: "Nome que ficou de fora", "WhatsApp que ficou de fora", "E-mail que ficou de fora".

Plain, selectable text; the WhatsApp in the usual format. No link to call or write: it may no longer be the customer's.

Once, above the list, when any item of the page has one: "Os valores anteriores somem se o cliente passar para a imobiliária ou tiver os dados apagados."

Never in Início, in a toast, in an accessible name of a link or in the title of the page.

## 5. When a notice counts as seen

**When it was shown on the page of notices.** After the list renders with the tab visible, the screen sends the ids of the unseen ones on that page of 20. Opening Início or Clientes marks nothing, and neither does the e-mail.

- "Novo" stays until the person leaves or changes page, so that marking does not erase what they are reading. The numbers of the tab, Clientes and Início go down at once.
- Tab in the background: waits until it is visible. Stopped page (account changed in another tab): sends nothing. While the link of the e-mail asks which account to open, the list behind the question sends nothing either; it does after "Ficar na conta atual".
- If it fails: silent. They stay new and are sent on the next visit.
- No "Marcar como visto": it would be one more task, and nothing is lost, since seen notices stay in the list.
- Seeing the notice of a request does not answer it: it stays in "Pedidos para responder".

## 6. States

| State | Behavior |
|---|---|
| Loading | 6 rows; the tabs are already there, without a number |
| Empty | icon `Bell`, "Nenhum aviso ainda", "Quando outra pessoa mudar um cliente que você trouxe, o aviso aparece aqui.", "Ver clientes" |
| Error | "Não foi possível carregar os avisos." + "Tentar novamente" |
| Refresh failed | "Não foi possível atualizar os avisos." above the list, which stays |
| Names failed | shared `MemberNamesFailure`; the lines say "Não carregado" |
| Number failed | the button and the tab without a number |
| Page past the end | goes to the last page that exists |
| 403, or individual account | shared "Acesso não permitido" |

Previous values are personal data: the query lives under the `customers` key, so that anonymizing and losing the account clear it like the rest.

## 7. E-mail

One per day in each account, as in the e-mail of charges. Subject "Avisos sobre clientes". Body: "Na conta {conta}, há avisos novos sobre clientes que você trouxe ou sobre pedidos para mudar quem trouxe um cliente ou apagar dados dele.", "Veja em:" and the address, "Você recebe no máximo um e-mail destes por dia em cada conta.", "O Imobflix nunca pede sua senha ou código por e-mail." No name of a customer or of who acted, and no number. With `AGENCY_PROPERTIES_ENABLED` on, subject and sentence are the ones of criterion 61 of `../properties.md`.

## 8. Notices of a property

In an agency, only to the captor of a broker's own property (`belongs_to: "captor"`), when another person changes it. The same list, number, "seen" and e-mail. Source: `../properties.md`. Every text here is †.

| `kind` | Title |
|---|---|
| `property_edited` | "Imóvel alterado: {seções}" |
| `property_status_changed` | "Situação do imóvel alterada" |

- {seções}, in the order of the API and never with a value: `data` "dados", `price` "preço", `registry_number` "matrícula", `photos` "fotos", `files` "arquivos", `authorization` "autorização", `rental` "locação". An unknown one is left out; with none left, the title ends before the colon. An unknown `kind` with `property`: "Mudança em um imóvel seu".
- In the place of the customer, "IM-0042 · {título}", with the link to the record; plain text with `is_property_removed`. `property: null`: "Imóvel que não está mais disponível para você", muted, no link, without saying what happened to it.
- Several changes of one person in one day are one notice until it is seen, with the time of the last.

**With Imóveis on** (`property:read`), the page and its button speak of both; without it, the texts above stay:

| Where | Text |
|---|---|
| `h1` | "Avisos" |
| Description | "O que outras pessoas fizeram em clientes que você trouxe, em imóveis seus e em pedidos sobre eles." |
| Empty | "Quando outra pessoa mudar um cliente que você trouxe ou um imóvel seu, o aviso aparece aqui." |
| Button in Clientes | accessible name "Avisos, {N} novos" |

The title of the tab of the browser is "Avisos" in both.

**In the property,** in "Captação", for who has `property:manage` and is not the captor: "{captador} recebe um aviso quando outra pessoa muda este imóvel." Only in a broker's own property, once, and not in each sheet.

The list has the code and the title: it leaves the memory with the property, once the reader does not see it any more.

## Keyboard and screen readers

- Order: back link, tabs, list, pagination. The tab of the page has `aria-current="page"`.
- Each item is read in the order: "Novo", title, customer, deal, previous values, who and when. "Novo" is text, never only a color.
- Marking as seen says nothing and moves no focus.
- Changing page moves the focus to the `h1`.
- Names have up to 120 characters and wrap; nothing scrolls sideways at 320 px.

## Checks

- 360 and 1280 px, light and dark, axe: list with the 13 kinds, seen and not seen, with previous values, `about: null`, `deal: null`, `left_deal`, someone who left; empty; Início with the two blocks; header of Clientes for a broker and for an admin with something to review.
- Seen: only the ids of the visible page, once, never with the tab hidden or the page stopped; "Novo" stays; a failure keeps them new.
- From the e-mail: right account, another account, unknown account, individual account active, signed out.
- `about: null` never shows a name, a link, a field or a previous value.
- Properties: 320, 360 and 1280 px, a long title, a removed one, one not available and the situation; with Imóveis off, the texts of customers.
- Individual account: no block, no button, no page, no request.
