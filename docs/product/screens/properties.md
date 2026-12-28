# Properties, P1: register, find, record, link to a deal

Source: `docs/product/properties.md`, criteria 1 to 35, closed on 2026-12-23. Uses `phase-2-shared.md` (reading first, editing by section, `FormSheet`, 409, common states) and changes `app-shell.md`, `phase-2-contacts.md`, `phase-2-deal.md`, `phase-2-board.md`, `phase-2-closing.md` and `phase-2-privacy.md`. **(†)** is in "Gaps". The contract of P1a is `frontend/openapi.json`: it closes gaps 1 to 3, and wins where this file differs. **[research]** and **[confirmar]** as in the spec.

| Part | What of this file |
|---|---|
| **P1a**, may be built | sections 1, 2 and 4, and the record without owners, registry number, deals, "Criar negócio" and the alert of the closed deal |
| **P1b**, after T5 | "Proprietários", "Matrícula", sections 6 and 7 |
| **P1c**, after T5 | "Negócios", "Criar negócio", the alert of the closed deal, section 5 |
| **P4a** | "Locação" in section 3, with its notices on Início and what it changes in the header, in "Mudar situação", in "Remover" and in section 7. Criteria 64 to 66 and 83 to 88 |
| **P3**, reading | "In an agency" in section 3, and in section 6 and 7 |
| **P3**, writing | "In an agency" in section 2 |

What belongs to a later part is not rendered, not even as "em breve". With `PROPERTIES_ENABLED` off, there is no menu entry and the address gives "not found".

**Only in an individual account.** In an agency, until P3 is turned on: no "Imóveis" in the menu nor in the phone bar, the address gives the shared "not found", and nothing of sections 5 to 7 is rendered or requested. The same for the role Financeiro, with the shared 403. Everything follows `property:read`, `property:write` and `property:manage`.

## Vocabulary

| Concept | Say | Never |
|---|---|---|
| Property | "imóvel" | "unidade", "produto" |
| Owner of the property | "proprietário" | "dono"; "titular" is the owner of the account |
| Purpose | "finalidade" | "tipo", which in a deal is the category |
| Status | "situação" | "status" |
| Registry number | "matrícula" | |
| Code | "IM-0042", always whole | |

The tab title is "Imóvel · {brand}", never the address or the owner. The address of the page has only the id.

## Formats

- Sale: "R$ 650.000,00". Rent: "R$ 2.500,00 por mês". Both: two lines, "Venda" and "Locação". None: "Preço não informado", muted.
- Rent with what comes along: under it, "R$ 3.080,00 por mês com condomínio e IPTU". A yearly IPTU is divided by 12. Only one filled: "com condomínio" or "com IPTU". In the list, whose answer has only the total: "R$ 3.080,00 por mês com encargos". Equal to the rent: not shown.
- Sale with those two: under the price, "Condomínio R$ 480,00 por mês · IPTU R$ 1.200,00 por ano". Never added to the price.
- Area: "82 m²", "82,5 m²"; farms "12,5 hectares".
- Main features, in lists: up to three, by category: "82 m² · 3 quartos · 2 vagas"; land "450 m²"; commercial "60 m² · 2 salas · 1 vaga"; farm "12,5 hectares". Missing ones are left out. Singular: "1 quarto".

| Situação | Icon | Tone |
|---|---|---|
| Disponível | `CircleCheck` | success |
| Reservado | `Clock` | muted |
| Vendido | `Handshake` | muted |
| Alugado | `KeyRound` | muted |
| Fora do mercado | `CircleOff` | muted |

`StatusBadge`, always icon and word. Reservado is not a warning: nothing is wrong.

## 1. List (`/imoveis`)

**Purpose:** find a property while talking to a customer. In place of "Em breve".

- Header: `h1` "Imóveis", "Cadastrar imóvel" (default, `Plus`).
- Toolbar, in this order: search, "Filtros", "Ordenar". From lg, also "Finalidade" and "Situação" outside the sheet: they are the ones used most.

| Label | URL | Control |
|---|---|---|
| "Buscar por título, bairro ou código" † | `busca` | search, 300 ms. Also finds by city and condominium |
| "Finalidade" | `finalidade` | "Todas", "Venda", "Locação". A property of both appears in either |
| "Situação" | `situacao` | "No mercado" (default: Disponível and Reservado), then the five, "Todas" |
| "Autorização" (P2b) | `autorizacao` | "Todas", "Em vigor", "Vencendo ou vencida", "Sem autorização". With "Finalidade", only what counts for it. "Em vigor" includes the ones about to end; "Sem autorização", the ones that did not start yet |
| "Categoria" | `categoria` | the 17, in `optgroup`: "Residencial", "Comercial", "Terreno", "Rural" |
| "Cidade", "Bairro" | `cidade`, `bairro` | selects with what the account has (†). The city carries its state, as "Goiânia-GO": two states can have a city with the same name. "Bairro" waits for the city: "Escolha a cidade antes." |
| "Preço de", "até" | `de`, `ate` | `MoneyField`. With "Venda", the sale price; with "Locação", the rent without the other charges. With "Todas", off: "Escolha Venda ou Locação para filtrar por preço." |
| "Quartos" | `quartos` | "Qualquer", "1 ou mais" … "5 ou mais" |

- **The search never puts a CPF or CNPJ, whole or in part, in the address:** the rule of the customers' list, also in `PropertySearch`. Refused: "Aqui não dá para buscar por CPF ou CNPJ. Pelo código, digite IM-0042. Por preço, use os Filtros." In `PropertySearch`, which has no filters: "Aqui não dá para buscar por CPF ou CNPJ. Busque por título, bairro ou código, como IM-0042." † A search with only digits, as "0042", is refused too: it may be a part of a CPF.
- **With `owner_search_enabled` in `/api/me` and `customer:read`** (`../properties.md`, 16.1 to 16.8), the label is "Buscar por título, bairro, código ou proprietário" †, and what is typed never goes to `busca`: it stays only on the screen, with the page of its list, until the person leaves it. So the button of the browser to go back does not turn those pages. Nothing on the row says that it was found by its owner. The empty list keeps its text.
- "Ordenar" (`ordem`): "Alterados por último" (default), "Menor preço", "Maior preço", "Maior área", "Menor área". The two of price only with a purpose chosen, for the same reason.
- "Filtros (3)" opens the `Sheet` of the board, "Ver resultados" / "Limpar filtros". "Até" below "De": "O valor final não pode ser menor que o inicial."
- Changing the purpose clears the price range: a sale price makes no sense as a rent.
- After a change, polite: "12 imóveis encontrados."

| Width | Layout |
|---|---|
| **< lg** | `<ul>` of cards, whole card a target, one link: situation and code on the first line ("Disponível" † only for the screen reader: it is the usual one, and the other four keep the badge; the table always shows it), title (`font-semibold`, 2 lines), "{bairro}, {cidade}", price, features. The cover, when there is one, above the title |
| **≥ lg** | `Table`: "Imóvel" (the cover, when there is one; title as link, code under it), "Bairro" (city under it), "Preço" (right), "Características", "Situação" |

20 per page, shared pagination. Below the list, also in the empty states: "Imóveis removidos" (section 4), for who can restore something.

| State | Content |
|---|---|
| Loading | 10 rows |
| Empty | icon `Building2`, "Nenhum imóvel ainda", "Cadastre os imóveis que você vende ou aluga. Depois, encontre por filtro e ligue aos seus negócios. Eles ficam só na sua conta: cadastrar não publica anúncio." †, "Cadastrar imóvel" |
| The first list has properties | at its end, on the last page: "Os vendidos, alugados e fora do mercado não aparecem aqui." † and "Ver todos". Not with a search or a filter. No count: it always says the same, also when nothing is left out |
| Only the default filter hides them | "Nenhum imóvel no mercado", "Os vendidos, alugados e fora do mercado continuam guardados.", "Ver todos" |
| Filters | "Nada encontrado com estes filtros", "Limpar filtros" |
| Error | "Não foi possível carregar seus imóveis." + "Tentar novamente" |

## 2. Registering (`FormSheet`, `?novo=1`)

Short on purpose: enough to create it during a call. The rest is filled in the record.

In four steps (`FormSteps`), sent once, at the end:

| Step | Fields | "Salvar" |
|---|---|---|
| "O imóvel" † | 1 and 2 below, and who the owner authorized, in an agency | no: something mandatory is left |
| "Onde fica" † | 3 | yes, with "Preço, medidas e cômodos podem vir depois, na ficha do imóvel." † |
| "Preço (opcional)" † | 4 | yes, with "Medidas e cômodos podem vir depois, na ficha do imóvel." † |
| "Medidas e cômodos (opcional)" † | 5 | yes, as the main button, beside "Cancelar" |

**Steps, in every form that has them:**

- "Etapa 2 de 4" †, a bar with one line per step (`aria-hidden`), and the title of the step, `h3`, which takes the focus in each change.
- "Continuar" † (default) checks only the fields of the step. Enter does the same, and saves only in the last one. "Voltar" checks nothing. While something mandatory is left, "Cancelar" is beside "Continuar"; then "Salvar" (`outline`) takes its place, and the "Fechar" of the sheet leaves.
- Every step stays in the document: going back and forth loses nothing. What is typed is only in memory: never in the browser nor in the address, and neither is the step.
- A field that is refused, by the form or by the API, opens its step, with the focus on it. A message goes away when its field changes.
- Only for registering. In the record, each part is changed by itself, without steps.

The fields:

Each option of "Finalidade" and "Categoria" is a block with an icon, three per line from 360 px, two at 320 px and one with large text: no word is ever cut, so the text of the blocks is 13 px on a phone: native radios fill the blocks (`BlockField`). The message of a group comes before its blocks, and the focus goes to the first one.

1. "Finalidade": blocks "Venda", "Locação", "Venda e locação". Nothing selected: "Escolha a finalidade."
2. "Categoria": the 17 in blocks, under the names of the groups of the filter, each with an icon of its own. Nothing selected: "Escolha a categoria." The filters, the record and the developments keep the list.
3. "Estado (UF)", "Cidade", "Bairro". "Informe a cidade." / "Informe o bairro." State and city are `StateField` and `CityField` (`phase-2-shared.md`), with the cities of the account first. The neighborhood is an input with a native `<datalist>` of what the account already used (†), so that "Setor Bueno" is written one way. An account with properties in only one city finds the state and the city already filled †, free to change; it does not count as something typed, and never takes the place of what the person already chose.
4. "Preço de venda" and, or, "Aluguel por mês", by the purpose.
5. The areas, bedrooms, suites, bathrooms and parking spaces of that category. The last four are fields to type in, between "Um quarto a menos" † and "Um quarto a mais" † (44 px), also in the record and in the floor plans. Empty is "not said": the first "a mais" gives 1, and "a menos" on 0 empties it again. Screen readers hear "Quartos: 2" † after each tap.

- "Salvar" / "Salvando…". Success: the new record, focus on the `h1`, toast "Imóvel cadastrado: IM-0042."
- Changing the purpose or category hides the fields that no longer apply and does not send them; what was typed comes back if the person goes back.

### In an agency (P3, writing) †

Only with `can_register_properties`. First field, before "Finalidade": radios "Para quem o proprietário deu a autorização?", with nothing selected: "Escolha para quem foi a autorização." An individual account has no such field and sends none.

| Option | Help |
|---|---|
| "Imobiliária" | "O imóvel é da imobiliária e continua nela se você sair. A equipe vê, sem o proprietário e o endereço exato." |
| "Eu, como captador" | "O imóvel é seu e vai com você se você sair. O titular e os administradores veem. A equipe não vê." To the titular: "O imóvel é seu, dentro desta imobiliária. Os administradores veem. A equipe não vê." |

- To titular and admin, help of the group: "Para registrar no nome de um corretor, peça que ele cadastre."

### Fields by category

| | Apartamento, studio, flat, loft, cobertura | Casa, sobrado, casa em condomínio | Sala, loja, laje, ponto comercial | Lote, terreno | Chácara, sítio, fazenda |
|---|---|---|---|---|---|
| "Área privativa" / "Área construída" | m² | m², "Área construída" | m² | no | m², "Área construída" |
| "Área total" / "Área do terreno" | m² | m², "Área do terreno" | m² | m², "Área do terreno" | **hectares**, "Área do terreno" |
| "Quartos", "Suítes" | yes | yes | no | no | yes |
| "Banheiros" | yes | yes | yes | no | yes |
| "Banheiro privativo" | no | no | yes | no | no |
| "Salas", "Andares" | no | no | yes | no | no |
| "Vagas" | yes | yes | yes | no | no |
| "Andar" (0: "Térreo") | yes | no | yes | no | no |
| "Ano de construção" | yes | yes | yes | no | yes |
| "Mobiliado" | yes | yes | yes | no | yes |
| "Condomínio" (name) | yes | only casa em condomínio | yes | yes | yes |
| "Aceita financiamento", "Aceita permuta" | for sale, every category | | | | |

- Numbers: `inputmode="numeric"`, 0 allowed, "Use um número inteiro." Areas above zero, m² up to 2 decimals and hectares up to 4, "Informe a área, como 82,5." Suites above bedrooms: "As suítes não podem passar do número de quartos." Year: "Informe o ano com 4 números."
- In the record, "Aceita financiamento" and "Aceita permuta" are in "Preços", and the name of the condominium is in "Localização": the sections of the contract, which the history also uses.
- "Mobiliado", "Aceita…", "Banheiro privativo": `NativeSelect` with "Não informado", "Sim", "Não". A checkbox would turn "I do not know" into "no".

**Lost answer** (none, or an error of the server): "Não deu para confirmar se o imóvel foi cadastrado. Toque de novo em {botão}, sem mudar nada: ele não será cadastrado duas vezes." †, and without any answer "… Verifique sua conexão e toque de novo em…" †. The list is read again. Saving again with nothing changed registers nothing twice.

## 3. Record (`/imoveis/{id}`)

**Layout.** One column at every width. In view: the header, the notices, the first photos and "Falta preencher". Everything else is a closed row, in three groups: "Pessoas e negócios" † (captação, proprietários, autorização, negócios, negócios de outras pessoas, locação), "O imóvel" † (fotos, preços, características, localização, descrição, finalidade e título) and "Documentos e registro" † (matrícula, arquivos, anotações internas, histórico). "Remover imóvel" stays at the end, outside the rows.

**The rows** (`RecordRows`; the page of a colleague in an agency uses them too)

- Closed, a row has the title and what is inside: "R$ 650.000,00", "4 fotos", "2 em andamento", "Em vigor · R$ 2.500,00 por mês" †, or "Nada ainda" † in all the empty ones, except the authorization, which warns "Sem autorização" †. An owner among the removed customers: "Bia Inventada (removido)" † or, after the first, "Bia Inventada e mais 2 (1 removido)" †. Open, the content says it. The whole width opens and closes it.
- **What the content warns about shows in the closed row, first and with `TriangleAlert`:** a photo with a problem ("1 de 2 fotos com problema" †), no authorization, a photo not sent or still to arrive, a file on its way ("Enviando 1 arquivo" †) not sent ("1 arquivo não foi enviado" †) or without a certain answer ("Confira se o arquivo foi enviado" †; never its name or kind; one that the person cancelled, or a list that is full, says nothing), a rental whose end passed, months late or to check, an authorization without its signed file, a rental in force without its signed contract ("Falta o contrato assinado" †), a request to change side, and a block that did not load ("Não carregou" †) or did not update ("Não atualizou" †). Months late come before every other warning: "2 meses em atraso · Falta o contrato assinado · Em vigor · R$ 2.500,00 por mês".
- **Months late or to check** count only what was read, 12 at first: with more pages, "2 ou mais meses em atraso" †. Two limits: when only an older month is late, the row says nothing until "Carregar mais" or the link brings it; and a rental that ended with months late is not in the row until "Locações anteriores" is open.
- **What is above the rows comes with them.** The notices of "Enviar no WhatsApp", the closed deal and the list of the photos (not the images) are asked for together with the property, and everything under the header waits for the three, as the skeleton: one second at most, counted once, from when the property comes. One that fails, or that the person may not see, is not waited for. What comes later shows as it comes; while the list of the photos is still on its way, its place is an empty box, which leaves if there is none. Once shown, the record never goes back to waiting.
- "Abrir tudo" † above the rows, which then says "Fechar tudo" †. Nothing is remembered: the record starts closed each time that it opens, and stays as it was for who comes back to it by the browser.
- **Whoever is sent to a block finds it open:** by "Falta preencher", "Ir para Proprietários", a notice, `#localizacao` in the address, or `?locacao=` and `?mes=`. The title of the row takes the focus, and that opens it.
- Closed, the content is only hidden: a photo being sent goes on, and nothing typed is lost.
- **First photos:** up to 3, as one button, "Ver 4 fotos" †, that leads to "Fotos". Without any, who can edit has "Pôr fotos" †, which leads to "Adicionar fotos".

### Header

- "← Imóveis" (back to the list as it was); `h1` title; "IM-0042" with `CopyButton` ("Copiar código IM-0042"); `StatusBadge`; purpose, category and "{bairro}, {cidade}" in one line; the price, `text-xl`; and, with an icon each and only what is filled, bedrooms with suites, bathrooms, parking spaces and area †.
- **"Enviar no WhatsApp"** † (`outline`, first of the actions, new tab): a link to WhatsApp with the text ready and no number, so the person chooses the conversation, reads the text again there and sends it. Nothing is recorded, and nothing here says that it was sent. One line for each: category, bedrooms, district and city; suites, rooms and parking spaces; one area (of the whole land for lote, terreno and rural, with its unit); "Venda" and "Aluguel", by the purpose; "Condomínio", only the amount; "Código IM-0042"; and who sends it, "Ana Exemplo, CRECI-GO 00000." †, with the professional name and the CRECI of their own profile. What is empty is left out.
  - **Never in the text:** street, number, complement, block, unit, floor, CEP, name of the condomínio and reference points; owners, captor, whose the property is and "Pode ser repetido"; authorization and exclusivity, matrícula and files; fee, history of prices and rental; what is missing and when it changed; and what a person wrote freely: title by hand, description, notes and captions. The list is closed: a new field stays out until somebody adds it (`features/properties/shared/text-to-send.ts`).
  - **Only a property Disponível.** Reservado, Vendido, Alugado, Fora do mercado, or with its data erased: the button is not there. Removed: the record does not open, and "Imóveis removidos" does not offer it. **Without a price:** the button is there and the text says nothing of price.
  - With `property:read` in an individual account; in an agency, only for who sees the whole record. The photos do not go: the page cannot read them yet.
  - **Notices under the button,** which never stop it, read with it by a screen reader. Without a CRECI with number and state, or with one suspended, cancelled or of an intern: "O texto vai sem o seu CRECI, porque não há um ativo no seu perfil." † with "Conferir CRECI" †. For each purpose without an authorization in force: "Sem autorização em vigor para venda. Confira antes de enviar." † ("locação", "venda e locação"). What could not be read: "Não foi possível ler o seu CRECI. O texto vai sem ele." † and "Não foi possível conferir a autorização deste imóvel." † Until both are read the button is disabled.
  - **Limits:** a CRECI with number and state but no "situação" goes in the text, because the person did not say that it is not active. The district is typed by hand: a street written there goes too, as the list and the record already show it.
  - **[confirmar]** with the lawyer, before a real customer: whether sending a property to one person is advertising (Decree 81.871/78). If it is, what could not be read stops the sending: without checking the CRECI and the authorization, the button does not send.
- "Criar negócio" (default) and "Mudar situação" (`outline`).
- **Only for rent:** in place of "Criar negócio", "Registrar locação" or the way to "Locação" (see that section). No disabled button.
- **With a closed deal** and situation not Vendido: `Alert`, "Este imóvel tem um negócio fechado." + "Marcar como vendido". A property also for rent adds "Se foi uma venda, marque como vendido." †, because a rental may have been closed as a deal; it shows in Alugado too, since a rented property can be sold. It saves at once, toast "Situação alterada para Vendido."; focus on the `h1`. Without an answer the property is read again: already Vendido, it was done; if not, "Não deu para confirmar se o imóvel foi marcado como vendido. Confira a situação dele antes de repetir." † The alert leaves if the deal is reopened; the situation does not change by itself.

**"Mudar situação":** `FormSheet`, radios with the current one marked "(situação atual)". "Vendido" is absent when it is only for rent, "Alugado" when it is only for sale. "Salvar", toast "Situação alterada para {situação}." With open deals and one of the last three chosen: "{N} negócios em andamento usam este imóvel. Eles não mudam."

### "Falta preencher"

As "Falta para fechar": collapsed, "Faltam 4 dados" (`ListTodo`, `aria-expanded`), then buttons that open the section at the field. Order: fotos †, preço, área, quartos (when the category has them), CEP e número, proprietário, descrição. "Fotos" shows while there is none, not while they arrive from an agency, and leads to "Adicionar fotos". "Nada disso impede usar o imóvel." Complete: not rendered. **[research]** may change the list.

### Sections, each with "Editar"

| Section | Fields and texts |
|---|---|
| **"Finalidade e título"** | purpose, category, title. "Título": help "Escrito pelo sistema a partir dos dados. Você pode mudar." Also "Não escreva nome de pessoa: o título também aparece nos negócios e no Financeiro. Não escreva telefone nem o número do imóvel." †, since the deals keep a copy of the title after the owner is erased. The sheet that registers has no title. Changed by hand: "Você escreveu este título. Ele não muda com os dados." and "Voltar ao título automático" |
| **"Preços"** | "Preço de venda"; "Aluguel por mês"; for both purposes, "Condomínio por mês" and "IPTU" with radios "Por mês" / "Por ano"; for rent, "Garantias aceitas" (checkboxes: "Caução", "Fiador", "Seguro-fiança", "Cessão de quotas de fundo de investimento", "Título de capitalização" **[confirmar]**), "Disponível a partir de"; for sale, "Aceita financiamento" and "Aceita permuta". Below, "Ver histórico de preços" when it changed at least once |
| **"Características"** | the table of section 2, without the name of the condominium, "Aceita financiamento" and "Aceita permuta" |
| **"Localização"** | CEP, rua, número, complemento, "Bloco", "Unidade", bairro, cidade, UF, condomínio, "Pontos de referência (opcional)" † (three inputs, "Exemplo: a 200 m do parque"), in a closed row of the form that says what is in it or "Nada ainda", open when there is any or when one is refused. Under the title: "O endereço exato só aparece para quem tem acesso aos imóveis desta conta." |
| **"Matrícula"** (P1b, only with `customer:document`) | `SensitiveField`, as the CPF: masked, "Mostrar", "Alterar", "Cada consulta fica registrada na auditoria." Without the permission the section is not rendered, and "Falta preencher" does not mention it |
| **"Descrição"** | plain text with line breaks, up to 5.000. Help: "Não escreva nome, telefone nem o número do imóvel." With "R$" followed by a number: "A descrição cita um preço. Se o preço mudar, ela fica desatualizada." In `text-sm` with `TriangleAlert`, polite, never blocks |
| **"Anotações internas"** | "Não escreva senhas nem códigos de alarme aqui." "Só quem pode editar os imóveis desta conta lê." Up to 2.000 |

- **"Editar Preços", with a deal still open:** under "Preço de venda", "Os negócios em andamento continuam com o valor deles." † Nothing while the count loads, or when it fails.
- **Only what is filled is a row,** in "Preços", "Características" and "Localização". The rest is one line at the end, "Não informado: suítes, andar, mobiliado." †, and with nothing at all "Nada informado.". "Não" and zero are answers, and stay as rows.
- **Changing the category** loses fields: before saving, in the sheet, neutral `Alert`: "Ao salvar, estes dados saem: quartos, suítes e vagas." Only those that are filled. Same for the purpose: leaving rent, "o aluguel, as garantias e a data de disponibilidade"; leaving sale, "o preço de venda, o financiamento e a permuta". Condominium fee and IPTU stay, and so does the price history. "Salvar" then sends `accepts_loss: true`. If the API still refuses in `accepts_loss`, its message takes the place of the alert and the button becomes "Salvar mesmo assim".
- **From a category in m² to one in hectares, or back,** "Área do terreno" also leaves: "450 m²" must never become "450 hectares". The field shows empty with the new unit, to be typed again.
- The title that follows the fields shows a preview in the sheets of purpose and features: "Título: Apartamento de 3 quartos, Setor Bueno".

**Price history:** `Sheet`, `<ol>` newest first: "R$ 650.000,00 → R$ 630.000,00", "Venda", author, "23/12/2026 14:05". First value: "Preço informado: R$ 650.000,00". Emptied: "Preço retirado". 20 per page, "Carregar mais".

**"Histórico"** (last row): situation, prices, owners added and taken out, creation, removal and restoration, with author and date; "Carregar mais". Not the address nor the registry number: only "Localização alterada". A change without an author, here and in the prices, says "Autor não disponível".

### The property that arrived from an agency †

Only in the individual account of who left it. Loading or failing shows nothing.

- **The card,** first in the record: "Este imóvel chegou de uma imobiliária", "Em {data}.", without the name of the agency. Until somebody checks it: "O código agora é {código}. As anotações internas não vieram."; "Título, descrição, legendas e nomes de arquivos vieram como estavam e podem citar outra pessoa. Confira antes de publicar."; and only what applies: no owner (for `customer:read`), the authorization that ended with the departure or that was given to the captor, how many files did not come, with the kind of each one (`missing_files`) and never a name, an ended rental without one of the parties. Each with the way to its section, except the rental in a property only for sale, which has no such section. Why something did not come is never said, because the reason may be a person.
- **"Já conferi"** (`property:write`) leaves only the title and the date, with the focus on the title.
- **List:** badge "Chegou agora" until then, and `/imoveis?chegada=pendentes`, of any situation, with "Ver todos os imóveis". Nobody left: "Você já conferiu todos."
- **Início,** after "Clientes que chegaram": "Imóveis que chegaram ({N})", "Confira cada um.", "Ver imóveis".
- **Fotos,** for everybody who reads the property, until none is missing: "Faltam {n} fotos deste imóvel." and "Elas chegam sozinhas.", "Libere espaço para recebê-las." or ", que já tem 40. Remova alguma para receber as que faltam." While the delivery is paused, only how many are missing †. While they arrive by themselves the photos are read again every 30 seconds.
- **Histórico:** "Imóvel chegou de uma imobiliária", with the date only. What was changed before by somebody else says that it changed, and not from what to what: "Situação alterada", "Preço alterado".
- **Known limit:** a list does not say which file did not come, only the card says how many.

### "Fotos" (P2a)

The logo of the account drawn on them is in `../photo-logo.md`: a photo stays "ready", as it was, until it is made again with another one.

The first row of "O imóvel". Not designed before the build: the choices below are of the build, for review.

- For who has `property:write`: "Adicionar fotos" (several at once), "Evite fotos com pessoas, placas de carro ou documentos.", and "JPG, PNG ou WebP, até 20 MB cada. Até 40 fotos por imóvel. A primeira é a capa." More than fit: the first ones go, and the page says how many did not.
- One photo is sent at a time, each with its progress, its problem and "Tentar novamente". One that fails does not stop the others, except when they would fail for the same reason: no space, limit of sending, session. "Tentar todas de novo", with two or more, sends them in the order chosen. "Cancelar envio" keeps what arrived. At the end: "Envio terminado.", and "2 fotos não foram enviadas." when some failed. Without an answer, the photos are read again, the row says "Não deu para confirmar se a foto foi enviada. Toque em Tentar novamente: ela não será enviada duas vezes." † (without connection, "Verifique sua conexão e toque…"; with 40 photos there is no button: "Confira as fotos antes de repetir." †), and the end and the closed row say "Confira se 1 foto foi enviada" †, apart from the ones that surely failed. "Tentar novamente" never gives two. A new try that is refused before the API looks for the photo (session, permission, limit of sending) leaves the doubt, with its reason after it, also for the others of the queue.
- Each refusal is announced with the name of the file. A photo refused before it is sent says what to do: "Fotos HEIC ainda não são aceitas. Envie em JPG, ou tire um print da foto e envie o print." † and "A foto passa de 20 MB. Envie uma versão menor ou um print dela." † One with too many pixels is refused by the API: "A foto é grande demais. Envie uma versão menor ou um print dela." †
- Leaving while it sends asks "Parar o envio das fotos?", also when closing the tab. Whoever comes back finds what did not finish with "O envio parou porque você saiu da página." and "Tentar novamente".
- Each photo: "Capa" on the first that is ready, "Preparando…" or "Não foi possível preparar esta foto." with, for who can write, "Se tentar de novo não resolver, remova e envie um print dela." †, the caption, and only one button, "Mais ações" † (`aria-expanded`), which shows "Tornar capa" † (not in the cover; "Para o início" while the photo is not ready), "Antes", "Depois", "Legenda", "Remover" ("Ela será apagada de vez. Não é possível restaurar."). "Tentar novamente" is never behind it, nor "Remover" in a photo that failed, because its sentence asks for it. More than one may be open: closing another by itself would move the page under the finger. Two photos in a line from 17rem of room, so also on a phone of 360px, and one with large text. The order is changed by buttons, never only by dragging. The focus stays on the button used, and goes to the photo when that button is off or gone, or to "Fotos" when the photo is gone.
- A lost answer: "Não deu para confirmar se a foto foi removida. Confira as fotos antes de repetir." †, "… a foto está sendo preparada. Se Tentar novamente ainda aparecer, toque nele." † or "… a ordem das fotos mudou. Confira a ordem antes de repetir." †, with "Verifique sua conexão e …" when nothing came back. It stays until "Fechar", or until another try has its answer. The same for "Restaurar", "… o imóvel foi restaurado. Confira em Imóveis antes de repetir." †, also when it left the list, and for "Entendi", "… o aviso foi dispensado. Confira no Início antes de repetir." †
- An order changed elsewhere: "As fotos deste imóvel mudaram em outro lugar. Confira a ordem e tente de novo.", with the new order on the screen.
- Who only reads sees the photos and the captions. Empty: "Nenhuma foto."

### "Autorização para anunciar" (P2b)

After "Localização". Not designed before the build: texts and choices below are of the build, for review †.

- **With only `property:read`:** the situation, the start and the end, from their own route, and nothing else is requested. "De 01/01/2026 a 31/12/2026" or "Desde 01/01/2026, prazo indeterminado". None: "Sem autorização para anunciar". A property for sale and rent has a line for each purpose.
- Badges: "Ainda não começou", "Em vigor", "Vence em breve", "Vencida", "Encerrada", "Substituída".
- **With `customer:document`:** each authorization with everything that was agreed; "Falta o arquivo assinado."; "Histórico" †, with who, when and the names of the fields. On sight only "Abrir arquivo", or "Enviar arquivo" while there is none; "Trocar arquivo", "Corrigir", "Encerrar" and "Histórico" † are in "Mais ações" †. When only "Histórico" † is left, it is on sight. The ones whose place was taken are under "Autorizações anteriores (n)", where only the signed file can still be sent or replaced.
- **"Registrar autorização",** `FormSheet` in three steps, sent once at the end, as "Registrar locação": 1. "Quem autorizou e a quem" †: "Quem autorizou" (already checked when there is only one owner), "A quem foi dada"; 2. "Finalidade e prazo" †: "Finalidade", "Início", "Prazo" ("Tem data para acabar" + "Fim", or "Prazo indeterminado"), "Exclusiva" + "Exclusividade até (opcional)"; 3. "Honorários e arquivo assinado" †: "Honorários combinados" ("Não informar", "Em porcentagem", "Em reais"), "Arquivo assinado (opcional)". The second step can already save: "Os honorários e o arquivo assinado podem ficar para depois." † "Corrigir" stays in one page. Nothing that has legal weight comes chosen. When there is one already, in the second step: "A partir do início, ela toma o lugar da atual da mesma finalidade. A anterior fica guardada."
- **Lost answer** with the sheet already discarded: "Não deu para confirmar se a autorização foi registrada. Confira na lista antes de registrar de novo." †
- An open sheet stays, with what was typed, when another tab takes the place of the authorization or removes the last owner. "Recarregar" that no longer finds the authorization: "Esta autorização não existe mais. O que você digitou não foi salvo." †, with the focus and without the button; the sheet stays, to copy the text.
- Without owners: "Para registrar uma autorização, adicione antes um proprietário ao imóvel." + "Ir para Proprietários".
- **"Corrigir":** who gave it and left the property stays in the list as "{nome} (não é mais proprietário)", or "(cliente removido)" for an owner whose record was removed. "Fim" before a last day already given: "O fim não pode ser antes do último dia, {data}." † Unchecking somebody with the file sent: "O arquivo assinado continua guardado. Se ele tiver dados de quem você tirou, troque o arquivo depois de salvar."
- **"Encerrar":** "Último dia", between the start and the end. Also for one that expired, which ends the notice. After it, "Mudar último dia". The record says "Último dia" until that day passes, then "Encerrada, com último dia em".
- **"Trocar arquivo":** has to check "Apagar o arquivo atual e guardar o novo no lugar". Not checked: "Confirme para trocar o arquivo."

**Início (P2b),** after "Negócios parados", only when there is one: "Autorizações vencendo ou vencidas" (n) †, the first 5: title with the link, code, purpose, "Vence em 28/12/2026" with "Últimos dias" † in the last 7, or "Venceu em 20/12/2026" with "Vencida". "Ver imóveis", or "Ver imóveis (mais 4)" †, opens the list with the filter. The block counts authorizations and the list counts properties, so the numbers may differ. Loading and failing show nothing, as in the other notices.

### "Catálogo" †

After "Autorização para anunciar", in an individual account with `catalogue_enabled` that takes part in the catalogue. Switched off today. Closed: "No catálogo · todos os corretores", "Fora: {motivo}" or "Não está no catálogo". Nothing, and no request, for a property only for rent or with the switch off. Behavior: `catalogue-offer.md`, section 3.

### "Locação" (P4a)

After "Autorização para anunciar", only when the property is for rent. **Limit:** a property that is only for sale now does not show the contracts it had; they come back with the purpose. Written before the code, for review: every text here is †. The contract of the API is Forja's and wins; what it has to answer is in "Gaps", 6 to 14.

**Words:** "locação" is the contract, "aluguel" the amount. "Locador", "inquilino", "fiador". Never "repasse" for "Aluguel menos a taxa", nor "cobrança" for the penalty.

**Who:** the whole contract needs `customer:document`, and every change needs `customer:document` **and** `property:write` ("both", below) [Cadeado]. An assistant has only the second, so reads what `property:read` gives and has no button.

**Reading**

- **None:** "Nenhuma locação registrada.", or "Nenhuma locação em vigor." when only ended ones are there or to who has only `property:read`, + "Registrar locação" (`outline`, with both). For rent only, the header has the same button, also with both, in place of "Criar negócio". While none can be registered there (no owner, one in force, or without both), the header has "Ir para Locação" † (`outline`), which puts the focus on the title of the section. With both and no owner, it has the sentence and the button that the section has for sale and rent, and the section says only "Nenhuma locação registrada.": "Para registrar uma locação, adicione antes um proprietário ao imóvel." and "Ir para Proprietários"
- **With only `property:read`:** "Alugado até 30/11/2028", "Alugado, sem prazo" or, before the start, "Alugado a partir de 01/02/2027, até 31/01/2030". Nothing else is shown or requested.
- **Whole contract,** with `customer:document`, in `Values`: "Tipo de locação"; "Locador", "Inquilinos", "Fiadores" (names with the link to the record); "Início"; "Fim" or "Sem prazo"; "Aluguel"; "Condomínio", "IPTU"; "Dia do vencimento"; "Garantia" and "Garantia até"; "Índice", "Próximo reajuste"; "Comissão da locação". With "Você administra": "Taxa de administração" ("10% do aluguel", "10% do aluguel, condomínio e IPTU" or "R$ 250,00 por mês"), "Aluguel menos a taxa", "Quem recebe o aluguel" ("Passa pela minha conta" or "O inquilino paga direto ao proprietário") and, only in the first case, "Dia do repasse". What was not filled is left out, except the next adjustment: "Próximo reajuste não informado."
- **On sight:** who rents, "Dados apagados", "Aluguel" with an adjustment already set and its date, "Dia do vencimento", "Fim", "Quem recebe o aluguel" and, when it is so, "Início" of one that did not start, "Garantia até" and "Próximo reajuste" whose day came, "Encerrada em" and "Multa proporcional calculada". The rest is in "Dados do contrato" †, after the months, closed: its line says how many people and the guarantee, never a name: "1 locador · 2 fiadores · Garantia: Fiador · Datas, valores e taxa" †.
- **"Arquivos"** †, the line after it, says "2 arquivos, com o contrato assinado", "Falta o contrato assinado", "Carregando…" or "Não foi possível carregar" †, and never what is there or missing when the reading failed. It opens by itself while the contract is missing in a rental that did not end, and never closes by itself. Closed, a file on its way goes on, and the line says first "Enviando 1 arquivo", "1 arquivo não foi enviado", also of one refused before it left the device, or "Confira se o arquivo foi enviado". It says so until another one is sent, also after the person opened it and looked at the list. **Known limit:** opening is not a proof that the message was read, because it may be below what fits on the screen or inside another closed line, and a warning that goes too early hides a file that did not arrive. The files of an ended one are asked for only when it opens: "Abra para ver" †.
- Under "Aluguel menos a taxa": "É só uma conta. O valor do proprietário também depende de quem paga condomínio e IPTU." Under the amounts: "Nada daqui entra no Financeiro."
- Badges: "Ainda não começou", "Em vigor", "Prazo terminou", "Encerrada".
- Buttons: at sight, only the next step (default), "Renovar" from 60 days before the end and "Reajustar" otherwise, and "Mais ações" (`outline`, `aria-expanded`), so that the months are not far below the contract. Behind it, in this order: "Reajustar" when it is not the next step, "Encerrar", "Corrigir", "Histórico" †, "Excluir registro". The ones that change something need both, as each "Desfazer" below. When only "Histórico" † is there, it shows without "Mais ações". What is open below stays open when "Mais ações" is closed, and closing a sheet gives the focus back to its button there.
- Once the end passed, to who can answer it, "Renovar", "Segue sem prazo" and "Encerrar" are only in the alert at the top, not here.
- "Locações anteriores (n)", closed, with an arrow, as the previous authorizations. "Histórico" †: adjustments with "R$ 2.500,00 → R$ 2.620,50", "4,82%", date and author; corrections with who, when and the names of the fields only.

**"Registrar locação",** `FormSheet`, in five steps, as in section 2: "Contrato" (1 below), "Pessoas" (2), "Valores" (3 and 4), "Administração" (5) and "Comissão, garantia e reajuste (opcional)" † (6 to 8). In the fourth, nothing mandatory is left: "Registrar locação" is beside "Continuar", with "Ainda dá para pôr a comissão da locação, a garantia e o reajuste: toque em Continuar, ou ponha depois, em Corrigir." †, the commission first because it is the money of the broker. Temporada: "Ainda dá para pôr a comissão da locação e a garantia: …" † and "Comissão e garantia (opcional)" †.

The groups 4, 7 and 8 start closed (`aria-expanded`), with what they have in one line, as "Condomínio: R$ 480,00 por mês · IPTU: R$ 100,00 por mês" † or "Não informado" †, and open by themselves when they have an error.

1. **"Contrato":** "Tipo de locação" (radios "Residencial", "Comercial", "Temporada", nothing chosen); "Início"; "Prazo" ("Tem data para acabar" + "Fim", or "Sem prazo", nothing chosen). Temporada: "Temporada tem no máximo 90 dias." Under the start: "Mesmo que comece depois, o imóvel fica Alugado desde já."
2. **"Pessoas":** "Locador", one or more of the owners, already checked when there is only one; "Inquilinos", with `ContactSearch` or a new customer, `PossibleMatches` included, up to 10: "O inquilino entra em Clientes. Isso não cria um negócio." A new one is registered at once, with "Cadastrar e incluir", and stays in Clientes also when the contract is given up. Not finished: "Termine de cadastrar esta pessoa ou volte para a busca."
3. **"Valores":** "Aluguel por mês", filled with the one advertised; "Dia do vencimento", 1 to 31: "Nos meses mais curtos, vale o último dia."
4. **"Condomínio e IPTU (opcional)":** filled from the property, a yearly IPTU divided by 12. In the step of the amounts, because the fee may be calculated over them: "Ficam guardados nesta locação. Mudar aqui não muda o imóvel."
5. **"Administração":** "Você administra este aluguel?", radios, nothing chosen and required, only on the screen (the API takes a rental without it as not managed): "Escolha se você administra este aluguel." † With the monthly control on, and not for Temporada: "Com Sim, dá para controlar os pagamentos mês a mês. Você pode mudar a resposta depois, em Corrigir." † In a registration without it, or for Temporada, the first sentence is "Com Sim, dá para guardar também quem recebe o aluguel e a sua taxa." † It stays required then too: a rental saved without an answer would count as not managed, and nobody would know why it has no months when the control is turned on. "Sim" shows, first, "Quem recebe o aluguel?", radios "Passa pela minha conta" and "O inquilino paga direto ao proprietário", nothing chosen [Luan, question 11]; then "Taxa de administração" ("Não informar" / "Em porcentagem" / "Em reais"), in both cases, and, for a percentage, "Calculada sobre" ("Só o aluguel" / "Aluguel, condomínio e IPTU"); and "Dia do repasse", only when it goes through the account: in the other case it is not shown nor sent. "O sistema só guarda o combinado. Ele não recebe nem repassa dinheiro."
6. **"Comissão da locação (opcional)",** with the help "Não vai sozinha para o Financeiro. Quando receber, lance lá só se ela não veio pelo extrato nem está em Comissões." †, the same rule that "Começar controle" says. No suggested number.
7. **"Garantia (opcional)":** one select: "Não informar", "Sem garantia" and the five of "Garantias aceitas". "A lei só aceita uma garantia por contrato." With one: "Garantia até (opcional)". "Fiador" shows "Fiadores", as the tenants.
8. **"Reajuste (opcional)":** "Índice" (text, "Exemplo: IPCA") and "Próximo reajuste". "O sistema avisa a data. Ele não busca o índice nem muda o aluguel sozinho."

- Required and empty: "Escolha o tipo de locação.", "Informe o início.", "Escolha se tem prazo.", "Informe o fim.", "Escolha o locador.", "Inclua pelo menos um inquilino.", "Informe o aluguel.", "Informe o dia do vencimento.", and, when managing, "Escolha quem recebe o aluguel."
- "Registrar locação" / "Salvando…". Toast "Locação registrada." Focus on the `h2`. With "Sim" in "Você administra este aluguel?", not for Temporada, and with the monthly control on for the account, "Controlar o mês a mês" opens by itself when this sheet has closed, from the section and from the header (`rentals-monthly.md`, 1).
- Without an owner: "Para registrar uma locação, adicione antes um proprietário ao imóvel." + "Ir para Proprietários", in "Locação" for sale and rent, and in the header, and only there, for rent only. Another contract in force (409): the message of the API, and what was typed stays.
- Lost answer: "Não deu para confirmar se a locação foi registrada. Confira no imóvel antes de registrar de novo."

**"Arquivos da locação":** only with `customer:document`, after the contract was saved, so that a refused file never loses the form. Inside each contract, open by the button "Arquivos", in "Mais ações": it starts open in the one in force and closed in the ended ones, which also take files. The list and the sending of "Arquivos", with the kinds "Contrato" and "Vistoria", up to 50 files; the API says who may send and remove. Without a contract file: "Falta o contrato assinado." With a file: "Para trocar um arquivo, envie o novo e depois remova o antigo." † When the sending is refused and leaves the screen (removed property, somebody anonymized), the message of the API stays, with the focus unless the person went on to something else. Closing "Arquivos" does not stop a file on its way. When it fails with them closed, or after the rental ended, a toast says it, until the person closes it: "Um arquivo da locação não foi enviado." † or, when it may have arrived, "Confira se o arquivo da locação foi enviado." †, and the reason.

**"Reajustar",** `FormSheet`:

- "Como foi combinado": "Porcentagem" or "Novo valor", nothing chosen; then "Reajuste (%)", up to four decimal places, may be negative (so not the numeric keyboard, which may have no minus), or "Novo aluguel por mês". "Vale a partir de". "Próximo reajuste (opcional)", proposed one year after it until the person writes another. The limits and texts of the API: "Com 0%, o aluguel não muda.", "A redução precisa ser menor que 100%.", "O reajuste vai até 100%.", "Use até 4 casas decimais, como 4,82."
- Before and after, live and polite: "De R$ 2.500,00 para R$ 2.620,50 por mês.", from the last rent agreed, which may only start later. Before there is a number: "Aluguel antes do reajuste: R$ 2.500,00 por mês." Below: "O preço anunciado do imóvel não muda."
- Asks for a tick, next to the notice, and only then saves: lower rent, "O aluguel vai diminuir." + "Confirmo a redução"; a percentage before one year, "Ainda não faz um ano do início ou do último reajuste. Confira se a lei permite." **[confirmar]** + "Confirmo o reajuste antes de um ano". Both may show together. Changing the number clears the ticks.
- "Salvar reajuste". Toast "Aluguel reajustado para R$ 2.620,50." The rent changed elsewhere (409): the shared pattern, with the new "De" on the screen, and the ticks cleared.
- **"Desfazer reajuste",** only on the last one, in "Histórico" †: `ConfirmDialog` "Desfazer este reajuste?", "O aluguel volta para R$ 2.500,00. O histórico guarda os dois.", "Desfazer". Toast "Reajuste desfeito. O aluguel voltou para R$ 2.500,00.", with the focus on the row.

**"Corrigir":** the same groups, without steps: all of them closed, each with what it has in one line, as "Residencial · início em 01/01/2026 · sem prazo" †, so that the person opens only the one to correct and saves. "Comissão (opcional)" † and, in an ended contract, "Encerramento" are groups too. First line: "Use para consertar um erro. Para mudar o valor combinado, use Reajustar." "Salvar correção", toast "Locação corrigida." Who is already the landlord stays in the list after leaving the property. After an adjustment the rent is only text, with both amounts when it starts later: "Aluguel: R$ 2.500,00 por mês e R$ 2.620,50 por mês a partir de 01/01/2027. Ele já foi reajustado. Para consertar o valor, desfaça o último reajuste em Mais ações, Histórico.", or "Ele já foi reajustado e não muda por aqui." when it cannot be undone, as in an ended one. Changing to "O inquilino paga direto ao proprietário" with a day filled: "Ao salvar, o dia do repasse sai." In an ended contract, a new end date asks for a tick: "Os 5 anos de guarda dos dados passam a contar da nova data." **[confirmar]** + "Confirmo a nova data".

**The end date passed.** `Alert` at the top of the record, with both: "**O prazo da locação terminou em 30/11/2026.** Ela continua em vigor até você dizer o que aconteceu." Three buttons: "Renovar" (sheet with "Novo fim"; toast "Locação renovada até 30/11/2028."), "Segue sem prazo" (`ConfirmDialog` "A locação segue sem prazo?", "Ela fica em vigor até você encerrar.") and "Encerrar". "Locação" does not repeat them; before the end, "Renovar" is there from 60 days before it. The alert stays until one of them is saved, then the focus goes to "Locação", or to the notice of the ending. "Novo fim" at the current end or before: "O novo fim precisa ser depois de 30/11/2026." Without both, no alert and no button: "Locação" says only "Alugado. O prazo terminou em 30/11/2026."

**"Encerrar",** `FormSheet`:

- "Data do encerramento", today or before, empty. "Motivo (opcional)": "Não escreva dados de saúde nem de dinheiro das pessoas. O texto é apagado junto com os dados delas."
- With a day between the start and today, before the end of a contract with a term, a block "Multa proporcional": "Multa combinada (opcional)", then "Multa pelo tempo que falta: R$ 4.500,00", "R$ 7.500,00 × 18 meses que faltam ÷ 30 meses de contrato." and "É só uma conta, não uma cobrança. Nada é enviado nem lançado." **[confirmar]** After a renewal: "Conta feita sobre o prazo da renovação." When the calculation does not answer: "Não foi possível mostrar a conta agora. Ela é feita de novo ao encerrar." Without a term, the block is not there.
- "O imóvel vai para Fora do mercado. Você pode desfazer enquanto não registrar outra locação." Then "Encerrar locação" / "Encerrando…".
- After it, in "Locação", with the focus: "**Locação encerrada em 30/11/2026.** O imóvel está Fora do mercado." + "Marcar como Disponível", which saves at once, and "Desfazer encerramento". It comes from what the API answers, not from the page: it is the same after a reload, and stays while the ending can be undone. A property that was sold has neither the second sentence nor the first button.
- **"Desfazer encerramento",** in that notice, while no other contract was recorded: `ConfirmDialog` "Desfazer o encerramento?", "A locação volta a valer, e o imóvel volta para Alugado.", "Desfazer".

**"Excluir registro"** †, last button in "Mais ações" of each contract, only with `property:manage` and `customer:document`, for one registered by mistake: `ConfirmDialog` "Excluir o registro desta locação?", "Use só se ela foi registrada por engano. Se a locação acabou, use Encerrar. O contrato, o histórico e os arquivos dela são apagados de vez. O imóvel vai para Fora do mercado, a não ser que já esteja Vendido. Não dá para desfazer." (an ended one has no sentence of the property), "Excluir registro". Between the text and the buttons, the files, read again each time it opens, because one may have been sent in another tab: "Conferindo os arquivos…", then "Arquivos que serão apagados (2):" with kind and name, "Nenhum arquivo enviado.", or "Não foi possível conferir os arquivos. Se houver algum, ele também é apagado." Only this sentence is announced (`role="status"`), never the list. Toast "Registro da locação excluído." Focus on the `h2`.

**A person who leaves in "Corrigir"** †: "Sai desta locação: {nomes}. O contrato assinado e a vistoria não mudam sozinhos: troque os arquivos."

**While a contract is in force:** "Mudar situação" has only Alugado and, when it is also for sale, Vendido: "Há uma locação em vigor. Para voltar ao mercado, encerre a locação." The purpose cannot leave rent, and removing is refused: the message of the API. No "Ver locação": the API does not say, apart from the text, that the reason is the contract.

**Início (P4a),** after the authorizations, only when there is one: "Locações para acompanhar" (n), the first 5, those past the date first, then the nearest one; "Carregar mais". Title with the link, and one line that starts with the code. Never a name or an amount:

| Notice | Text |
|---|---|
| Adjustment, 30 days | "Reajuste em 15/01/2027" / "Reajuste era em 15/12/2026" |
| Guarantee, 30 days | "Garantia termina em 15/01/2027" / "Garantia terminou em 15/12/2026" |
| End, 60 days | "Prazo termina em 15/02/2027" / "Prazo terminou em 15/12/2026. Diga o que aconteceu." |
| Renewal of comercial, 1 year | "O inquilino pode pedir a renovação na Justiça até 15/06/2027, se o contrato cumprir as condições da lei." **[confirmar]** + "Entendi" (name with the code), which removes the row and moves the focus to the next one, to the heading or, when the block leaves too, to the title of the page. Known limit: when its answer is lost and the reading after that takes the row away, the focus that was in it is lost |

Without `customer:document`, only the ones of the end. "Diga o que aconteceu." and "Entendi" need it and `property:write`, also in an agency, where only who sees all of the property gets the notice. Loading and failing show nothing, as in the other notices.

### "Arquivos" (P2b)

After "Matrícula", only with `customer:document`; sending and removing also need `property:write`. Not designed before the build: the choices below are of the build, for review †.

- The list and the sending are the ones of a customer's files: kind, name, size, day, "Abrir" in a new tab, "Remover" ("Ele será apagado de vez."), one file at a time, PDF, JPG, PNG or WebP, up to 20 MB and 50 files. Kinds: "Matrícula", "IPTU", "Planta", "Outro".
- "A planta que você quer mostrar com as fotos vai em Fotos, como imagem." †
- "Cada abertura fica registrada na auditoria." Empty: "Nenhum arquivo."
- Not read nor shown after the owner was anonymized: the API keeps no file of it.

### Possible duplicate

On saving "Localização" with the same CEP, number and complement (and, under a CEP that ends in 000, the single one of a town, the same street, unless only one of them has it: elsewhere, changing only the street asks nothing), or "Matrícula" with the same number (P1b), as another property of the account (†): nothing is saved at the first press. `Alert` between the fields and the buttons, focus on it: "**Este imóvel já está cadastrado?**", each as a link in a new tab: "IM-0031, Apartamento de 3 quartos, Setor Bueno. Mesmo endereço." or "Mesma matrícula." The button becomes "Salvar mesmo assim". Changing one of those fields starts again. The same way as `PossibleMatches`.

### "Proprietários"

- `<ul>`: name (link to the record), WhatsApp, "Escrever no WhatsApp" (new tab), "Ligar" and "Tirar deste imóvel" (accessible names with the person's name). A removed customer has neither of the first two †. Empty: "Nenhum proprietário informado." + "Adicionar proprietário".
- **"Adicionar proprietário":** `FormSheet`, `ContactSearch` or a new customer with name and WhatsApp, `PossibleMatches` included. "O proprietário entra em Clientes. Isso não cria um negócio." A new one has the fields of any quick registration, with the source "Captação" already chosen. Already there: "Já é proprietário", cannot be picked. Toast "Proprietário adicionado."
- 10: "Este imóvel já tem o máximo de proprietários.", without the button.
- "Tirar": `ConfirmDialog` "Tirar {nome} deste imóvel?", "O cadastro do cliente continua. As autorizações que ele já deu não mudam." †, "Tirar". Focus on the next row or the heading.
- No CPF and no document here: they are in the customer's record, with its rules.

### "Negócios"

Rows: main customer (link to the deal), stage, people in charge, value. Open ones first. "Ver todos ({N})" after 5: only then the others are read, 20 at a time, with "Carregar mais" and the focus on the first new one. The API counts the open and the closed ones. Empty: "Nenhum negócio com este imóvel." + "Criar negócio".

### "Quem procura um imóvel como este" †

`../property-match.md`. After "Negócios", also for who reads only the overview; only with `property_match_enabled` in `/api/me` and `customer:read`. Every text here is new and waits for Luan.

- Each line: the name (link to the customer) and the reasons, one for each thing that the customer asked for: "Quer comprar", "Cidade: São Paulo", "Bairro: Moema", "Quer apartamento", "Quer 2 quartos ou mais", "Pode pagar até R$ 500.000,00". The most recent search first, 10 at a time, "Carregar mais".
- None: "Nenhum cliente seu procura um imóvel como este." The same for everybody, and it never says that there are others.
- Not available: "Este imóvel não está disponível. Quando estiver, aqui aparece quem procura um como ele."
- "Preencha O que procura no cadastro do cliente para ele aparecer aqui. O Imobflix não avisa o cliente."

### "Visitas" †

`../visits.md`, criteria 23 to 32. After "Negócios", also for who reads only the overview; only with `property_visits_enabled` in `/api/me` and `customer:read`. Every text here is new and waits for Luan.

- Beside the title of the section: "3 aconteceram, 1 marcada" †, "1 marcada", "3 aconteceram" ("1 aconteceu"), or what the others say with nothing in them.
- "Marcar visita", with the property already chosen (`phase-2-agenda.md`).
- **"Marcadas":** the item of the Agenda, with "Editar" and "Concluir". 20 at a time, "Carregar mais". None: "Nenhuma visita marcada." †
- **"Que aconteceram":** "3 visitas, de 2 clientes." † ("1 visita, de 1 cliente."), and each line: the customer (link, when the reader may open the record), "26/12/2026 às 10:00", and the deal. The last first, "Carregar mais". None: "Nenhuma visita aconteceu ainda." †
- Always, at the end: "Conta só as visitas dos clientes que você pode ver, marcadas em Marcar visita e concluídas com Aconteceu. Visitas concluídas antes de esta lista existir podem não entrar." †

### In an agency (P3, reading)

Nothing here changes an individual account, which never asks for the overview.

- **Two readings.** The page asks for the overview first, and for the whole record only when it says `sees_everything`. The header comes from the first one that arrives. The whole record fails alone: "Não foi possível carregar o resto da ficha." † + "Tentar novamente", with what the overview has below.
- **"Captação"**, first of "Pessoas e negócios". "Autorização dada a": "Imobiliária", "{nome}, como captador" or "Você, como captador". "Captador": the name, with "(você)", or "Ninguém". "Quem vê", only for the captor of their own: "Você, o titular e os administradores"; to the titular, "Você e os administradores" †. For who manages the account and is not the captor, in a property of the captor: "{captador} recebe um aviso quando outra pessoa muda este imóvel." † The notices are in `phase-4-owner-notices.md`, section 8.
- **"Negócios de outras pessoas"** †, after "Negócios", only for the captor who does not see every deal of the account (`is_captor` and `following_captor_id`): "Você acompanha a etapa dos negócios que outras pessoas têm com este imóvel." † Each line: "Rui I." ("Cliente" † without a buyer to name), the stage as a badge ("Recebida", "Em contato", "Visita", "Proposta", "Documentação", neutral; "Fechado", success; "Não avançou", muted) and "desde 23/12/2026", "em 20/12/2026" for the two that ended, or no date when the API has none. Never a link nor who looks after the deal. Newest change first, "Carregar mais". Empty: "Nenhum negócio de outra pessoa com este imóvel." † Failure: only here. When the API refuses it, the overview is read again, and the section leaves if somebody else is the captor.
- **Início:** "Seus imóveis em negociação" †, after the work of the day, because it asks for nothing, and only when there is one: the last 5 that moved, with the title linked to the record, the code and the same line. No count, because there may be more, and nothing while it loads or fails. Not asked for by who manages the account, who sees every deal.
- **"Trocar captador"** ("Escolher captador" when there is none), under "Captação", for titular and admin in a property of the agency (`can_change_captor`): `FormSheet` with the titular, the admins and the brokers, nobody chosen: "Escolha o novo captador." † Below: "O novo captador passa a ver o proprietário e o endereço. {captador} deixa de ver, se não for titular ou administrador." †, without the second sentence when there is no captor or it is the reader. Toast "Captador alterado."; the same person again: "Esta pessoa já é o captador deste imóvel." † Somebody who cannot any more (422) is refused in the field. In a broker's own property there is no button: "Para trocar o captador, o imóvel precisa passar antes para a imobiliária." † In the history: "Captador alterado". With an open request to change whose it is: "O pedido aberto para mudar de quem é o imóvel é cancelado." †
- **"Pedir mudança"** (whose the property is), below it, for the captor and for titular and admin, who answer each other: nothing changes until the other side accepts. Nothing is typed, so it is a question and not a sheet: "Pedir para passar o imóvel para a imobiliária?" / "… para {captor}?", with what each one gains and loses, said by who reads, and "Confira se a autorização assinada diz o mesmo. Esta mudança não muda o documento." **[confirmar]**
  - **To the captor,** before asking and before accepting, always: "Só dá para passar o imóvel a {captor} se {captor} trouxe os proprietários, quem assinou a autorização e as pessoas das locações, também das que já terminaram." † It is there with or without somebody in the way, so its presence tells nothing. To the titular who is the captor: "O imóvel passa a ser seu, dentro desta imobiliária. A equipe deixa de ver." †, and nothing about leaving, because the titular has no departure. The refusal (409) shows the message of the API, which never says why.
  - **Open request:** a note with where it goes to, who asked and when, and "Aceitar" and "Recusar" (`can_answer`) or "Cancelar pedido" (`can_cancel`); otherwise, whose answer it waits for. Somebody else ends it with a question open: the question closes, "Este pedido não vale mais." in focus. Somebody else asks with the question of asking open: it closes too, "Já existe um pedido aberto para este imóvel.". The titular who is the captor waits for "um administrador". The property changed (409 `conflict`): "O imóvel mudou. Confira e tente de novo." † The answer was lost: everything is read again, "Não deu para confirmar se o pedido foi aceito. Confira em Captação antes de repetir." † (or "enviado", "recusado", "cancelado"). Who left the page reads that, without "A resposta … chegou depois que você saiu da página.", which is for a refusal; both also say "É de um imóvel que você abriu antes. Veja qual em “Abrir ficha”." †, with the buttons "Fechar" and "Abrir ficha". When the whole property is not given any more after reading again, a notice that stays says "Não deu para confirmar se o pedido foi aceito. Seu acesso a este imóvel mudou." †. What went wrong is said only after the question has closed, so that the focus stays on it.
  - Without a captor, a property of the agency has nobody to go to: no button. Nor has one that waits for a departure (`can_edit` false). A colleague who reads only the overview asks for nothing.
  - **Início:** the requests that wait for the reader are in "Pedidos para responder", with those of customers: "IM-0042: passar o imóvel para a imobiliária", with a link to the record. Five at most, then "Há mais 3 pedidos sobre imóveis." † In the history: "Mudou de quem é o imóvel" †.
- **Who sees everything** (titular, admin, captor) has every section. Under "Localização": "O endereço exato só aparece para o captador, o titular e os administradores." †
- **The others** have "Captação", "Preços", "Características", "Localização" and "Descrição". "Localização" has bairro, cidade, UF and condomínio, and then: "O proprietário e o endereço exato ficam com o captador. Para saber ou marcar uma visita, fale com {nome}." Without a captor: "O proprietário e o endereço exato não aparecem aqui. Para saber ou marcar uma visita, fale com o titular ou um administrador." † The photos, the rental and the authorization come in later parts.
- **The deals, for who reads only that:** "Criar negócio" in the header, unless it is only for rent, and "Negócios" after "Captação", with the deals the reader sees. Empty, for who has no `property:manage`: "Nenhum negócio seu com este imóvel." †
- **A new customer registered from the property** (owner, tenant, guarantor): when it fails, the next try looks for a repeated customer again, and after a lost answer it says the sentence of "Novo cliente" (`phase-2-contacts.md`). In the agency's, "Quem trouxe este cliente?", as in "Novo cliente". In a broker's own, the captor is not asked: "Este cliente entra como trazido por você." †; titular and admin read "Neste imóvel só entram clientes trazidos por {captador}. Para incluir alguém novo, peça a essa pessoa." †: in "Proprietários", instead of "Adicionar proprietário" and "Tirar deste imóvel", because only the captor changes the owners there, and it is not in "Falta preencher"; for the tenants and guarantors, with "cadastrar" instead of "incluir", under the search, which stays, without "Cadastrar novo cliente"
- **What may be changed is said of each property:** without its `can_edit` there is no "Editar", "Mudar situação", "Remover", "Falta preencher", photo to send, owner to add, nor any button of "Matrícula", "Arquivos", "Autorização para anunciar" and "Locação". "Cadastrar imóvel" follows the account. "Criar negócio" and "Ligar a um imóvel" are for whoever sees the property and changes deals: the agencies are only turned on after the API takes both.
- **People whose record the reader does not open** (owner, who authorized, party of a rental) come with name and WhatsApp, without a link and, among the owners, without "Tirar". Once under the owners, for who can edit: "Só o titular ou um administrador pode tirar quem não é seu cliente." † The same in "Corrigir locação", for the tenants and guarantors. The `reference` that comes in place of the id is only sent back; it is never in an address.
- **"Pode ser repetido"**, only when `may_be_repeated_of` comes (titular and admins): a note above the sections, "**Pode ser repetido.** O endereço inteiro ou a matrícula é igual em:" † and up to five links, "IM-0017: {título}, {bairro}". The answer to saving never speaks of it, so what was read stays until the next reading.
- **The captor was changed with the page open:** what only the captor reads leaves the screen and the memory, the sheets close, focus on the `h1`, and the overview stays. Who was the captor reads "Você não é mais o captador deste imóvel." †, with "O que você digitou não foi salvo." after it if something was typed; anybody else, only the second one. When the whole record is refused first, nothing is said until the overview answers: the property may have been removed, and then only the second sentence is true. A change refused with 403 or 404 (the data, the situation, removing, owners, registry number, files) reads the overview again, and ends the same way. The lists of properties of a customer that had this one leave the memory too. When the overview is refused too, the page is the one of a property that is gone.
- **Empty list:** "Nenhum imóvel ainda", "Os imóveis da imobiliária aparecem aqui."
- **In the list,** each line says "Captador: {nome}" ("Ninguém", or with "(você)"), "De {nome}, como captador", or, with `EyeOff`, "Seu. Só você, o titular e os administradores veem." † (to the titular, "Seu. Só você e os administradores veem."). `StatusBadge` "Pode ser repetido" (`Copy`, warning) where the API says so.
- **"Filtros" gains** "De quem" (`de_quem`: "Todos", "Da imobiliária", "Dos corretores", "Meus"), "Captador" (`captador`, the names of `GET /properties/captors`; for `property:manage` also "Sem captador" †, `ninguem`, the ones whose captor left) and "Pode ser repetido" (`repetido`: "Todos", "Só os que podem ser repetidos"). "Dos corretores" and "Pode ser repetido" are only for `property:manage`; an assistant has only "Captador". What the reader may not use is ignored in the address, as in an individual account.
- **In the deal,** the title and the situation of the linked property come from the overview. `lacks_owner_in_deal` null, by who reads: "Confira com quem capta o imóvel se o proprietário precisa entrar neste negócio." † under the linked property and before closing, and the owners are not asked for. Before linking it stands in place of the checkboxes of the owners, when the property found says that the reader does not see all of it. When it is true and every owner is a customer of somebody else, the captor has nobody to include: "O proprietário do imóvel não está neste negócio. Peça ao titular ou a um administrador para incluir." † in "Participantes" and before closing, without "Incluir proprietário". In any account, when every owner was removed from Clientes, the second sentence is "O cadastro do proprietário foi removido de Clientes." †, and nobody is asked for it.

### Removing

Last, with `can_manage` (titular, admin or who registered it): "Remover imóvel" (`text-destructive`). `ConfirmDialog`: "Remover {código}?", "Ele sai da lista e da busca. Você pode restaurar depois em Imóveis removidos." With deals: "Os {N} negócios ligados continuam, com o texto que já têm." Then the list, toast "Imóvel removido."

**States of the record:** skeleton of header and four blocks. 404: "Não encontramos este imóvel", "Ele pode ter sido removido.", "Ver imóveis". In an agency the text is, for everyone, every cause and any day, also after the term erased it: "Ele pode ter sido removido, ter saído da imobiliária com o corretor que captou ou não estar mais disponível para você." † 403: the shared "Acesso não permitido", "Você não tem permissão para ver este imóvel.", "Ver imóveis". In both the open sheets close with the record and, if something was typed, "O que você digitou não foi salvo." is said once. What was read leaves the memory of the page: of this property with 404, of every property with 403. Error: "Não foi possível carregar este imóvel." Owners, deals and history fail alone. 409: the shared pattern, only in that section. Without `property:write` no "Editar" is rendered.

## 4. "Imóveis removidos" (`/imoveis/removidos`)

"← Imóveis"; "Eles saíram da lista, mas continuam guardados." Rows: title (plain), code, neighborhood, "Removido em {data} por {nome}", "Restaurar" (`outline`, name with the code). No dialog: nothing is lost. The row leaves, focus on the next, toast "Imóvel restaurado." with "Abrir". The titular and admins see all; the others, the ones they registered. Empty: "Nenhum imóvel removido", "Se você remover um imóvel, ele aparece aqui."

Without a name, the row says "por pessoa que saiu da conta": today it is only missing when who removed the property left the account. If the request for erasure ever empties `removed_by`, this text stops being true and becomes "Autor não disponível", as in the history.

## 5. In the deal

### "Imóvel e valores"

- **Not linked:** first in the section, "Ligar a um imóvel" (`outline`). The typed fields stay as today.
- **Linked:** "Imóvel cadastrado": title of today as link, code, `StatusBadge`; "Trocar" and "Desligar". Below, the fields of the deal, with: "Estes dados são do negócio. Mudar o imóvel depois não muda aqui."
- Property removed: no link, "O imóvel ligado foi removido.", "Trocar" and "Desligar".
- **In an agency** (`is_link_unavailable`), removed or not visible to the reader any more, with one text for both: "O imóvel ligado não está mais disponível para você. Os dados do negócio continuam." The title stays as text, "Trocar" and "Desligar" stay, and no development is offered. Below, always and without a name: "Enquanto o link existir, quem capta o imóvel pode acompanhar a etapa deste negócio."
- **Who follows the stage, in an agency** (`captor_follows`): under "Imóvel cadastrado", with `Eye`, "{captador} pode acompanhar a etapa deste negócio." Never "acompanha": the name still comes when the captor reads nothing any more, more than 30 days after the end. Not there when the captor sees the deal.
- Closed deal: the link stays, both buttons leave.

### Sheet "Ligar a um imóvel"

1. **`PropertySearch`** (new, copies `ContactSearch`): "Buscar imóvel por título, bairro ou código" †, from 2 characters, 5 results as buttons: title, code, neighborhood, price, situation. All situations, those on the market first. Only for rent: listed, cannot be picked, "Só para locação. Registre a locação na ficha do imóvel." † Last item: "Cadastrar imóvel", in a new tab. "3 imóveis encontrados." / "Nenhum imóvel encontrado." An anonymized property is neither listed nor counted. A CPF, a CNPJ or a code without "IM" is refused with the text of the list.
2. **Chosen:** the property and "Escolher outro"; then **"O que muda no negócio"**, only what changes, old and new: "Título: “Ap Bueno 3q” → “Apartamento de 3 quartos, Setor Bueno”", "Uso", "Tipo". The value: empty in the deal, "Valor: R$ 650.000,00"; filled and different, "O valor do negócio continua R$ 630.000,00. O imóvel está por R$ 650.000,00." On a change, when an owner of the property before is in the deal as a seller: "{nome} continua como vendedor neste negócio. Se não for mais, tire em Participantes." Not of who also owns the chosen one. In an agency, when the captor (`following_captor_id`) is not an assignee of the deal: "**{captador} vai acompanhar este negócio:** vê a etapa, a data, o primeiro nome do comprador e a inicial do sobrenome. Não vê contato, valor nem anotações." The same sentence is in "Novo negócio", under the property, unless who creates it is the captor.
3. **Owners**, when there are: checkboxes, unticked, "Incluir como vendedor no negócio": each name. Already in the deal: "{nome} já participa", without a checkbox.
4. "Ligar imóvel" / "Ligando…". Toast "Imóvel ligado ao negócio." The property and the owners are saved together: both or none.

Refusals: 422 of a rent-only property, the sentence of item 1; 404, "Este imóvel não existe mais.", back to the search; 409, shared; deal closed meanwhile, the text of today.

**"Desligar":** `ConfirmDialog` "Desligar este imóvel?", "O título e os valores continuam no negócio.", "Desligar". Toast "Imóvel desligado."

### "Criar negócio" on the property

The `FormSheet` "Novo negócio" of the board, with the property fixed at the top (title and code, no field) and "Valor" filled with the sale price, which can be changed. "O cliente quer" starts with nothing chosen, with the way of a rental (`phase-2-board.md`) unless the property is only for sale. The owners are not offered here: they are offered when opening the deal, where the button "Incluir proprietário" stays in "Participantes" while no seller is there. Success: the new deal. An owner chosen as the buyer: field warning, does not block: "{nome} é proprietário deste imóvel."

### Elsewhere

- **Closing** (`phase-2-closing.md`): "Título do imóvel" is already filled. When the linked property has owners and none is in the deal, a neutral `Alert` above "Fechar negócio", which does not block: "**O proprietário do imóvel não está neste negócio.** Se a venda é dele, inclua antes de fechar: depois, os participantes ficam bloqueados." + "Incluir proprietário". With a single owner, who enters with one click, the first sentence says who: "**{nome}, proprietário do imóvel, não está neste negócio.**" If the owners cannot be read: "Não foi possível carregar os proprietários." + "Tentar novamente". Property without an owner: "O imóvel não tem proprietário informado.", never when the owner was removed from Clientes. With a linked property, the toast gains the link "Ver imóvel", which has the alert of section 3. When a customer leaves with a held deal, the notice of the new page has one link: "Ver comissões", or "Ver imóvel" for who has no commission to read. With `hold.property_leaves` there is no "Ver imóvel": it may be the one that leaves, and the API does not say which.
- **Board and list:** the card shows the text of the deal, as today, and the filter "Imóvel" goes on searching that text.

## 6. "Imóveis" in the customer's record

After "Negócios", only for who has `property:read` and only when the person owns at least one: rows with title (link), code, situation and price; "Ver todos ({N})" after 5. It fails alone: "Não foi possível carregar os imóveis deste cliente." Nothing when there are none: most customers own none here.

**In an agency (P3),** for who has no `property:manage`, the section is always there, also empty, and starts with "Aqui aparecem só os imóveis cujo proprietário você pode ver." † It is said by who reads, never because there is another one. With no property: "Nenhum imóvel para mostrar." †

**"Locações"** †, right after "Imóveis", with Imóveis on, `property:read` and `customer:document`; without any of them nothing is asked for, and losing one with the record open takes the block away at once, with what was read. Only when the customer is in at least one rental, the last to start first: title of the property (link that opens the property on that rental), code, state, what the customer is in it ("Inquilino", "Locador e Fiador") and the days: "De 01/02/2026, sem prazo", "De 01/02/2026, até 30/11/2026" or "De 01/02/2026, encerrada em 30/06/2026" †. A removed property has no link: "{título} (imóvel removido)" †. "Ver todos ({N})", the failure and the agency are as in "Imóveis": "Não foi possível carregar as locações deste cliente.", "Aqui aparecem só as locações dos imóveis que você pode ver." †, "Nenhuma locação para mostrar." † It is how who receives a payment with the name of the tenant finds which property it is of.

## 7. Privacy

**"Anonimizar",** customer who owns properties, also removed ones. The lists show with Imóveis off too, because what is erased does not come back when it is turned on; only the links need it on. † After the deals, `h3` "Imóveis desta pessoa", two lists, each only if it has items:

- **Nobody else owns it:** "Nestes imóveis não há outro proprietário. Quase tudo é apagado:" and the list (code, title). Under it: "Sai: endereço, bairro, matrícula, título, descrição, áreas, características, condomínio, IPTU, condições de venda e locação, anotações, [textos do anúncio, †] fotos, arquivos e a autorização para anunciar que só esta pessoa deu [, menos os arquivos da lista abaixo]. Fica: código, finalidade, categoria, cidade, preços de venda e de aluguel e negócios. O imóvel vai para Fora do mercado e não pode mais ser editado." Then: "Os negócios ligados a estes imóveis guardam uma cópia do título. Confira se ela cita a pessoa."
- **Another owner stays:** "Estes imóveis têm outro proprietário e continuam como estão, com as fotos e os arquivos [, menos as autorizações apagadas da lista abaixo]. Confira se citam quem pediu:" with links to each. With Imóveis off, or without `property:read`, it ends with "Eles podem citar esta pessoa:" † and has no links. Then the same sentence about the copy of the title.
- **"Autorizações para anunciar" (P2b)** †, `h3`, only when the person gave any, also when they own nothing: "A autorização que só esta pessoa deu é apagada, também em imóvel que não é mais dela:" and "A autorização que outra pessoa também deu continua, sem o nome desta:", or, with any signed file among them, "A autorização que outra pessoa também deu continua. O nome desta sai do cadastro, mas o arquivo assinado fica como está, com os dados dela:", because the content of the file does not change; each with its properties: "IM-0042: 1 autorização, com o arquivo assinado", "2 autorizações, 1 com arquivo assinado". The file is only mentioned where there is one. The button of the confirmation reads them.
- **What would be erased changed (409 `conflict`)** †: "Anonimizar" sends the ids of the properties without another owner, removed ones too, and of the authorizations to erase, as they are on the screen, never of a preview read again behind it. When the API would erase anything else, nothing is erased: the sheet reads the preview again, shows the new lists and, with the focus, "O que será apagado mudou, e nada foi apagado ainda. Confira a lista e digite o nome de novo." Only the typed name is emptied, and the ticks stay, and nothing is sent again without a new click. If the new list does not load: "O que será apagado mudou, e nada foi apagado ainda. Não foi possível carregar a lista nova: digite o nome e tente de novo." When the request to the agency was already sent, the notice starts with "O pedido à imobiliária já foi enviado.", and the new click does not send it again.
- **"Arquivos e fotos que ficam" (P2b)** †, or "Arquivos que ficam", "Fotos que ficam": `h3`, only when there is any, also of properties the person no longer owns but gave an authorization for. By property: code (link in a new tab, or "(removido)" without a link), "{tipo}: {nome do arquivo}", "12 fotos". Above: "Podem ter dados desta pessoa. Confira antes de continuar."; with files, "Se precisar, troque antes estes arquivos por uma cópia sem os dados desta pessoa."; when one is of a property about to be left without an owner, "O imóvel que ficar sem proprietário não pode mais ser editado: depois, não dá mais para trocar o arquivo."; when one is of a removed property, "Os arquivos de um imóvel removido só abrem depois de restaurar o imóvel." With Imóveis off, or without `property:read`, nobody can check or replace them there, so one sentence takes the place of all these: "Os arquivos [e as fotos] dos imóveis continuam guardados e podem ter dados desta pessoa." †, or "As fotos dos imóveis continuam guardadas e podem ter dados desta pessoa." † Last, always with Imóveis on, also without `property:read`, and with it off only when the preview brings anything of a property: "Imóveis que já foram desta pessoa e que ela não autorizou anunciar não aparecem aqui, e os textos e arquivos deles podem ainda citar o nome dela." † Limit: with Imóveis turned off after being used, somebody who only owned a property in the past is anonymized without this sentence, because the API does not say that the account had the area. The same in "Pedir para apagar", where, when any property, authorization, file or photo is listed, it ends with "É o que vale hoje. Pode mudar até o dia em que os dados forem apagados." † **A property that left the agency** (`has_left`) reads "(saiu da imobiliária)" †, without a link, in every list of what happens to the properties. When all of a list left, its text is the one without `property:read`, because nothing of it opens any more; when only some of the files did: "O que é de um imóvel que saiu da imobiliária não pode mais ser aberto nem trocado aqui." †
- **[confirmar]** The 5 years after a closed deal follow the form of today, "Ainda não é possível anonimizar", with "Esta pessoa era proprietária do imóvel de um negócio fechado em {data}." when that is the reason (†).

**The property after it.** `h1` is the automatic title, "Apartamento, Goiânia"; `Alert`, neutral: "Os dados deste imóvel foram apagados a pedido do proprietário. Ele não pode mais ser editado." Only prices, deals and history show. No "Editar", "Mudar situação", "Criar negócio", photo or file; "Falta preencher" is not rendered. "Remover imóvel" stays. In the search of a deal it does not appear.

**Locação (P4a)** †, for landlord, tenant and guarantor, in "Anonimizar", before the name is asked ("Pedir para apagar", in an agency, is refused while a rental is in force), in the form of "Ainda não é possível anonimizar" and never with the name of the other parties:

- **In force:** "Esta pessoa está na locação em vigor do imóvel IM-0042. Encerre a locação antes." + "Ver imóvel". With Imóveis off, or without `property:read`, "Os dados dela só podem ser apagados depois que a locação acabar." † takes the place of the second sentence. The refusal of the API, which does not know what the reader can open, always ends with it, and never asks to end the rental.
- **Of a property still on the way** from the agency the person left, which has no code here yet: `waits_for_rental` "Esta pessoa está na locação em vigor de um imóvel que ainda não chegou a esta conta. Os dados dela só podem ser apagados depois que a locação acabar."; `kept_until` "Esta pessoa estava numa locação encerrada de um imóvel que ainda não chegou a esta conta. Os dados dela só podem ser apagados a partir de {data}." Without a link. When nothing holds the person, `erases_waiting_files`: "As fotos e os arquivos dos imóveis desta pessoa que ainda estão chegando da imobiliária também são apagados.", also read with the field of the name.
- **End date passed, without an answer:** "O prazo da locação do imóvel IM-0042 terminou em 30/11/2026. Diga antes se ela foi renovada, segue sem prazo ou acabou." + "Ver imóvel". With Imóveis off, or without `property:read`: "O prazo da locação do imóvel IM-0042 terminou em 30/11/2026, e não há registro de que ela acabou. Os dados dela só podem ser apagados depois que a locação acabar." †, as the API.
- **Ended less than 5 years ago [confirmar]:** "Esta pessoa estava na locação do imóvel IM-0042, encerrada em 30/11/2026. Os dados que provam o contrato ficam guardados até 30/11/2031." When only the refusal says it: "Esta pessoa estava em uma locação encerrada em 30/11/2026. Os dados que provam o contrato ficam guardados até 30/11/2031."
- After them, for a customer who is not removed: "E-mail, endereço, anotações e etiquetas já podem ser apagados na ficha." A removed property has no "Ver imóvel". Nor does one that left the agency (`has_left`): its code reads "IM-0042 (saiu da imobiliária)" †, and the sentences are the ones without `property:read`.
- **Files of old contracts** †, in the form of "Anonimizar", read with the field of the name: "Arquivos de locações", "Estes arquivos são apagados, também para as outras pessoas da locação. Guarde uma cópia antes, se precisar:" and one line for each, "IM-0042: Contrato, enviado em 10/05/2020 12:00". Never the name of the file. When only some of them are of a property that left the agency, after the list: "O que é de um imóvel que saiu da imobiliária não pode mais ser aberto nem trocado aqui." † The ones on the screen are sent; another one refuses with 409 and the list is read again. With Imóveis off, or without `property:read`, "Estes arquivos são apagados, também para as outras pessoas da locação. Você não consegue abri-los agora. Se precisar de uma cópia, não apague ainda:" †. It does not send to the export, which only lists these files.

**"Exportar dados":** the list of what goes gains "imóveis de que é proprietário, inclusive os removidos, com endereço, matrícula, preços, descrição e anotações" and, from P2b, "e as autorizações para anunciar que esta pessoa deu. As fotos e os arquivos dos imóveis entram só como lista, sem o conteúdo: abra cada um no imóvel e cubra os dados de outras pessoas antes de entregar. Os de um imóvel removido só abrem depois de restaurar o imóvel." † From P4a, a sentence of its own: "Vão também as locações em que esta pessoa é ou foi proprietária, inquilina ou fiadora, sem os dados das outras partes." †

From P4a, when any rental of the export has `has_adjustment_index` or `has_ending_reason`, the sheet stays open after the download and says, with the focus, beside the notice of the files of removed deals: "O índice de reajuste e o motivo do encerramento das locações não vão no arquivo, porque podem falar de outra pessoa. Confira em IM-0042 e IM-0050 e entregue à parte o que for desta pessoa." † The code of each property comes once, without a link. For a removed one, also: "O imóvel IM-0050 foi removido: restaure antes de conferir." † or "Os imóveis IM-0042 e IM-0050 foram removidos: restaure antes de conferir." †

**"Pedir para apagar",** in an agency (P3), to who has no `property:manage`: "Se for aplicado, tudo o que a conta guarda só desta pessoa também é apagado." † always and with the same words, whether or not there is a property they do not see, so that it never tells that there is one; also read with the button that sends.

**"Unir":** what comes together gains "imóveis". Two records that are landlord and tenant of the same rental in force are refused (409) with the message of the API, in every account: "Unir deixaria a mesma pessoa como proprietário e inquilino do imóvel {código}. Corrija a locação antes." †; to a broker who does not see the property, "Estes cadastros não podem ser unidos agora. Fale com o titular ou um administrador." †, as every other refusal that would tell of it. **"Remover cliente"** who owns a property is refused (409): the message of the API, and "Imóveis" of the record right above it, with "Tire a pessoa destes imóveis antes de remover."

## Keyboard and screen readers

- Sheets, focus and `aria-live` as in `phase-2-shared.md`. After saving a section, focus on its "Editar". A row is a button beside its heading, named by the title and by what the row says, with `aria-expanded`.
- `PropertySearch` is a list of buttons, not a combobox, as `ContactSearch`. Choosing puts the focus on "O que muda no negócio".
- Table with hidden `<caption>` "Imóveis". The arrow of a changed value is read: "de … para …".
- `<datalist>` is only a help: the field takes any text.
- 320x256: sheets scroll whole. Titles of 200 characters wrap in the record and are cut after 2 lines in the list, with the whole text for screen readers.

**New components:** only `PropertySearch`. The rest exists: `StatusBadge`, `RecordSection`, `Values`, `MoneyField`, `AddressFields`, `FormSheet`, `ConfirmDialog`, `CopyButton`, `ContactSearch`, `PossibleMatches`, `Pagination`.

## Gaps

Closed by Prumo in the spec: condominium fee and IPTU in both purposes, fields by category, required state, block and unit, price filter only with a purpose, no search by owner, "Uso" empty for land and rural, limits, and the address that stays with another owner (Cadeado agrees).

| # | Gap | Recommendation | Who |
|---|---|---|---|
| 1 | Duplicates before saving | The API answers with code, title and reason, and a flag to save anyway, as the matches of customers. By registry number, the reason does not show the number | Forja |
| 2 | Cities and neighborhoods used by the account | One small route, for the filters and the `datalist` | Forja |
| 3 | What the record needs in one answer | `missing`, `can_manage`, `title_is_manual`, `monthly_total_cents`, `has_closed_deal`, `is_erased`: the screen does not redo the rules | Forja |
| 4 | Which reason holds an anonymization for 5 years | Say if it was as a party of the deal or as an owner of the property | Forja |

**Of P4a.** The recommendations were accepted by the Maestro and are the rule:

| # | Gap | Recommendation | Who |
|---|---|---|---|
| 6 | One landlord, or several when the property has several owners, as a couple | Several, up to 10 | Prumo |
| 7 | "Renovar" before the end date, when the notice of 60 days is already there | Accepted from that notice on, with the same button in the section | Prumo |
| 8 | Temporada "Sem prazo" at registering, and whether the first day counts in the 90 | Needs an end at registering; "Segue sem prazo" only after it. The API says the limit in the field | Prumo |
| 9 | "Fiador" without a guarantor; whether the brokerage is only an amount | Asks for one; only an amount | Prumo |
| 10 | Numbers the screen shows and must not redo | The API answers "Aluguel menos a taxa", the situation and the penalty (a reading that saves nothing). The new rent is shown by the screen, and goes with the rent it started from: the API recalculates and refuses if that one changed | Forja |
| 11 | Confirmations | A field of its own for each: reduction, before one year, new end of an ended contract. 422 in the one that is missing | Forja |
| 12 | "Entendi" | Holds for the account, not only for that person or browser | Prumo, Forja |
| 13 | Who receives the rent, when managing | Required with "Sim"; the day of the transfer is refused when the tenant pays the owner directly. The name of the field is Forja's | Forja |
| 14 | Files | A route of their own, after the contract, as the files of the property | Forja |

## Checks

- 360, 768, 1024 and 1280 px, light and dark, axe: list (full, empty, filtered, only sold ones), registering with each group of categories, record full and almost empty, each sheet, duplicate, removed ones, deal linked and not, customer who owns 1 and 6, anonymizing an only owner and one of two, the property after it.
- R$ 999.999.999,99 in the list, the record and the search, with the font of Linux. Title of 200, neighborhood and condominium of 120 characters.
- R$ 2.500,00 + R$ 480,00 + IPTU of R$ 1.200,00 a year: "R$ 3.080,00 por mês com condomínio e IPTU". Farm: "12,5 hectares". Price changed twice: two changes in the history.
- Category changed from apartamento to lote with bedrooms filled: warned, and they leave.
- Titular, admin, broker, assistant and finance; agency: no menu, no block in deal and customer, no request.
- Linking over a typed title shows old and new; a filled value stays.
- Two tabs edit the same section: 409, nothing overwritten.
- Address, registry number and owner's name in no URL, tab title, toast or history.
- P4a: each notice at its limit and one day before; rent of R$ 2.500,00 with 4,82%, with -1% and before one year; penalty of R$ 7.500,00, 30 months, leaving after 12; registering with 10 tenants and 10 guarantors at 320 px; managed through the account and with the tenant paying the owner, with no day of transfer in the second; the same record with only `property:read` and as an assistant, with no request of the contract; ended, undone and ended again; two tabs adjusting the same rent.
