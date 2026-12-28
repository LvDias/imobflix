# Catalogue: offer a property (`/imoveis/catalogo/meus`)

**To be built switched off.** Uses `catalogue-shared.md`, and the sheet "Conferir textos e fotos" of `my-site.md`. Criteria 11 to 21 and 34 of `../catalogue.md`. Every text waits for review †.

## Purpose

Choose what other brokers see, who sees it, and know at any moment what is out and why.

## 1. "Meus no catálogo"

- `h3` "Meus no catálogo", under the `h2` "Catálogo" of every page, "Outros corretores veem só o bairro. O endereço aparece para quem você liberar. O proprietário nunca aparece." Button "Pôr um imóvel" (`Plus`).
- **Rows,** in the catalogue first, then out, 20 at a time with "Carregar mais": cover, title, code, price, badge, who sees ("Todos os corretores" / "3 corretores"), and one button, "Mais ações": "Ver como os outros veem", "Conferir textos e fotos", "Quem vê", "Tirar do catálogo".

| Badge | Icon | When | Way |
|---|---|---|---|
| "No catálogo" | `CircleCheck` | open | |
| "Reservado, no catálogo" | `Clock` | reserved | |
| "Fora: vendido", "Fora: alugado", "Fora do mercado" | `CircleOff` | status | "Abrir imóvel" |
| "Fora: sem autorização de venda" | `TriangleAlert` | none, ended or expired | "Ver autorização" |
| "Fora: falta o arquivo assinado" | `TriangleAlert` | without the file | "Enviar arquivo" |
| "Fora: confirme a autorização" | `TriangleAlert` | another authorization, or another signed file, took the place | "Confirmar" |
| "Fora: sem preço de venda", "Fora: sem foto" | `TriangleAlert` | missing | link to the section |
| "Falta conferir" | `ListTodo` | texts not checked | "Conferir" |
| "Fora: em análise pelo Imobflix" | `TriangleAlert` | held | "Falar com o suporte" |
| "Fora: confirme para voltar" | `TriangleAlert` | after a plain restore | "Conferir" for chosen ones; for all, the button of the block below |

More than one reason: the first in this order, and "e mais 1" opens them all. In the last 7 days of the authorization, under the row: "Sai do catálogo em 31/12/2026, quando a autorização vence."

- **"Tirar do catálogo",** `ConfirmDialog`: "Tirar este imóvel do catálogo?", "Outros corretores deixam de ver agora. Pedidos sem resposta são cancelados e endereços liberados param de abrir.", "Tirar do catálogo". On the site too: "Ele continua no seu site."

### After a restore

Only while some offer waits (criterion 42). A block above the list, with `TriangleAlert`, that does not close:

- `h4` "Confirme os seus imóveis para voltarem ao catálogo".
- "O Imobflix precisou voltar a uma cópia de segurança de 09/01/2027, às 03:00. O que você mudou no catálogo depois disso pode ter se perdido, então tiramos os seus imóveis do ar até você conferir. Os endereços liberados foram encerrados: quem precisar pede de novo."
- "Antes de confirmar, veja se cada imóvel ainda deve aparecer e se a autorização de venda continua valendo."
- **"Para todos os corretores (3)":** the list with cover, title, code, price, "Quem vê" and "Tirar do catálogo", under "Se depois da cópia você deixou algum só para quem escolheu, abra Quem vê e escolha de novo." One that becomes for chosen ones goes to the next list. One button, "Confirmar os 3 imóveis". With one: "Confirmar o imóvel". Toast "3 imóveis confirmados." One that is out for another reason too: its reason stays in its row, "Fora: vendido", and it only appears when that is solved.
- **"Só para quem você escolheu (2)":** the same list, each with its own button "Conferir". **No button confirms two of them.** "Conferir" opens a `FormSheet`, "Quem vê o IM-0042?", "Esta lista é a da cópia de segurança. Quem você tirou depois pode ter voltado." Every name in sight, never "e mais 2": "Bruno Inventado · CRECI-GO 11111" with "Tirar", and "Adicionar" as in "Quem vê". Button "Confirmar com 2 corretores", with the number of now. Without anybody: "Adicione pelo menos um corretor." Toast "Imóvel confirmado."
- 409: "Este imóvel mudou. Confira de novo." and the block is read again; the others that were sent together are not confirmed. Without an answer: "Não deu para confirmar se os imóveis voltaram. Confira na lista antes de repetir."
- Without `workspace:write`: the text, without the buttons, and "O titular ou um administrador precisa confirmar."

## 2. "Pôr um imóvel"

A list with search and "Só os que podem ir ao catálogo", on; the others say why and have no button. Choosing one opens the sheet, one property at a time.

The sheet is "Conferir textos e fotos" of `my-site.md`, with the same fields, warnings and "Conferi os textos e as fotos: não têm nome, telefone nem endereço do proprietário, nem o condomínio, o bloco ou a unidade do imóvel." It has three more blocks:

**"Onde aparece"**

| Option | Help |
|---|---|
| "No meu site" (only with a site) | "Qualquer pessoa com o endereço do site." |
| "No catálogo" (only for sale, and with the catalogue open for this account) | "Corretores que participam do catálogo. Eles veem o bairro e pedem o endereço a você." |

- Never published before: both marked. Already published: as it is.
- None marked: "Escolha pelo menos um lugar."
- Only "No catálogo": the property and its photos are not on the public site.
- Both on, when the text changes: "O texto e as fotos mudam nos dois lugares."
- Also for rent: "No catálogo aparece só a venda." With the site on: "No catálogo aparece só a venda. O aluguel continua no seu site, que é público."

**"Quem vê no catálogo",** with "No catálogo" marked: radios "Todos os corretores do catálogo" (chosen) and "Só quem eu escolher". With the second one: "Estado (UF)" and "Número do CRECI", "Adicionar". Found: a line "Bruno Inventado · CRECI-GO 11111" with "Tirar". Not found: "Não encontramos este CRECI no catálogo. Confira o número com a pessoa." The own: "Este é o seu CRECI." The 31st: "Escolha até 30 corretores." After 20 searches: "Você já procurou 20 CRECIs hoje. Tente amanhã." An empty list: "Adicione pelo menos um corretor." A number typed and not added is refused, and stays: "Toque em Adicionar para pôr este CRECI na lista, ou apague o número." †

**"Autorização do proprietário",** with "No catálogo" marked: "Autorização de venda em vigor até 30/06/2027." + "Abrir autorização", and the checkbox, not marked, "A autorização assinada permite que outros corretores ofereçam este imóvel." **[confirmar]** Without it: "Confirme na autorização assinada antes de pôr no catálogo."

The button of the last step says what is new: "Salvar e publicar" with the site and the catalogue, "Pôr no catálogo" with only the catalogue, "Salvar e pôr no site" with only the site; already there: "Salvar". Toast "Imóvel no catálogo.", or, when something still holds it, "Escolha salva. Veja na lista o que falta." †

- With "No catálogo" marked, in the last step, above the button: "O catálogo não mostra o endereço, mas quem conhece a região pode reconhecer o prédio pelas fotos e pelos valores." And, for a property also on the site: "Seu site mostra a qualquer pessoa os mesmos textos e fotos."
- **"Confirmar"**, after another authorization: "Os endereços liberados com a autorização anterior foram encerrados. Quem precisar pede de novo."
- **Taking a broker out of "Quem vê",** or going from all to chosen ones, above the button when somebody has a request or a released address: "Quem sair da lista perde agora o acesso ao endereço. Se voltar, precisa pedir de novo."
- **"Quem vê"** and **"Confirmar"** open only their block.
- **In "Meu site",** the same sheet has the same three blocks. A property on the site and never offered: "Este imóvel não está no catálogo." with the option not marked.

### One decision for each step

The sheet is one form, sent once, at the end (`FormSteps`). A step that has nothing to ask is not there.

| Step | Title † | When |
|---|---|---|
| 1 | "Textos e fotos" | always |
| 2 | "Onde aparece" | always. Without "No catálogo" it is the last one |
| 3 | "Quem vê no catálogo" | "No catálogo" marked |
| 4 | "Autorização do proprietário" | "No catálogo" marked, and this authorization, with this file, was not confirmed yet |
| 5 | "Como os outros vão ver" | "No catálogo" marked |

1. **The last step shows exactly what the others will see,** drawn by the same component as the page of the property, from what is in the form and not saved yet: title, text, chosen photos and captions, price and features. Above it: "É isto que os outros corretores vão ver. O endereço não vai: eles veem só o bairro e pedem o endereço a você. Também não vão o proprietário, as anotações e os arquivos." † Then "Quando estiver no catálogo, todos os corretores que participam veem." † or "Quando estiver no catálogo, só 2 corretores veem." † Without a price or a chosen photo: "Ainda não há página para mostrar: falta o preço de venda ou uma foto escolhida." † When there is a price, and none of the chosen photos opened: "Ainda não há página para mostrar: as fotos escolhidas não abriram, e ficam de fora se você salvar assim. Para tentar de novo, feche e abra esta conferência." †
2. Only the fields that criterion 7 lets out are given to that component. A test fills every private field with a mark and finds none of them.
3. **Site and catalogue are two boxes,** and each one says what taking its mark off does, before saving: "Ao salvar, ele sai do seu site e continua no catálogo." † and "Ao salvar, ele sai do catálogo e continua no seu site. Pedidos sem resposta são cancelados e endereços liberados param de abrir." †
4. **What cannot go to the catalogue now** has no box "No catálogo" but the reason: "Não pode ir ao catálogo agora: sem autorização de venda." † One that is already there keeps the box, also while it is out.
5. An authorization that ended while the offer exists does not stop who changes the text, the readers or the places: the step 4 is not there, and the list goes on saying why it is out. The step comes when another one is in force.
   "Quem vê" never asks it either: taking somebody off the list does not wait for the authorization.
6. **Two tabs:** a save over an older version is the shared 409, with "Recarregar", which starts the sheet over with what is saved now. **A lost answer** says so and keeps what was typed; the next try is refused by the version if the first one was saved.
7. A finding of the server, or a refusal of a field, goes back to the step of that field. When that step is not in the open sheet, the message is above the form.
8. "Quem vê" and "Confirmar" open one step, without the texts. While the texts wait to be checked, "Quem vê" opens the whole sheet: a save says that they were checked, and nobody may say it without seeing them. Otherwise the save keeps the last check as it was: who made it, when, and the notices of what changed since then.
   - "Confirmar" says how many of the chosen ones do not take part now and leave the list. When none is left, "Quem vê no catálogo" comes before it.
   - Without an authorization in force any more: "Não dá para confirmar agora: sem autorização de venda." † and "Abrir autorização", without the button.
9. "Meu site" reads the catalogue only with `catalogue_enabled`. With it off, the sheet is the one of before, with the same requests. Also for a property only for rent, and when the account does not take part (404). The purpose is read first: the reading of the catalogue is written in the audit.
10. In "Pôr um imóvel" the box "No catálogo" comes marked. In "Meu site", only for one never published. The confirmation of step 4 is never marked before.
11. **What changed in the property since the last check** is told in "Textos e fotos", also of one that is only in the catalogue: "O texto do imóvel mudou depois que você conferiu. O que os outros veem está no campo acima." † with "Usar o do imóvel" and "Manter o de cima" †, and "2 fotos novas ainda não aparecem para os outros." †
12. **Only what was seen is published,** as in "Meu site". A photo that did not open is left out and goes on being told as new: "A foto 2 não abriu, e não aparece para os outros se você salvar assim. Para tentar de novo, feche e abra esta conferência." † "Continuar" waits for the data of the property to be on the screen, with the sentence of `my-site.md`. A property that changed after it was read is the 409 of item 6.

## 3. In the record of the property

One row, "Catálogo", after "Autorização": closed, "No catálogo · todos os corretores", "Fora: {motivo}" or "Não está no catálogo". Open: who sees, "Ver como os outros veem", "Abrir em Meus no catálogo". Nothing for a property only for rent.

## States

| State | What appears |
|---|---|
| Loading | 4 rows in grey |
| Empty | icon `Building2`, "Nenhum imóvel seu no catálogo", "Escolha os que outros corretores podem oferecer.", "Pôr um imóvel" |
| Out because the account does not take part | the block of `catalogue-shared.md`, above the list |
| 200 offers | "O catálogo aceita até 200 imóveis seus." |
| Failure | "Não foi possível carregar os seus imóveis do catálogo." + "Tentar novamente". The block of after a restore says its own: "Não foi possível carregar os imóveis que esperam você confirmar." † |
| 409 | the shared text and "Recarregar" |
| No answer | "Não deu para confirmar se o imóvel foi para o catálogo. Confira na lista antes de repetir." For taking out: "… se o imóvel saiu do catálogo…" |

**360 px:** one column, sheets from the bottom, the CRECI and its state one under the other.

## Keyboard and screen readers

After "Tirar do catálogo", the focus goes to the next row, or to the title. Adding a broker reads "Bruno Inventado entrou na lista." † and goes back to the number. Taking one off goes to the next, or to the number.
