# Meu site (`/meu-site`)

Source: `../broker-site.md`, criteria 22 to 31. The row "Modelo" and `/meu-site/modelos` are in `site-templates.md` of this folder. Uses `phase-2-shared.md` (sheets, 409, lost answers) and `properties.md` of this folder (closed rows, choice of properties). Every text is new and waits for review †; **[confirmar]** as in the spec.

## Purpose

Prepare the site, see it as a visitor does, turn it on, and know at any moment what is on it and why not.

## Who and where

- `workspace:write`, individual account, `site_enabled` in `GET /api/me`. Otherwise: no item, no request, and the address is a page not found.
- **Menu:** "Meu site" (`Globe`) after "Imóveis". On the phone it is in "Mais" and never takes a direct place.
- "Publicações" goes on as it is.
- **Permission taken away with the page open:** the next refusal shows the shared page of 403.
- Tab title: "Meu site · {brand}".

## 1. First time

`FormSteps`, one step on the screen, each saved by itself, with "Voltar" and "Continuar". Whoever leaves comes back to the first step not finished, and from "Imóveis" on to the page of section 2. "Aparência" counts as done when it has something other than how it starts. `h1` "Meu site", "Monte em quatro passos. Nada aparece para o público até você ligar."

**Step 1, "Endereço"**

- "Endereço do site, depois de {host}/corretor/", the name of the field: nothing is fixed inside it. Starts with the suggestion from "Nome profissional".
- Help: "Letras sem acento, números e hífen. De 3 a 40 caracteres."
- Checked when leaving the field and when saving, never at each letter: "Este endereço está livre." / "Este endereço não está disponível. Tente outro." The same text for taken, reserved and already used by somebody.
- Out of the rule: "Use só letras sem acento, números e hífen, sem começar nem terminar com hífen.", "Use de 3 a 40 caracteres.", "Use pelo menos uma letra." The answer has its place kept, so that leaving the field moves nothing.
- Back in this step with an address already chosen: "O endereço antigo vai levar ao novo. Você pode mudar até 5 vezes por ano." Another one there counts.

**Step 2, "Aparência"**

- "Cor do site": 9 radios with the swatch and the name. Under them, "Como vai ficar": a small example with name, a button and a link in that colour.
- "Foto": the one of the profile, "Usar no site" / "Não usar ainda", with the photo itself under them. "Vamos fazer uma cópia sem os dados que o celular grava na foto, como o local." and "Quem já abriu o site pode ver a foto por até 1 hora." Without one in the profile: "Falta a foto no seu perfil." + "Ir para o perfil".
- "Frase de abertura (opcional)": up to 120. "Exemplo: Ajudo famílias a encontrar a casa certa em Goiânia."
- "Apresentação": the one of the profile, read only, + "Editar no perfil".

**Step 3, "Contato"**

- "WhatsApp do site (opcional)" (`InternationalPhoneField`). "Este número aparece para qualquer pessoa. Pode ser diferente do celular do seu acesso." Never filled with the number of the login.
- "Receber pedidos pelo formulário": on. "Quem preencher vira um cartão em Novo. Avisamos em {e-mail do acesso}, sem os dados da pessoa, no máximo a cada 15 minutos." Under it, "Quem pedir para alugar também entra em Novo, sem a ligação com o imóvel. O nome do imóvel vai escrito no cartão."
- "Texto da autorização": the suggested one of `phase-2-settings.md` with the name already in it **[confirmar]**. "{contato}" has to be written: "Troque [seu contato] por um telefone ou e-mail."
- "Endereço da sua política de privacidade (opcional)".
- **Form off:** its fields leave the screen, and saving never stops because of them. "[seu contato]" in the hidden text gives its place to the WhatsApp. Turned on again, the text is on the screen before saving, and turning the site on refuses any mark left.
- Form off and no number: "Deixe pelo menos um jeito de falar com você: o WhatsApp ou o formulário."

**Step 4, "Imóveis"**

The list of "Imóveis no site", below, with "Pular por enquanto". At the end: "Seu site está pronto para conferir.", "Ver prévia", "Ligar site" and "Ligar depois".

## 2. The page after it

**Block of the state,** always open, first:

| State | Content |
|---|---|
| Off | "Desligado" (`CircleOff`), "Ninguém vê o seu site.", "Ver prévia", "Ligar site" |
| Off by a return to a backup | the same, and "O site foi desligado porque o Imobflix voltou para uma cópia de segurança. Confira os dados e os imóveis antes de ligar de novo." It stays until the site is turned on |
| On | "No ar" (`CircleCheck`), the address as a link, "Copiar endereço", "Ver prévia", and "Mais ações": "Desligar site" |
| On, but the gate closed it | "Fora do ar" (`TriangleAlert`), "O site está ligado, mas ninguém consegue abrir.", each reason in words and the way: "O CRECI do seu perfil está suspenso." (or cancelled, of an intern, not complete, missing) + "Conferir CRECI"; "Falta a foto no seu perfil." + "Ir para o perfil". For the check of our team, by its state, + "Conferir CRECI": "Falta pedir a conferência do seu CRECI." †, "O pedido de conferência do seu CRECI está na fila da nossa equipe." †, "O pedido de conferência do seu CRECI saiu da fila, porque você mudou os dados ou a foto." †, "Você mudou os dados que a nossa equipe conferiu. A conferência do CRECI não vale mais." †, "Não conseguimos conferir o seu CRECI. O motivo está no seu perfil." †, "A conferência do seu CRECI foi suspensa. O motivo está no seu perfil." † Where the profile has no block of the check: "O seu CRECI precisa de uma conferência aprovada pela nossa equipe. Fale com o suporte." † |
| On, without search engines | under the address: "O Google ainda não mostra o seu site. Quem recebe o link consegue abrir." |

**Closed rows** (`RecordRows`, with "Abrir tudo"):

| Row | Closed, it says | Open |
|---|---|---|
| "Imóveis no site" | "8 no site · 2 fora", or "Nenhum imóvel". Under it, "6 à venda · 3 para alugar": one for both counts in the two | section 3 |
| "Endereço" | "ana-exemplo" | address, "Alterar" |
| "Modelo" | "Vitrine" | `site-templates.md` |
| "Aparência" | "Azul · com foto" | colour, photo, phrase, presentation, "Editar" |
| "Contato" | "Formulário ligado · (62) 99999-0000" | number, form, text of the consent, "Editar" |

- **"Alterar" the address,** `FormSheet`: the field of step 1. "O endereço antigo vai levar ao novo. Você pode mudar até 5 vezes por ano." In the limit: "Você já mudou o endereço 5 vezes nos últimos 12 meses. Vai poder mudar de novo em {data}." A refusal of the limit is never told as an address already taken.
- **The photo of the profile changed:** "A foto do seu perfil mudou. O site ainda mostra a anterior. Depois da troca, quem já abriu o site pode ver a anterior por até 1 hora.", the new photo, and "Usar a nova".
- **The text of the consent changed:** "Quem já enviou continua com o texto que leu."

**"Ligar site",** `ConfirmDialog`: "Ligar o seu site?", "Qualquer pessoa com o endereço vai ver o seu nome, o CRECI, a foto e {n} imóveis.", "Ligar". Without a property: "… e nenhum imóvel por enquanto." "a foto" only when the site has it. When something is missing the button gives its place to "Falta para ligar:" and the links: "Endereço", "Contato", each text with a mark left ("Texto da autorização, que ainda tem [seu contato]"), and the items of the profile. Solving one goes back to this block.

**"Desligar site",** `ConfirmDialog`: "Desligar o seu site?", "Os endereços param de abrir agora. Seus textos e escolhas ficam guardados.", "Quem já abriu o site pode ver as fotos por até 1 hora.", "Desligar". After it, "Site desligado."

**After turning on:** toast "Seu site está no ar." and the focus on the address.

## 3. "Imóveis no site"

- "Escolher imóveis" (`Plus`) opens a list with search and "Só os que podem ir ao site", on. Each one that cannot says why and stays without the checkbox. Choosing leads to the check of the texts, **one property at a time**: "1 de 3".
- **Rows,** on the site first, then off, 20 at a time with "Carregar mais": cover, title, code, the sale price and the rent that it has, badge, reason and one button, "Mais ações": "Conferir textos e fotos", "Pôr em destaque" / "Tirar do destaque", "Ver no site", "Tirar do site".

| Badge | Icon | When | Way |
|---|---|---|---|
| "No site" | `CircleCheck` | open in every purpose of the property | |
| "No site só para venda", "No site só para aluguel" | `CircleCheck` | for sale and for rent, with one of them closed. Under it, the reason of the other: "Aluguel fora: a autorização venceu em 20/12/2026." | the one of the reason |
| "Reservado, no site" | `Clock` | reserved | |
| "Fora: vendido", "Fora: alugado", "Fora do mercado" | `CircleOff` | status | "Abrir imóvel" |
| "Fora: sem autorização" | `TriangleAlert` | none, ended or expired in every purpose. One given only for the other purpose says it: "A autorização é só para venda." | "Ver autorização" |
| "Fora: falta o arquivo assinado" | `TriangleAlert` | without the file **[confirmar]** | "Enviar arquivo" |
| "Fora: sem preço", "Fora: sem foto" | `TriangleAlert` | in every purpose: without the sale price nor the rent | link to the section |
| "Falta conferir" | `ListTodo` | texts not checked, or the neighbourhood, the city or the state changed after the check. These come first in the list | "Conferir" |

More than one reason: the first in this order, and "e mais 1" opens them all. In the last 7 days of an authorization, under the row: "Sai do site em 31/12/2026, quando a autorização vence.", and with another purpose that goes on, "O aluguel sai do site em 31/12/2026, quando a autorização vence."

- **Highlights:** up to 6, with "Antes" and "Depois", as the photos. The seventh: "Você já tem 6 em destaque. Tire um antes." When they do not load, in the place of the button: "Não foi possível carregar os destaques." + "Tentar novamente".
- 200 properties: "O site aceita até 200 imóveis."
- **"Tirar do site":** without a question; toast "Imóvel fora do site.", "Quem já abriu o site pode ver a foto por até 1 hora." and "Desfazer", which puts it back with the same texts and photos and in its place in the highlights, and goes on telling of the new photos. When it may not be in the highlights: "Imóvel de volta ao site.", "Confira os destaques: ele pode ter ficado fora." "Desfazer" is there only when the texts were the ones checked. When they changed meanwhile, nothing is published and the shared text of 409 appears.

**"Conferir textos e fotos",** `FormSheet`, wide from `lg`:

1. "O público vê só o que está aqui e o dia em que o imóvel entrou no site." Then what is copied, to read: the type, "Reservado" when it is, "Venda" with price, financing and exchange; "Aluguel" with the amount, guarantees and the day it is free; condominium fee and tax; areas, rooms and every other field that the site shows; neighbourhood and city. "Vem do imóvel. Mudou no imóvel, muda no site." Saving before it is on the screen: "Os dados do imóvel ainda não apareceram. Espere, ou tente de novo acima, antes de salvar."
2. "Título no site": starts empty, with the automatic one under it: "Sem título próprio, aparece: Apartamento de 3 quartos, Setor Exemplo."
3. "Descrição no site": starts with the one of the property.
4. "Fotos": all marked but the ones marked as failed or still being prepared; the caption of each one in a field. "Tire fotos com pessoas, placas, documentos, o nome do condomínio ou o número do imóvel. Abra a foto para ver no tamanho do site." Each one opens in another tab in the largest size of the site. Their addresses are read again before the 10 minutes end, or when a photo fails after them, and nothing typed is lost. One without an image cannot be chosen, and says so. Neither can one that does not open: "A foto 2 não abriu, e fica fora do site se você salvar assim. Para tentar de novo, feche e abra esta conferência." The row then says that it is not on the site.
5. When something was found: "Confira antes de publicar:", the sentence of the server, as "Os textos parecem ter: telefone “(62) 99999-0000”. Confira antes de salvar.", and "Se estiver certo, marque de novo que você conferiu e salve." The mark is cleared. The same texts pass the second time, and other ones are looked at again. Never blocks.
6. Checkbox, not ticked: "Conferi os textos e as fotos: não têm nome, telefone nem endereço do proprietário, nem o condomínio, o bloco ou a unidade do imóvel." Not ticked: "Marque que você conferiu."
7. "Salvar e pôr no site". Already there: "Salvar".

- **With the catalogue open for the account** (`catalogue_enabled`, switched off today), and a property that is also for sale, the same sheet goes in steps and asks "Onde aparece", "Quem vê no catálogo" and "Autorização do proprietário": `catalogue-offer.md`, "One decision for each step". Its fields are then "Título" and "Descrição", because they serve both places. Without it, nothing here changes.
- **"O texto do imóvel mudou depois que você conferiu o do site.":** the one of the property under "No imóvel", and the one of the site in its field above, with "Usar o do imóvel" and "Manter o do site".
- **"2 fotos novas não estão no site.":** + "Conferir".

**In the record of the property** the row "Site" † says "No site" or the reason, with "Abrir em Meu site". In "Localização", of one that is on the site, before saving: "Ao salvar o bairro, a cidade ou o estado, este imóvel sai do site até alguém conferir os textos e as fotos de novo." After it, "Este imóvel saiu do site, porque o bairro, a cidade ou o estado mudou. Ele volta quando os textos e as fotos forem conferidos." + "Conferir textos e fotos" (`/meu-site?conferir={id}`, which leaves the address when the sheet closes, so that the same link opens it again), or "Quem pode conferir: {nomes}." for whoever may not.

## 4. Preview (`/meu-site/previa`)

Another tab, with the pages of `broker-site-*.md`. Above, a fixed bar, out of the look of the site: "Prévia. Só você vê esta página." and "Voltar para Meu site". With the site off or closed by the gate, it opens the same. Properties that are off do **not** appear, as for the public. Links stay inside the preview.

## 5. Início

Only with the site on and something off that was chosen, in one purpose or in both: "Imóveis que saíram do site" and the count, the first 5 with the reason, "Ver em Meu site". An authorization about to expire is already in its own notice and is not repeated. Loading and failing show nothing.

## States

| State | What appears |
|---|---|
| Loading | block of the state and 4 rows in grey, after 200 ms |
| Reading failed | "Não foi possível carregar o seu site." + "Tentar novamente" |
| 403 | the shared page |
| 409 | the shared text and "Recarregar" |
| 409 of the address | "Este endereço acabou de ser escolhido por outra pessoa. Tente outro." |
| 429 | the shared text |
| Turning on without an answer | "Não deu para confirmar se o site foi ligado. Confira o estado acima antes de repetir." and the state is read again. The same for off: "… foi desligado…" |
| Saving a property without an answer | "Não deu para confirmar se o imóvel foi para o site. Confira na lista antes de repetir." |
| The switch went off with the page open | page not found at the next request, as Imóveis |

**360 px:** one column; sheets from the bottom; the address wraps and is never cut.

## Keyboard and screen readers

- The state of the site is a text beside the icon, announced politely when it changes.
- Swatches are radios with the name of the colour; the colour alone never says anything.
- Each button of a row has the code of the property in its name.
- After "Tirar do site", the focus goes to the next row; after closing a sheet, to what opened it.
- "Copiar endereço": "Copiado", politely.
